//! How far the user has read a chat: `{ "message_id": 42 }`.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::events::ConversationUpdated;
use crate::http::handlers::conversations;
use crate::http::handlers::messages::mark_read;
use crate::http::json_api::{self, ApiResult, CONVERSATIONS};
use crate::lang;
use crate::models::{Conversation, GroupPolicy, Message, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Read {
    #[validate(required)]
    pub message_id: i64,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    conversation: Conversation,
    Valid(input): Valid<Read>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &conversation.owner().await?).await?;

    let in_chat = Message::query()
        .filter(Message::id.eq(input.message_id) & Message::conversation_id.eq(conversation.id))
        .exists()
        .await?;

    if !in_chat {
        invalid!(message_id => lang::t("chat.message_not_found"));
    }

    mark_read(&conversation, user.id, input.message_id).await?;

    // The user's other devices clear their unread badge.
    ConversationUpdated {
        user_id: user.id,
        conversation_id: conversation.id.to_string(),
    }
    .dispatch()
    .await?;

    json_api::resource(&CONVERSATIONS, conversations::attributes(&conversation, user.id).await?)
}
