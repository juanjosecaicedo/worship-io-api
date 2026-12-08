//! What the app publishes in real time. Chat:  Each event carries a JSON:API document the app already knows how to read.
//! Messages go to `private-conversations.{id}`; list changes go to each member's `private-users.{id}`.

use laravel::event::Event;
use serde_json::{Value, json};

use crate::models::User;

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

/// Someone saved a change to a song while others have it open. `change` says what:
/// `song` (details), `section` (added or edited; `data` is the section), `section_deleted`,
/// `sections_order` or `arrangement`. Sent on the song's presence channel, where `client-focus`
/// whispers also say which section and line each person is on.
#[derive(Event)]
#[event(broadcast(name = "song.changed", presence = "songs.{song_id}"))]
pub struct SongChanged {
    pub song_id: i64,
    pub change: String,
    pub section_id: Option<String>,
    pub by: Value,
    pub data: Value,
}

impl SongChanged {
    pub fn new(song_id: i64, change: &str, by: &User) -> Self {
        Self {
            song_id,
            change: change.to_owned(),
            section_id: None,
            by: json!({ "id": by.id.to_string(), "name": by.name }),
            data: Value::Null,
        }
    }

    pub fn section(mut self, section_id: i64) -> Self {
        self.section_id = Some(section_id.to_string());
        self
    }

    pub fn data(mut self, data: Value) -> Self {
        self.data = data;
        self
    }

    /// Publishes it to everyone on the song except the device that made the change.
    pub async fn publish(self) -> laravel::Result<()> {
        laravel::broadcast::event(self).to_others().await
    }
}
