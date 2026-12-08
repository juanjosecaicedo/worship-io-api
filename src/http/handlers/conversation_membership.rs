//! The user's settings for one chat: `{ "muted": true }` silences its push notifications.

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::conversations;
use crate::http::json_api::{self, ApiResult, CONVERSATIONS};
use crate::models::{Conversation, GroupPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Membership {
    pub muted: bool,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    conversation: Conversation,
    Valid(input): Valid<Membership>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &conversation.owner().await?).await?;

    let mut member = conversation.membership(user.id).await?;
    let muted_until = if input.muted {
        Some(laravel::now().checked_add(100.years())?.timestamp())
    } else {
        None
    };
    update!(member { muted_until }).await?;

    json_api::resource(&CONVERSATIONS, conversations::attributes(&conversation, user.id).await?)
}
