mod support;

use app::models::{Channel, Notification, UserPreference};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn preferences_are_one_resource_over_the_defaults(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;

    app.patch("/api/v1/me/preferences")
        .acting_as(&ana)
        .json(json!({ "preferences": { "theme": "dark", "language": "en", "notifications_push": "false" } }))
        .await
        .assert_ok()
        .assert_json_path("data.type", "preferences")
        .assert_json_path("data.id", ana.id.to_string())
        .assert_json_path("data.attributes.appearance.theme", "dark")
        .assert_json_path("data.attributes.appearance.language", "en")
        .assert_json_path("data.attributes.notifications.push", "false")
        .assert_json_path("data.attributes.setlist.font_size", "medium")
        .assert_json_path("meta.defaults.theme", "system");

    app.patch("/api/v1/me/preferences")
        .acting_as(&ana)
        .json(json!({ "preferences": { "nonsense": "x" } }))
        .await
        .assert_json_path("errors.0.source.pointer", "/data/attributes/preferences");

    app.delete("/api/v1/me/preferences/theme")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.attributes.appearance.theme", "system");

    assert!(!UserPreference::is_enabled(ana.id, "notifications_push").await?);

    app.delete("/api/v1/me/preferences").acting_as(&ana).await.assert_ok();
    assert!(UserPreference::is_enabled(ana.id, "notifications_push").await?);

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
        .assert_json_path("data.0.type", "notifications")
        .assert_json_path("meta.page.total", 3)
        .assert_json_path("meta.unread_count", 3)
        .assert_json_count_at("data", 2)
        .assert_json_path_where("links.next", |next: String| next.contains("page=2"));

    let first = list.json()["data"][0]["id"].as_str().unwrap().to_owned();

    app.patch(format!("/api/v1/notifications/{first}"))
        .acting_as(&ana)
        .json(json!({ "read": true }))
        .await
        .assert_ok()
        .assert_json_path_where("data.attributes.read_at", |read_at: String| !read_at.is_empty());

    app.patch(format!("/api/v1/notifications/{}", theirs.id))
        .acting_as(&ana)
        .json(json!({ "read": true }))
        .await
        .assert_not_found();

    app.get("/api/v1/notifications?unread=1")
        .acting_as(&ana)
        .await
        .assert_json_path("meta.page.total", 2);

    app.put("/api/v1/notifications/read").acting_as(&ana).await.assert_ok();
    app.delete("/api/v1/notifications/read")
        .acting_as(&ana)
        .await
        .assert_ok();

    app.get("/api/v1/notifications")
        .acting_as(&ana)
        .await
        .assert_json_path("meta.page.total", 0);

    Ok(())
}

#[laravel::test]
async fn profiles_update_and_accounts_deactivate(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    support::user("luis@example.com").await?;

    app.patch("/api/v1/me")
        .acting_as(&ana)
        .json(json!({ "username": "luis" }))
        .await
        .assert_json_path("errors.0.source.pointer", "/data/attributes/username");

    app.patch("/api/v1/me")
        .acting_as(&ana)
        .json(json!({ "name": "Ana María", "email": "ana@example.com" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.name", "Ana María");

    app.put("/api/v1/me/vocal-profile")
        .acting_as(&ana)
        .json(json!({ "voice_type": "mezzo_soprano", "comfortable_key": "G", "can_lead": true }))
        .await
        .assert_ok()
        .assert_json_path("data.type", "vocal-profiles")
        .assert_json_path("data.attributes.voice_type", "mezzo_soprano");

    app.put("/api/v1/me/device")
        .acting_as(&ana)
        .json(json!({ "fcm_token": "device-token" }))
        .await
        .assert_ok();

    app.delete("/api/v1/me").acting_as(&ana).await.assert_ok();

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "ana@example.com", "password": "password" }))
        .await
        .assert_forbidden();

    Ok(())
}
