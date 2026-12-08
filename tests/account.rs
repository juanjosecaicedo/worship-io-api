mod support;

use app::models::{Channel, Notification, UserPreference};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn preferences_merge_over_the_defaults(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;

    app.patch("/api/v1/user/preferences")
        .acting_as(&ana)
        .json(json!({ "key": "theme", "value": "dark" }))
        .await
        .assert_ok();

    app.patch("/api/v1/user/preferences")
        .acting_as(&ana)
        .json(json!({ "key": "nonsense", "value": "x" }))
        .await
        .assert_invalid(&["key"]);

    app.patch("/api/v1/user/preferences/bulk")
        .acting_as(&ana)
        .json(json!({ "preferences": [{ "key": "language", "value": "en" }, { "key": "notifications_push", "value": "false" }] }))
        .await
        .assert_ok()
        .assert_json_path("data.language", "en");

    app.get("/api/v1/user/preferences")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.appearance.theme", "dark")
        .assert_json_path("data.appearance.language", "en")
        .assert_json_path("data.notifications.push", "false")
        .assert_json_path("data.setlist.font_size", "medium");

    app.delete("/api/v1/user/preferences/theme")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.value", "system");

    assert!(!UserPreference::is_enabled(ana.id, "notifications_push").await?);

    Ok(())
}

#[laravel::test]
async fn turned_off_notification_kinds_are_not_sent(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;

    create!(UserPreference {
        user_id: luis.id,
        key: "notifications_member_added",
        value: "false"
    })
    .await?;

    app.post(format!("/api/v1/groups/{}/members", group.id))
        .acting_as(&ana)
        .json(json!({ "user_id": luis.id, "role": "vocalist" }))
        .await
        .assert_created();

    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(luis.id))
            .count()
            .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn the_inbox_is_paginated_and_private(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;

    for index in 0..3 {
        create!(Notification {
            user_id: ana.id,
            kind: "event_created",
            title: format!("Aviso {index}"),
            body: "Hola",
            channel: Channel::InApp,
        })
        .await?;
    }

    let theirs = create!(Notification {
        user_id: luis.id,
        kind: "event_created",
        title: "x",
        body: "y",
        channel: Channel::InApp
    })
    .await?;

    let list = app.get("/api/v1/notifications?per_page=2").acting_as(&ana).await;
    list.assert_ok()
        .assert_json_path("meta.total", 3)
        .assert_json_path("meta.unread_count", 3)
        .assert_json_count_at("data", 2);

    let first = list.json()["data"][0]["id"].as_i64().unwrap();

    app.patch(format!("/api/v1/notifications/{first}/read"))
        .acting_as(&ana)
        .await
        .assert_ok();
    app.patch(format!("/api/v1/notifications/{}/read", theirs.id))
        .acting_as(&ana)
        .await
        .assert_not_found();

    app.get("/api/v1/notifications?unread=1")
        .acting_as(&ana)
        .await
        .assert_json_path("meta.total", 2);

    app.post("/api/v1/notifications/mark-all-read")
        .acting_as(&ana)
        .await
        .assert_ok();
    app.delete("/api/v1/notifications/read")
        .acting_as(&ana)
        .await
        .assert_ok();

    app.get("/api/v1/notifications")
        .acting_as(&ana)
        .await
        .assert_json_path("meta.total", 0);

    Ok(())
}

#[laravel::test]
async fn profiles_update_and_accounts_deactivate(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    support::user("luis@example.com").await?;

    app.patch("/api/v1/user/profile")
        .acting_as(&ana)
        .json(json!({ "username": "luis" }))
        .await
        .assert_invalid(&["username"]);

    app.patch("/api/v1/user/profile")
        .acting_as(&ana)
        .json(json!({ "name": "Ana María", "email": "ana@example.com" }))
        .await
        .assert_ok()
        .assert_json_path("data.name", "Ana María");

    app.patch("/api/v1/user/vocal-profile")
        .acting_as(&ana)
        .json(json!({ "voice_type": "mezzo_soprano", "comfortable_key": "G", "can_lead": true }))
        .await
        .assert_ok()
        .assert_json_path("data.voice_type", "mezzo_soprano");

    app.delete("/api/v1/user").acting_as(&ana).await.assert_ok();

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "ana@example.com", "password": "password" }))
        .await
        .assert_forbidden();

    Ok(())
}
