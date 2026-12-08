//! What the chat publishes in real time. Each event carries a JSON:API document the app already knows how to read.
//! Messages go to `private-conversations.{id}`; list changes go to each member's `private-users.{id}`.

use laravel::event::Event;
use serde_json::Value;

#[derive(Event)]
#[event(broadcast(name = "message.sent", private = "conversations.{conversation_id}"))]
pub struct MessageSent {
    pub conversation_id: i64,
    pub message: Value,
}

#[derive(Event)]
#[event(broadcast(name = "message.updated", private = "conversations.{conversation_id}"))]
pub struct MessageUpdated {
    pub conversation_id: i64,
    pub message: Value,
}

/// Reactions changed on a message: `{ message_id, reactions: [{ emoji, count, user_ids }] }`.
#[derive(Event)]
#[event(broadcast(name = "message.reacted", private = "conversations.{conversation_id}"))]
pub struct ReactionChanged {
    pub conversation_id: i64,
    pub message_id: String,
    pub reactions: Value,
}

/// A chat of the user's group has news: refresh its row in the list and the unread count.
#[derive(Event)]
#[event(broadcast(name = "conversation.updated", private = "users.{user_id}"))]
pub struct ConversationUpdated {
    pub user_id: i64,
    pub conversation_id: String,
}
