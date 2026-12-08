//! Messages of a chat: read in pages by id, sent once per `client_id`, edited and deleted by their author.

use std::collections::BTreeMap;

use laravel::auth::Authenticated;
use laravel::broadcast;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::events::{ConversationUpdated, MessageSent, MessageUpdated};
use crate::http::json_api::{self, ApiResult, MESSAGES};
use crate::jobs::NotifyChatMessage;
use crate::lang;
use crate::models::{
    AttachmentType, Conversation, ConversationMember, Event, GroupPolicy, GroupSong, Message, MessageReaction, Setlist,
    User,
};

#[laravel::query]
pub struct Window {
    before: Option<i64>,
    after: Option<i64>,
    #[default = 30]
    #[validate(min_value(1), max_value(100))]
    limit: u64,
}

#[laravel::input]
pub struct Attachment {
    #[serde(rename = "type")]
    pub kind: AttachmentType,
    #[validate(required)]
    pub id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewMessage {
    #[validate(max_length(4000))]
    pub body: Option<String>,
    pub reply_to_id: Option<i64>,
    pub attachment: Option<Attachment>,
    #[validate(max_length(64))]
    pub client_id: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditMessage {
    #[validate(required, max_length(4000))]
    pub body: String,
}

/// The latest messages, or those `before` / `after` a message id, always oldest first.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    conversation: Conversation,
    Query(window): Query<Window>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &conversation.owner().await?).await?;

    let query = Message::query()
        .filter(Message::conversation_id.eq(conversation.id))
        .with((Message::user, Message::reactions));

    let mut messages = match (window.before, window.after) {
        (_, Some(after)) => {
            query
                .filter(Message::id.gt(after))
                .order_by(Message::id)
                .limit(window.limit)
                .get()
                .await?
        }
        (before, None) => {
            let mut newest_first = query
                .filter(before.map(|before| Message::id.lt(before)))
                .order_by(Message::id.desc())
                .limit(window.limit)
                .get()
                .await?;
            newest_first.reverse();
            newest_first
        }
    };

    let has_more = messages.len() as u64 == window.limit;
    let data = present(&mut messages, user.id).await?;

    Ok(json_api::collection(&MESSAGES, data)?.meta("has_more", has_more))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut conversation: Conversation,
    Valid(input): Valid<NewMessage>,
) -> ApiResult {
    let group = conversation.owner().await?;
    user.authorize(GroupPolicy::view, &group).await?;

    let body = input
        .body
        .as_deref()
        .map(str::trim)
        .filter(|body| !body.is_empty())
        .map(str::to_owned);

    if body.is_none() && input.attachment.is_none() {
        invalid!(body => lang::t("chat.body_required"));
    }

    if let Some(client_id) = &input.client_id {
        let sent = Message::query()
            .filter(Message::user_id.eq(user.id) & Message::client_id.eq(client_id))
            .with((Message::user, Message::reactions))
            .first()
            .await?;

        if let Some(message) = sent {
            let mut messages = vec![message];
            let data = present(&mut messages, user.id).await?;
            return json_api::resource(&MESSAGES, data.into_iter().next());
        }
    }

    if let Some(reply_to) = input.reply_to_id {
        let same_chat = Message::query()
            .filter(Message::id.eq(reply_to) & Message::conversation_id.eq(conversation.id))
            .exists()
            .await?;

        if !same_chat {
            invalid!(reply_to_id => lang::t("chat.reply_not_found"));
        }
    }

    if let Some(attachment) = &input.attachment
        && !attachment_belongs(attachment, group.id).await?
    {
        invalid!(attachment => lang::t("chat.attachment_not_found"));
    }

    let message = create!(Message {
        conversation_id: conversation.id,
        user_id: Some(user.id),
        body,
        reply_to_id: input.reply_to_id,
        attachment_type: input.attachment.as_ref().map(|attachment| attachment.kind),
        attachment_id: input.attachment.as_ref().map(|attachment| attachment.id),
        client_id: input.client_id.clone(),
    })
    .await?;

    update!(conversation {
        last_message_at: Some(message.created_at)
    })
    .await?;
    mark_read(&conversation, user.id, message.id).await?;

    let mut messages = vec![message];
    messages[0].load((Message::user, Message::reactions)).await?;

    broadcast::event(MessageSent {
        conversation_id: conversation.id,
        message: broadcast_document(&mut messages).await?,
    })
    .to_others()
    .await?;
    announce(&conversation).await?;
    NotifyChatMessage {
        message_id: messages[0].id,
    }
    .dispatch()
    .await?;

    let data = present(&mut messages, user.id).await?;

    Ok(json_api::resource(&MESSAGES, data.into_iter().next())?.created())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut message: Message,
    Valid(input): Valid<EditMessage>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &message.parent().await?.owner().await?)
        .await?;
    laravel::abort_if(message.user_id != Some(user.id) || message.is_deleted(), 404)?;

    update!(message {
        body: Some(input.body.trim().to_owned()),
        edited_at: Some(laravel::now().timestamp()),
    })
    .await?;

    changed(message, user.id).await
}

/// Deletes for everyone: the author, or a group leader.
pub async fn destroy(Authenticated(user): Authenticated<User>, mut message: Message) -> ApiResult {
    let group = message.parent().await?.owner().await?;
    user.authorize(GroupPolicy::view, &group).await?;

    if message.user_id != Some(user.id) {
        user.authorize(GroupPolicy::manage, &group).await?;
    }

    update!(message {
        body: None,
        attachment_type: None,
        attachment_id: None,
        deleted_at: Some(laravel::now().timestamp()),
    })
    .await?;

    changed(message, user.id).await
}

/// Answers with the edited or deleted message and tells the chat about it.
async fn changed(mut message: Message, user_id: i64) -> ApiResult {
    message.load((Message::user, Message::reactions)).await?;
    let conversation = message.parent().await?;
    let mut messages = vec![message];

    broadcast::event(MessageUpdated {
        conversation_id: conversation.id,
        message: broadcast_document(&mut messages).await?,
    })
    .to_others()
    .await?;
    announce(&conversation).await?;

    let data = present(&mut messages, user_id).await?;
    json_api::resource(&MESSAGES, data.into_iter().next())
}

/// Tells every member of the chat's group to refresh that chat in their list.
pub async fn announce(conversation: &Conversation) -> laravel::Result<()> {
    for user_id in conversation.owner().await?.active_member_ids().await? {
        ConversationUpdated {
            user_id,
            conversation_id: conversation.id.to_string(),
        }
        .dispatch()
        .await?;
    }

    Ok(())
}

/// The message as everyone sees it: no `is_mine`, reactions with who reacted, and the author's `client_id` so
/// their other devices can match the optimistic copy.
async fn broadcast_document(messages: &mut [Message]) -> laravel::Result<Value> {
    let client_id = messages[0].client_id.clone();
    let mut item = present(messages, 0).await?.remove(0);

    if let Some(object) = item.as_object_mut() {
        object.remove("is_mine");
        object.insert("client_id".to_owned(), json!(client_id));
    }

    Ok(json_api::resource(&MESSAGES, item)?.into_value())
}

pub async fn respond(mut message: Message, user_id: i64) -> ApiResult {
    message.load((Message::user, Message::reactions)).await?;
    let mut messages = vec![message];
    let data = present(&mut messages, user_id).await?;

    json_api::resource(&MESSAGES, data.into_iter().next())
}

/// Moves the user's read mark forward, never back.
pub async fn mark_read(
    conversation: &Conversation,
    user_id: i64,
    message_id: i64,
) -> laravel::Result<ConversationMember> {
    let mut member = conversation.membership(user_id).await?;

    if member.last_read_message_id.is_none_or(|last| last < message_id) {
        update!(member {
            last_read_message_id: Some(message_id)
        })
        .await?;
    }

    Ok(member)
}

/// Messages as the app shows them: reactions counted, the quoted message, and nothing of a deleted one.
async fn present(messages: &mut [Message], user_id: i64) -> laravel::Result<Vec<Value>> {
    let quoted_ids: Vec<i64> = messages.iter().filter_map(|message| message.reply_to_id).collect();
    let quoted: BTreeMap<i64, Message> = if quoted_ids.is_empty() {
        BTreeMap::new()
    } else {
        Message::query()
            .filter(Message::id.is_in(&quoted_ids))
            .with(Message::user)
            .get()
            .await?
            .into_iter()
            .map(|message| (message.id, message))
            .collect()
    };

    let mut data = Vec::with_capacity(messages.len());
    for message in messages.iter() {
        let reactions = message
            .reactions
            .try_loaded()
            .map(<[MessageReaction]>::to_vec)
            .unwrap_or_default();
        let mut item = serde_json::to_value(message)?;

        if let Some(object) = item.as_object_mut() {
            object.remove("reactions");
            object.remove("client_id");
        }

        item["is_mine"] = json!(message.user_id == Some(user_id));
        item["is_deleted"] = json!(message.is_deleted());
        item["client_id"] = json!(if message.user_id == Some(user_id) {
            message.client_id.clone()
        } else {
            None
        });
        item["reactions"] = json!(summarize(&reactions, user_id));
        item["reply_to"] = match message.reply_to_id.and_then(|id| quoted.get(&id)) {
            Some(quote) => json!({
                "id": quote.id.to_string(),
                "body": if quote.is_deleted() { None } else { quote.body.clone() },
                "author": quote.user.as_ref().map(|author| author.name.clone()),
            }),
            None => Value::Null,
        };

        data.push(item);
    }

    Ok(data)
}

/// `[{ emoji, count, mine, user_ids }]`, in the order each emoji was first used.
pub fn summarize(reactions: &[MessageReaction], user_id: i64) -> Vec<Value> {
    let mut order: Vec<&str> = Vec::new();
    let mut people: BTreeMap<&str, Vec<i64>> = BTreeMap::new();

    for reaction in reactions {
        people
            .entry(reaction.emoji.as_str())
            .or_insert_with(|| {
                order.push(reaction.emoji.as_str());
                Vec::new()
            })
            .push(reaction.user_id);
    }

    order
        .into_iter()
        .map(|emoji| {
            let ids = &people[emoji];
            json!({
                "emoji": emoji,
                "count": ids.len(),
                "mine": ids.contains(&user_id),
                "user_ids": ids.iter().map(i64::to_string).collect::<Vec<_>>(),
            })
        })
        .collect()
}

async fn attachment_belongs(attachment: &Attachment, group_id: i64) -> laravel::Result<bool> {
    match attachment.kind {
        AttachmentType::Song => {
            GroupSong::query()
                .filter(GroupSong::id.eq(attachment.id) & GroupSong::group_id.eq(group_id))
                .exists()
                .await
        }
        AttachmentType::Event => {
            Event::query()
                .filter(Event::id.eq(attachment.id) & Event::group_id.eq(group_id))
                .exists()
                .await
        }
        AttachmentType::Setlist => match Setlist::find(attachment.id).await? {
            Some(setlist) => Ok(Event::find(setlist.event_id)
                .await?
                .is_some_and(|event| event.group_id == group_id)),
            None => Ok(false),
        },
    }
}
