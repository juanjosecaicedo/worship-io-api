mod support;

use app::models::{GroupMember, GroupRole, Notification};
use laravel::testing::prelude::*;

#[laravel::test]
async fn creating_a_group_makes_the_creator_its_admin(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;

    let response = app
        .post("/api/v1/groups")
        .acting_as(&ana)
        .json(json!({ "name": "Alabanza Central", "color": "#3FD172", "timezone": "America/Bogota" }))
        .await;

    response.assert_created().assert_json_path("data.creator.id", ana.id);

    let group_id = response.json()["data"]["id"].as_i64().unwrap();

    app.get("/api/v1/groups")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.0.id", group_id)
        .assert_json_path("data.0.active_members.0.role", "admin")
        .assert_json_path("data.0.active_members_count", 1);

    Ok(())
}

#[laravel::test]
async fn outsiders_cannot_see_a_group(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;

    app.get(format!("/api/v1/groups/{}", group.id))
        .acting_as(&luis)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&luis)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn only_leaders_manage_a_group(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    app.patch(format!("/api/v1/groups/{}", group.id))
        .acting_as(&luis)
        .json(json!({ "name": "Otro nombre" }))
        .await
        .assert_forbidden();

    app.patch(format!("/api/v1/groups/{}", group.id))
        .acting_as(&ana)
        .json(json!({ "name": "Otro nombre" }))
        .await
        .assert_ok()
        .assert_json_path("data.name", "Otro nombre")
        .assert_json_path("data.color", "#6366F1");

    Ok(())
}

#[laravel::test]
async fn admins_add_members_who_get_notified(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;

    app.post(format!("/api/v1/groups/{}/members", group.id))
        .acting_as(&ana)
        .json(json!({ "user_id": luis.id, "role": "musician", "instrument": "Bajo" }))
        .await
        .assert_created()
        .assert_json_path("data.user.id", luis.id)
        .assert_json_path("data.role", "musician");

    let notified = Notification::query()
        .filter(Notification::user_id.eq(luis.id) & Notification::kind.eq("member_added"))
        .exists()
        .await?;
    assert!(notified);

    app.post(format!("/api/v1/groups/{}/members", group.id))
        .acting_as(&ana)
        .json(json!({ "user_id": luis.id, "role": "musician" }))
        .await
        .assert_status(409);

    Ok(())
}

#[laravel::test]
async fn the_creator_cannot_be_removed(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;

    let membership = GroupMember::first_where(GroupMember::user_id.eq(ana.id))
        .await?
        .unwrap();

    app.delete(format!("/api/v1/groups/{}/members/{}", group.id, membership.id))
        .acting_as(&ana)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn members_of_another_group_are_out_of_reach(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let mine = support::group_of(&ana).await?;
    let theirs = support::group_of(&luis).await?;

    let foreign = GroupMember::first_where(GroupMember::group_id.eq(theirs.id))
        .await?
        .unwrap();

    app.patch(format!("/api/v1/groups/{}/members/{}", mine.id, foreign.id))
        .acting_as(&ana)
        .json(json!({ "role": "vocalist" }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn users_search_finds_others(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    support::user("luisa@example.com").await?;

    app.get("/api/v1/users/search?q=luis")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.email", "luisa@example.com");

    Ok(())
}
