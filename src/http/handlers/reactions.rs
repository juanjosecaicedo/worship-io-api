//! Reactions on a message: `POST { "emoji": "🙏" }` adds mine, `DELETE /reactions/{emoji}` takes it back.

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;
use serde::Deserialize;

use crate::events::ReactionChanged;
use crate::http::handlers::messages::{respond, summarize};
use crate::http::json_api::ApiResult;
use crate::models::{GroupPolicy, Message, MessageReaction, User};
use laravel::broadcast;

#[laravel::input]
#[validate(authenticated)]
pub struct Reaction {
    #[validate(required, max_length(16))]
    pub emoji: String,
}

#[derive(Deserialize)]
pub struct EmojiParams {
    emoji: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    message: Message,
    Valid(input): Valid<Reaction>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &message.parent().await?.owner().await?)
        .await?;
    laravel::abort_if(message.is_deleted(), 404)?;

    MessageReaction::first_or_create(
        MessageReaction::message_id.eq(message.id)
            & MessageReaction::user_id.eq(user.id)
            & MessageReaction::emoji.eq(&input.emoji),
        create!(MessageReaction { .. }),
    )
    .await?;

    reacted(&message).await?;
    respond(message, user.id).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    message: Message,
    Params(params): Params<EmojiParams>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &message.parent().await?.owner().await?)
        .await?;

    MessageReaction::query()
        .filter(MessageReaction::message_id.eq(message.id) & MessageReaction::user_id.eq(user.id))
        .filter(MessageReaction::emoji.eq(&params.emoji))
        .delete()
        .await?;

    reacted(&message).await?;
    respond(message, user.id).await
}

async fn reacted(message: &Message) -> laravel::Result<()> {
    let reactions = MessageReaction::query()
        .filter(MessageReaction::message_id.eq(message.id))
        .order_by(MessageReaction::id)
        .get()
        .await?;

    broadcast::event(ReactionChanged {
        conversation_id: message.conversation_id,
        message_id: message.id.to_string(),
        reactions: serde_json::json!(summarize(&reactions, 0)),
    })
    .to_others()
    .await
}
