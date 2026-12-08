use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Event, Group, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConversationKind {
    Group,
    Event,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentType {
    Song,
    Setlist,
    Event,
}

/// A group's general chat, or the chat of one of its events. Every active member of the group may read and write
/// in both; event attendees are the ones notified.
#[model]
pub struct Conversation {
    pub id: i64,
    pub group_id: i64,
    pub event_id: Option<i64>,
    pub kind: ConversationKind,
    pub title: Option<String>,
    pub last_message_at: Option<Timestamp>,
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group: BelongsTo<Group>,
    #[belongs_to]
    pub event: BelongsTo<Option<Event>>,
    #[has_many]
    pub messages: HasMany<Message>,
}

impl Conversation {
    pub async fn owner(&self) -> laravel::Result<Group> {
        Group::find_or_fail(self.group_id).await
    }

    /// The group's general chat, created the first time anyone asks for it.
    pub async fn general_of(group: &Group) -> laravel::Result<Conversation> {
        Conversation::first_or_create(
            Conversation::group_id.eq(group.id) & Conversation::kind.eq(ConversationKind::Group),
            create!(Conversation { title: "General", .. }),
        )
        .await
    }

    /// The event's chat, created the first time anyone asks for it.
    pub async fn of_event(event: &Event) -> laravel::Result<Conversation> {
        Conversation::first_or_create(
            Conversation::event_id.eq(event.id),
            create!(Conversation {
                group_id: event.group_id,
                kind: ConversationKind::Event,
                title: &event.title,
                ..
            }),
        )
        .await
    }

    /// The user's row in this chat: where they stopped reading and whether they muted it.
    pub async fn membership(&self, user_id: i64) -> laravel::Result<ConversationMember> {
        ConversationMember::first_or_create(
            ConversationMember::conversation_id.eq(self.id) & ConversationMember::user_id.eq(user_id),
            create!(ConversationMember { .. }),
        )
        .await
    }

    /// Messages from others after the user's last read one.
    pub async fn unread_for(&self, user_id: i64) -> laravel::Result<u64> {
        let last_read = ConversationMember::query()
            .filter(ConversationMember::conversation_id.eq(self.id) & ConversationMember::user_id.eq(user_id))
            .first()
            .await?
            .and_then(|member| member.last_read_message_id)
            .unwrap_or(0);

        Message::query()
            .filter(Message::conversation_id.eq(self.id) & Message::id.gt(last_read))
            .filter(Message::user_id.ne(user_id) & Message::deleted_at.is_null())
            .count()
            .await
    }
}

#[model]
pub struct ConversationMember {
    pub id: i64,
    pub conversation_id: i64,
    pub user_id: i64,
    pub last_read_message_id: Option<i64>,
    pub muted_until: Option<Timestamp>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub conversation: BelongsTo<Conversation>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl ConversationMember {
    pub fn is_muted(&self) -> bool {
        self.muted_until.is_some_and(|until| until > laravel::now().timestamp())
    }
}

#[model]
pub struct Message {
    pub id: i64,
    #[serde(skip)]
    pub conversation_id: i64,
    pub user_id: Option<i64>,
    pub body: Option<String>,
    pub reply_to_id: Option<i64>,
    pub attachment_type: Option<AttachmentType>,
    pub attachment_id: Option<i64>,
    pub client_id: Option<String>,
    pub edited_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub conversation: BelongsTo<Conversation>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
    #[has_many]
    pub reactions: HasMany<MessageReaction>,
}

impl Message {
    pub async fn parent(&self) -> laravel::Result<Conversation> {
        Conversation::find_or_fail(self.conversation_id).await
    }

    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }
}

#[model]
pub struct MessageReaction {
    pub id: i64,
    #[serde(skip)]
    pub message_id: i64,
    pub user_id: i64,
    pub emoji: String,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub message: BelongsTo<Message>,
}
