//! The key each vocalist prefers to sing a song in...

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;

use crate::http::json::{self, ApiResponse};
use crate::models::{Group, GroupPolicy, GroupSong, MusicalKey, User, UserSongKey};

#[laravel::input]
#[validate(authenticated)]
pub struct KeyInput {
    pub preferred_key: MusicalKey,
    #[serde(default)]
    #[validate(min_value(0), max_value(12))]
    pub capo: i16,
    #[validate(max_length(255))]
    pub notes: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    let key = mine(&user, &group_song).await?;

    Ok(json::data(key))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
    Valid(input): Valid<KeyInput>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    let key = UserSongKey::update_or_create(
        UserSongKey::user_id.eq(user.id) & UserSongKey::group_song_id.eq(group_song.id),
        create!(UserSongKey {
            preferred_key: input.preferred_key,
            capo: input.capo,
            notes: input.notes,
            ..
        }),
    )
    .await?;

    Ok(json::saved("group_songs.user_key_saved", key))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    UserSongKey::query()
        .filter(UserSongKey::user_id.eq(user.id) & UserSongKey::group_song_id.eq(group_song.id))
        .delete()
        .await?;

    Ok(json::message("group_songs.user_key_deleted"))
}

async fn mine(user: &User, song: &GroupSong) -> laravel::Result<Option<UserSongKey>> {
    UserSongKey::query()
        .filter(UserSongKey::user_id.eq(user.id) & UserSongKey::group_song_id.eq(song.id))
        .first()
        .await
}
