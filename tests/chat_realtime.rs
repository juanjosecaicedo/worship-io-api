mod support;

use app::events::{ConversationUpdated, MessageSent, MessageUpdated, ReactionChanged};
use app::models::{Group, GroupRole, User};
use laravel::broadcast;
use laravel::testing::prelude::*;
use serde_json::Value;

fn with_reverb() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "worship-io-test"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
        ])
        .create()
}

async fn general_chat(app: &Application, group: &Group, user: &User) -> String {
    app.get(format!("/api/v1/groups/{}/conversations", group.id))
        .acting_as(user)
        .await
        .json()["data"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[laravel::test]
async fn messages_reach_the_chat_and_every_members_list(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;
    let chat = general_chat(&app, &group, &ana).await;
    let channel = format!("private-conversations.{chat}");
    let broadcasts = broadcast::fake();

    let sent = app
        .post(format!("/api/v1/conversations/{chat}/messages"))
        .acting_as(&ana)
        .header("X-Socket-ID", "1234.5678")
        .json(json!({ "body": "Ensayo a las 7", "client_id": "a-1" }))
        .await;
    sent.assert_created();
    let message = support::id(&sent);

    broadcasts.assert_broadcasted_where::<MessageSent>(|event| {
        event.name == "message.sent"
            && event.channels == [channel.clone()]
            && event.socket.as_deref() == Some("1234.5678")
            && event.payload["message"]["data"]["attributes"]["body"] == "Ensayo a las 7"
            && event.payload["message"]["data"]["attributes"]["client_id"] == "a-1"
            && event.payload["message"]["data"]["attributes"].get("is_mine").is_none()
    });
    broadcasts.assert_broadcasted_times::<ConversationUpdated>(2);
    broadcasts.assert_broadcasted_where::<ConversationUpdated>(|event| {
        event.channels == [format!("private-users.{}", luis.id)] && event.payload["conversation_id"] == chat.as_str()
    });

    app.post(format!("/api/v1/messages/{message}/reactions"))
        .acting_as(&luis)
        .json(json!({ "emoji": "🙏" }))
        .await
        .assert_ok();
    broadcasts.assert_broadcasted_where::<ReactionChanged>(|event| {
        event.channels == [channel.clone()]
            && event.payload["message_id"] == message.to_string().as_str()
            && event.payload["reactions"][0]["count"] == 1
            && event.payload["reactions"][0]["user_ids"][0] == luis.id.to_string().as_str()
    });

    app.patch(format!("/api/v1/messages/{message}"))
        .acting_as(&ana)
        .json(json!({ "body": "Ensayo a las 7:30" }))
        .await
        .assert_ok();
    app.delete(format!("/api/v1/messages/{message}"))
        .acting_as(&ana)
        .await
        .assert_ok();
    broadcasts.assert_broadcasted_times::<MessageUpdated>(2);
    broadcasts.assert_broadcasted_where::<MessageUpdated>(|event| {
        event.payload["message"]["data"]["attributes"]["is_deleted"] == true
    });

    Ok(())
}

#[laravel::test(app = with_reverb)]
async fn only_group_members_may_listen_to_a_chat(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let eva = support::user("eva@example.com").await?;
    let group = support::group_of(&ana).await?;
    let chat = general_chat(&app, &group, &ana).await;
    let auth = |channel: String| json!({ "socket_id": "1234.5678", "channel_name": channel });

    let granted = app
        .post("/api/v1/broadcasting/auth")
        .acting_as(&ana)
        .json(auth(format!("private-conversations.{chat}")))
        .await;
    granted.assert_ok();
    assert!(granted.json()["auth"].as_str().unwrap().starts_with("test-key:"));
    app.post("/api/v1/broadcasting/auth")
        .acting_as(&eva)
        .json(auth(format!("private-conversations.{chat}")))
        .await
        .assert_forbidden();

    let presence = app
        .post("/api/v1/broadcasting/auth")
        .acting_as(&ana)
        .json(auth(format!("presence-chat.{chat}")))
        .await;
    presence.assert_ok();
    let member: Value = serde_json::from_str(presence.json()["channel_data"].as_str().unwrap())?;
    assert_eq!(member["user_info"]["name"], ana.name.as_str());

    app.post("/api/v1/broadcasting/auth")
        .acting_as(&ana)
        .json(auth(format!("private-users.{}", ana.id)))
        .await
        .assert_ok();
    app.post("/api/v1/broadcasting/auth")
        .acting_as(&eva)
        .json(auth(format!("private-users.{}", ana.id)))
        .await
        .assert_forbidden();
    app.post("/api/v1/broadcasting/auth")
        .json(auth(format!("private-users.{}", ana.id)))
        .await
        .assert_unauthorized();

    Ok(())
}
