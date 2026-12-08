//! The chats of a group: its general chat first, then one per event that has a chat.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::chat;
use crate::http::json_api::{self, ApiResult, CONVERSATIONS};
use crate::models::{Conversation, ConversationKind, ConversationMember, Event, Group, GroupPolicy, Message, User};

pub async fn index(Authenticated(user): Authenticated<User>, group: Group) -> ApiResult {
    user.authorize(GroupPolicy::view, &group).await?;

    Conversation::general_of(&group).await?;

    let mut conversations = Conversation::query()
        .filter(Conversation::group_id.eq(group.id))
        .with(Conversation::event)
        .get()
        .await?;

    conversations.sort_by_key(|conversation| {
        (
            conversation.kind != ConversationKind::Group,
            std::cmp::Reverse(conversation.last_message_at),
            std::cmp::Reverse(conversation.id),
        )
    });

    let mut data = Vec::with_capacity(conversations.len());
    let mut unread_total = 0;
    for conversation in &conversations {
        let item = attributes(conversation, user.id).await?;
        unread_total += item["unread_count"].as_u64().unwrap_or(0);
        data.push(item);
    }

    Ok(json_api::collection(&CONVERSATIONS, data)?
        .meta("unread_total", unread_total)
        .meta("history_months", chat::history_months(group.id).await?))
}

pub async fn show(Authenticated(user): Authenticated<User>, mut conversation: Conversation) -> ApiResult {
    user.authorize(GroupPolicy::view, &conversation.owner().await?).await?;
    conversation.load(Conversation::event).await?;

    json_api::resource(&CONVERSATIONS, attributes(&conversation, user.id).await?)
}

/// An event's chat, created the first time someone opens it.
pub async fn of_event(Authenticated(user): Authenticated<User>, event: Event) -> ApiResult {
    user.authorize(GroupPolicy::view, &event.owner().await?).await?;

    let mut conversation = Conversation::of_event(&event).await?;
    conversation.load(Conversation::event).await?;

    json_api::resource(&CONVERSATIONS, attributes(&conversation, user.id).await?)
}

/// A chat with what the list needs: unread count, the last message and whether the user muted it.
pub async fn attributes(conversation: &Conversation, user_id: i64) -> laravel::Result<Value> {
    let mut data = serde_json::to_value(conversation)?;

    let last = Message::query()
        .filter(Message::conversation_id.eq(conversation.id))
        .with(Message::user)
        .order_by(Message::id.desc())
        .first()
        .await?;

    let muted = ConversationMember::query()
        .filter(ConversationMember::conversation_id.eq(conversation.id) & ConversationMember::user_id.eq(user_id))
        .first()
        .await?
        .is_some_and(|member| member.is_muted());

    data["unread_count"] = json!(conversation.unread_for(user_id).await?);
    data["is_muted"] = json!(muted);
    data["last_message"] = match last {
        Some(message) => json!({
            "id": message.id.to_string(),
            "body": if message.is_deleted() { None } else { message.body.clone() },
            "attachment_type": message.attachment_type,
            "author": message.user.as_ref().map(|author| author.name.clone()),
            "is_mine": message.user_id == Some(user_id),
            "created_at": message.created_at,
        }),
        None => Value::Null,
    };

    Ok(data)
}
