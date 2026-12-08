//! The key the signed-in vocalist prefers to sing a song in...

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;

use crate::http::json_api::{self, ApiResult, SONG_KEYS};
use crate::models::{GroupPolicy, GroupSong, MusicalKey, User, UserSongKey};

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

pub async fn show(Authenticated(user): Authenticated<User>, group_song: GroupSong) -> ApiResult {
    user.authorize(GroupPolicy::view, &group_song.owner().await?).await?;

    let key = UserSongKey::query()
        .filter(UserSongKey::user_id.eq(user.id) & UserSongKey::group_song_id.eq(group_song.id))
        .first()
        .await?;

    json_api::resource(&SONG_KEYS, key)
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group_song: GroupSong,
    Valid(input): Valid<KeyInput>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &group_song.owner().await?).await?;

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

    Ok(json_api::resource(&SONG_KEYS, key)?.message("group_songs.user_key_saved"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, group_song: GroupSong) -> ApiResult {
    user.authorize(GroupPolicy::view, &group_song.owner().await?).await?;

    UserSongKey::query()
        .filter(UserSongKey::user_id.eq(user.id) & UserSongKey::group_song_id.eq(group_song.id))
        .delete()
        .await?;

    json_api::message("group_songs.user_key_deleted")
}
