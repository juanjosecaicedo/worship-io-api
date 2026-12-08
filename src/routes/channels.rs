use laravel::auth::Authenticated;
use laravel::broadcast::{Channels, Member};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Conversation, GroupPolicy, GroupSong, User};

/// Served at `POST /api/v1/broadcasting/auth` with the app's Bearer token, not the web session.
pub fn routes(channel: &mut Channels) {
    channel.private("conversations.{conversation}", conversation);
    channel.presence("chat.{conversation}", presence);
    channel.private("users.{user_id}", own_channel);
    channel.presence("songs.{group_song}", song);
}

pub fn channels() -> Channels {
    let mut channels = Channels::default();
    routes(&mut channels);
    channels
}

/// Every active member of the chat's group, event chats included.
async fn conversation(conversation: Conversation, Authenticated(user): Authenticated<User>) -> laravel::Result<bool> {
    conversation.owner().await?.has_member(user.id).await
}

/// Who is in the chat right now, for "en línea" and "escribiendo…" (sent as client whispers).
async fn presence(
    conversation: Conversation,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Option<Member>> {
    if !conversation.owner().await?.has_member(user.id).await? {
        return Ok(None);
    }

    Ok(Some(Member::new(
        user.id.to_string(),
        json!({ "id": user.id.to_string(), "name": user.name }),
    )?))
}

async fn own_channel(Params(user_id): Params<i64>, Authenticated(user): Authenticated<User>) -> bool {
    user_id == user.id
}

/// Everyone in the group who has the song open, and whether they may edit it.
async fn song(group_song: GroupSong, Authenticated(user): Authenticated<User>) -> laravel::Result<Option<Member>> {
    let group = group_song.owner().await?;

    if !group.has_member(user.id).await? {
        return Ok(None);
    }

    let can_edit = user.can(GroupPolicy::manage, &group).await?;

    Ok(Some(Member::new(
        user.id.to_string(),
        json!({ "id": user.id.to_string(), "name": user.name, "can_edit": can_edit }),
    )?))
}
