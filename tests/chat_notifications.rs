mod support;

use app::actions::{chat, subscriptions};
use app::jobs::SendPushNotification;
use app::models::{
    Conversation, Event, EventStatus, EventType, Group, GroupRole, Message, PaymentGateway, SubscriptionPlan, User,
};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn with_device(email: &str) -> laravel::Result<User> {
    let mut user = support::user(email).await?;
    update!(user {
        fcm_token: Some("device-token".to_owned())
    })
    .await?;

    Ok(user)
}

async fn message_at(conversation: &Conversation, author: &User, body: &str, days_ago: i64) -> laravel::Result<Message> {
    create!(Message {
        conversation_id: conversation.id,
        user_id: Some(author.id),
        body: Some(body.to_owned()),
        created_at: laravel::now().minus(days_ago.days()).timestamp(),
    })
    .await
}

async fn bodies(group: &Group) -> laravel::Result<Vec<Option<String>>> {
    let general = Conversation::general_of(group).await?;

    Message::query()
        .filter(Message::conversation_id.eq(general.id))
        .order_by(Message::id)
        .pluck(Message::body)
        .await
}

#[laravel::test]
async fn new_messages_push_to_members_who_want_them(app: Application) -> laravel::Result<()> {
    let ana = with_device("ana@example.com").await?;
    let luis = with_device("luis@example.com").await?;
    let eva = with_device("eva@example.com").await?;
    let sol = with_device("sol@example.com").await?;
    let pepe = support::user("pepe@example.com").await?;
    let group = support::group_of(&ana).await?;
    for member in [&luis, &eva, &sol, &pepe] {
        support::join(&group, member, GroupRole::Vocalist).await?;
    }
    let chat = Conversation::general_of(&group).await?;

    app.patch(format!("/api/v1/conversations/{}/membership", chat.id))
        .acting_as(&eva)
        .json(json!({ "muted": true }))
        .await
        .assert_ok();
    app.patch("/api/v1/me/preferences")
        .acting_as(&sol)
        .json(json!({ "preferences": { "notifications_chat": "false" } }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.notifications.chat", "false");

    let pushes = queue::fake().only::<SendPushNotification>();
    let sent = app
        .post(format!("/api/v1/conversations/{}/messages", chat.id))
        .acting_as(&ana)
        .json(json!({ "body": "Ensayo a las 7" }))
        .await;
    sent.assert_created();
    let message = support::id(&sent).to_string();

    pushes.assert_pushed_times::<SendPushNotification>(1);
    pushes.assert_pushed_where::<SendPushNotification>(|push| {
        push.user_id == luis.id
            && push.title == "Alabanza Central"
            && push.body == format!("{}: Ensayo a las 7", ana.name)
            && push.data["type"] == "chat_message"
            && push.data["message_id"] == message
    });

    Ok(())
}

#[laravel::test]
async fn event_chats_push_only_to_people_involved(app: Application) -> laravel::Result<()> {
    let ana = with_device("ana@example.com").await?;
    let luis = with_device("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;
    let day = laravel::time::today().checked_add(4.days())?;
    let event = create!(Event {
        group_id: group.id,
        title: "Servicio dominical",
        kind: EventType::Service,
        start_datetime: day.at(9, 0, 0, 0),
        end_datetime: day.at(11, 0, 0, 0),
        status: EventStatus::Scheduled,
    })
    .await?;
    let chat = Conversation::of_event(&event).await?;
    let messages = format!("/api/v1/conversations/{}/messages", chat.id);
    let pushes = queue::fake().only::<SendPushNotification>();

    app.post(&messages)
        .acting_as(&ana)
        .json(json!({ "body": "¿Quién abre?" }))
        .await
        .assert_created();
    pushes.assert_nothing_pushed();

    app.post(&messages)
        .acting_as(&luis)
        .json(json!({ "body": "Yo abro" }))
        .await
        .assert_created();
    pushes.assert_pushed_where::<SendPushNotification>(|push| {
        push.user_id == ana.id && push.title == "Servicio dominical"
    });
    pushes.assert_pushed_times::<SendPushNotification>(1);

    Ok(())
}

#[laravel::test]
async fn free_groups_keep_twelve_months_of_history(app: Application) -> laravel::Result<()> {
    app.seed(app::seeders::plans).await;
    let ana = support::user("ana@example.com").await?;
    let free = support::group_of(&ana).await?;
    let paid = support::group_of(&ana).await?;

    let church = SubscriptionPlan::query()
        .filter(SubscriptionPlan::slug.eq("church"))
        .with(SubscriptionPlan::features)
        .first()
        .await?
        .unwrap();
    let subscription = subscriptions::subscribe(&ana, &church, PaymentGateway::Manual).await?;
    assert!(subscriptions::assign_group(&subscription, &church, paid.id).await?);

    for group in [&free, &paid] {
        let general = Conversation::general_of(group).await?;
        message_at(&general, &ana, "Del año pasado", 400).await?;
        message_at(&general, &ana, "De este mes", 10).await?;
    }

    app.get(format!("/api/v1/groups/{}/conversations", free.id))
        .acting_as(&ana)
        .await
        .assert_json_path("meta.history_months", 12);
    app.get(format!("/api/v1/groups/{}/conversations", paid.id))
        .acting_as(&ana)
        .await
        .assert_json_path("meta.history_months", Value::Null);

    chat::prune_history().await?;

    assert_eq!(bodies(&free).await?, [Some("De este mes".to_owned())]);
    assert_eq!(bodies(&paid).await?.len(), 2);

    Ok(())
}
