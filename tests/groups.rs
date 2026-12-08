mod support;

use app::models::{GroupMember, GroupRole, Notification};
use laravel::testing::prelude::*;
use serde_json::Value;

#[laravel::test]
async fn creating_a_group_makes_the_creator_its_admin(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;

    let response = app
        .post("/api/v1/groups")
        .acting_as(&ana)
        .json(json!({ "name": "Alabanza Central", "color": "#3FD172", "timezone": "America/Bogota" }))
        .await;

    response
        .assert_created()
        .assert_json_path("data.type", "groups")
        .assert_json_path("data.relationships.creator.data.id", ana.id.to_string());

    let group_id = support::id(&response);

    let list = app.get("/api/v1/groups").acting_as(&ana).await;

    list.assert_ok()
        .assert_json_path("data.0.id", group_id.to_string())
        .assert_json_path("data.0.attributes.active_members_count", 1)
        .assert_json_path("data.0.relationships.members.data.0.type", "group-members");

    let included = list.json()["included"].as_array().cloned().unwrap_or_default();
    let users: Vec<&Value> = included.iter().filter(|item| item["type"] == "users").collect();
    assert_eq!(
        users.len(),
        1,
        "the creator and the admin member are the same user, included once"
    );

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
        .assert_json_path("data.attributes.name", "Otro nombre")
        .assert_json_path("data.attributes.color", "#6366F1");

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
        .assert_json_path("data.relationships.user.data.id", luis.id.to_string())
        .assert_json_path("data.attributes.role", "musician");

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
async fn members_are_edited_by_their_own_id(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let eva = support::user("eva@example.com").await?;
    let group = support::group_of(&ana).await?;
    let member = support::join(&group, &luis, GroupRole::Vocalist).await?;
    support::join(&group, &eva, GroupRole::Vocalist).await?;

    app.patch(format!("/api/v1/members/{}", member.id))
        .acting_as(&ana)
        .json(json!({ "role": "leader" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.role", "leader");

    app.delete(format!("/api/v1/members/{}", member.id))
        .acting_as(&eva)
        .await
        .assert_forbidden();

    let creator = GroupMember::first_where(GroupMember::user_id.eq(ana.id))
        .await?
        .unwrap();
    app.delete(format!("/api/v1/members/{}", creator.id))
        .acting_as(&ana)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn members_of_another_group_are_out_of_reach(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    support::group_of(&ana).await?;
    let theirs = support::group_of(&luis).await?;

    let foreign = GroupMember::first_where(GroupMember::group_id.eq(theirs.id))
        .await?
        .unwrap();

    app.patch(format!("/api/v1/members/{}", foreign.id))
        .acting_as(&ana)
        .json(json!({ "role": "vocalist" }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn users_are_searched_by_name_or_email(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    support::user("luisa@example.com").await?;

    app.get("/api/v1/users?q=luis")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.type", "users")
        .assert_json_path("data.0.attributes.email", "luisa@example.com");

    Ok(())
}
