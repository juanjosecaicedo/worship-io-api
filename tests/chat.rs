mod support;

use app::models::{Event, EventStatus, EventType, Group, GroupRole, GroupSong, Message};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn event_of(group: &Group) -> laravel::Result<Event> {
    let day = laravel::time::today().checked_add(4.days())?;

    create!(Event {
        group_id: group.id,
        title: "Servicio dominical",
        kind: EventType::Service,
        start_datetime: day.at(9, 0, 0, 0),
        end_datetime: day.at(11, 0, 0, 0),
        status: EventStatus::Scheduled,
    })
    .await
}

fn general(response: &laravel::testing::TestResponse) -> String {
    response.json()["data"][0]["id"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn members_chat_in_the_group_and_read_up_to_date(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let eva = support::user("eva@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let list = app
        .get(format!("/api/v1/groups/{}/conversations", group.id))
        .acting_as(&ana)
        .await;
    list.assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.type", "conversations")
        .assert_json_path("data.0.attributes.kind", "group")
        .assert_json_path("data.0.attributes.title", "General");
    let chat = general(&list);
    let messages = format!("/api/v1/conversations/{chat}/messages");

    let sent = app
        .post(&messages)
        .acting_as(&ana)
        .json(json!({ "body": "  ¿Quién trae el capo?  ", "client_id": "a-1" }))
        .await;
    sent.assert_created()
        .assert_json_path("data.type", "messages")
        .assert_json_path("data.attributes.body", "¿Quién trae el capo?")
        .assert_json_path("data.attributes.is_mine", true)
        .assert_json_path("data.relationships.user.data.id", ana.id.to_string());
    let first = support::id(&sent);

    app.post(&messages)
        .acting_as(&ana)
        .json(json!({ "body": "¿Quién trae el capo?", "client_id": "a-1" }))
        .await
        .assert_ok()
        .assert_json_path("data.id", first.to_string());

    app.get(format!("/api/v1/groups/{}/conversations", group.id))
        .acting_as(&luis)
        .await
        .assert_json_path("data.0.attributes.unread_count", 1)
        .assert_json_path("meta.unread_total", 1)
        .assert_json_path("data.0.attributes.last_message.author", ana.name.as_str())
        .assert_json_path("data.0.attributes.last_message.is_mine", false);

    app.put(format!("/api/v1/conversations/{chat}/read"))
        .acting_as(&luis)
        .json(json!({ "message_id": first }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.unread_count", 0);

    app.post(&messages)
        .acting_as(&luis)
        .json(json!({ "body": "Yo", "reply_to_id": first }))
        .await
        .assert_created()
        .assert_json_path("data.attributes.reply_to.id", first.to_string())
        .assert_json_path("data.attributes.reply_to.author", ana.name.as_str());

    app.get(&messages).acting_as(&eva).await.assert_not_found();
    app.post(&messages)
        .acting_as(&eva)
        .json(json!({ "body": "hola" }))
        .await
        .assert_not_found();
    app.get(format!("/api/v1/groups/{}/conversations", group.id))
        .acting_as(&eva)
        .await
        .assert_not_found();

    app.post(&messages)
        .acting_as(&ana)
        .json(json!({ "body": "   " }))
        .await
        .assert_json_path("errors.0.source.pointer", "/data/attributes/body");

    Ok(())
}

#[laravel::test]
async fn event_chats_are_open_to_the_whole_group(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let juan = support::user("juan@example.com").await?;
    let group = support::group_of(&ana).await?;
    let other = support::group_of(&juan).await?;
    support::join(&group, &juan, GroupRole::Musician).await?;

    let event = event_of(&group).await?;
    let song = create!(GroupSong {
        group_id: group.id,
        title: "Gracia sin fin"
    })
    .await?;
    let foreign = create!(GroupSong {
        group_id: other.id,
        title: "Ajena"
    })
    .await?;

    let chat = app
        .get(format!("/api/v1/events/{}/conversation", event.id))
        .acting_as(&juan)
        .await;
    chat.assert_ok()
        .assert_json_path("data.attributes.kind", "event")
        .assert_json_path("data.attributes.title", "Servicio dominical")
        .assert_json_path("data.relationships.event.data.id", event.id.to_string());
    let chat_id = support::id(&chat);

    app.get(format!("/api/v1/events/{}/conversation", event.id))
        .acting_as(&ana)
        .await
        .assert_json_path("data.id", chat_id.to_string());

    let messages = format!("/api/v1/conversations/{chat_id}/messages");

    app.post(&messages)
        .acting_as(&juan)
        .json(json!({ "body": "Repasen el coro", "attachment": { "type": "song", "id": song.id } }))
        .await
        .assert_created()
        .assert_json_path("data.attributes.attachment_type", "song")
        .assert_json_path("data.attributes.attachment_id", song.id);

    app.post(&messages)
        .acting_as(&juan)
        .json(json!({ "attachment": { "type": "song", "id": foreign.id } }))
        .await
        .assert_json_path("errors.0.source.pointer", "/data/attributes/attachment");

    app.get(format!("/api/v1/groups/{}/conversations", group.id))
        .acting_as(&ana)
        .await
        .assert_json_count_at("data", 2)
        .assert_json_path("data.0.attributes.kind", "group")
        .assert_json_path("data.1.attributes.unread_count", 1);

    Ok(())
}

#[laravel::test]
async fn authors_edit_and_leaders_delete(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let eva = support::user("eva@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;
    support::join(&group, &eva, GroupRole::Choir).await?;

    let chat = general(
        &app.get(format!("/api/v1/groups/{}/conversations", group.id))
            .acting_as(&ana)
            .await,
    );
    let sent = app
        .post(format!("/api/v1/conversations/{chat}/messages"))
        .acting_as(&luis)
        .json(json!({ "body": "Ensayo a las 7" }))
        .await;
    let message = support::id(&sent);

    app.patch(format!("/api/v1/messages/{message}"))
        .acting_as(&luis)
        .json(json!({ "body": "Ensayo a las 7:30" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.body", "Ensayo a las 7:30")
        .assert_json_path_where("data.attributes.edited_at", |at: String| !at.is_empty());

    app.patch(format!("/api/v1/messages/{message}"))
        .acting_as(&eva)
        .json(json!({ "body": "No" }))
        .await
        .assert_not_found();

    app.delete(format!("/api/v1/messages/{message}"))
        .acting_as(&eva)
        .await
        .assert_forbidden();

    app.delete(format!("/api/v1/messages/{message}"))
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.attributes.is_deleted", true)
        .assert_json_path("data.attributes.body", Value::Null);

    Ok(())
}

#[laravel::test]
async fn history_pages_by_id(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;
    let chat = general(
        &app.get(format!("/api/v1/groups/{}/conversations", group.id))
            .acting_as(&ana)
            .await,
    );
    let messages = format!("/api/v1/conversations/{chat}/messages");

    let conversation: i64 = chat.parse()?;
    let mut ids = Vec::new();
    for index in 0..35 {
        let message = create!(Message {
            conversation_id: conversation,
            user_id: Some(ana.id),
            body: Some(format!("Mensaje {index}")),
        })
        .await?;
        ids.push(message.id);
    }

    let latest = app.get(&messages).acting_as(&ana).await;
    latest
        .assert_ok()
        .assert_json_count_at("data", 30)
        .assert_json_path("meta.has_more", true)
        .assert_json_path("data.29.attributes.body", "Mensaje 34")
        .assert_json_path("data.0.attributes.body", "Mensaje 5");

    app.get(format!("{messages}?before={}", ids[5]))
        .acting_as(&ana)
        .await
        .assert_json_count_at("data", 5)
        .assert_json_path("meta.has_more", false)
        .assert_json_path("data.0.attributes.body", "Mensaje 0");

    app.get(format!("{messages}?after={}", ids[32]))
        .acting_as(&ana)
        .await
        .assert_json_count_at("data", 2)
        .assert_json_path("data.1.attributes.body", "Mensaje 34");

    Ok(())
}

#[laravel::test]
async fn reactions_count_once_per_person_and_chats_mute(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let chat = general(
        &app.get(format!("/api/v1/groups/{}/conversations", group.id))
            .acting_as(&ana)
            .await,
    );
    let message = support::id(
        &app.post(format!("/api/v1/conversations/{chat}/messages"))
            .acting_as(&ana)
            .json(json!({ "body": "Gracias equipo" }))
            .await,
    );
    let reactions = format!("/api/v1/messages/{message}/reactions");

    app.post(&reactions)
        .acting_as(&luis)
        .json(json!({ "emoji": "🙏" }))
        .await
        .assert_ok();
    app.post(&reactions)
        .acting_as(&luis)
        .json(json!({ "emoji": "🙏" }))
        .await
        .assert_json_path("data.attributes.reactions.0.count", 1);

    app.post(&reactions)
        .acting_as(&ana)
        .json(json!({ "emoji": "🙏" }))
        .await
        .assert_json_path("data.attributes.reactions.0.count", 2)
        .assert_json_path("data.attributes.reactions.0.mine", true);

    app.delete(format!("{reactions}/🙏"))
        .acting_as(&ana)
        .await
        .assert_json_path("data.attributes.reactions.0.count", 1)
        .assert_json_path("data.attributes.reactions.0.mine", false);

    app.patch(format!("/api/v1/conversations/{chat}/membership"))
        .acting_as(&luis)
        .json(json!({ "muted": true }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.is_muted", true);

    app.get(format!("/api/v1/groups/{}/conversations", group.id))
        .acting_as(&ana)
        .await
        .assert_json_path("data.0.attributes.is_muted", false);

    Ok(())
}

#[laravel::test]
async fn sending_is_limited_to_thirty_messages_a_minute(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;
    let chat = general(
        &app.get(format!("/api/v1/groups/{}/conversations", group.id))
            .acting_as(&ana)
            .await,
    );
    let messages = format!("/api/v1/conversations/{chat}/messages");

    for index in 0..30 {
        app.post(&messages)
            .acting_as(&ana)
            .json(json!({ "body": format!("{index}") }))
            .await
            .assert_created();
    }

    app.post(&messages)
        .acting_as(&ana)
        .json(json!({ "body": "uno más" }))
        .await
        .assert_status(429);

    Ok(())
}
