use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;

use super::setlists::song_attributes;
use crate::http::json_api::{self, ApiResult, SETLIST_SONGS};
use crate::models::{GroupPolicy, GroupSong, MusicalKey, Setlist, SetlistSong, SetlistSongVocalist, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewSetlistSong {
    #[validate(required)]
    pub group_song_id: i64,
    #[validate(min_value(0), max_value(500))]
    pub order: i16,
    pub key_override: Option<MusicalKey>,
    #[validate(min_value(1))]
    pub duration_override: Option<i32>,
    #[validate(max_length(255))]
    pub notes: Option<String>,
}

#[laravel::input(fills = SetlistSong)]
#[validate(authenticated)]
pub struct EditSetlistSong {
    #[validate(min_value(0), max_value(500))]
    pub order: Sometimes<i16>,
    pub key_override: Sometimes<Option<MusicalKey>>,
    #[validate(min_value(1))]
    pub duration_override: Sometimes<Option<i32>>,
    #[validate(max_length(255))]
    pub notes: Sometimes<Option<String>>,
}

/// Adds one of the group's own songs to the setlist...
pub async fn store(
    Authenticated(user): Authenticated<User>,
    setlist: Setlist,
    Valid(input): Valid<NewSetlistSong>,
) -> ApiResult {
    let group = setlist.parent().await?.owner().await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    let belongs = GroupSong::query()
        .filter(GroupSong::id.eq(input.group_song_id) & GroupSong::group_id.eq(group.id))
        .exists()
        .await?;

    if !belongs {
        laravel::validation::invalid!(group_song_id => crate::lang::t("setlists.song_not_belongs_to_group"));
    }

    let exists = SetlistSong::query()
        .filter(SetlistSong::setlist_id.eq(setlist.id) & SetlistSong::group_song_id.eq(input.group_song_id))
        .exists()
        .await?;

    if exists {
        return Err(json_api::abort(409, "setlists.song_already_in_setlist"));
    }

    let mut song = create!(SetlistSong {
        setlist_id: setlist.id,
        group_song_id: input.group_song_id,
        order: input.order,
        key_override: input.key_override,
        duration_override: input.duration_override,
        notes: input.notes,
    })
    .await?;
    song.load(SetlistSong::group_song).await?;

    Ok(json_api::resource(&SETLIST_SONGS, song_attributes(&song))?
        .created()
        .message("setlists.song_added_success"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut setlist_song: SetlistSong,
    Valid(input): Valid<EditSetlistSong>,
) -> ApiResult {
    user.authorize(
        GroupPolicy::manage,
        &setlist_song.parent().await?.parent().await?.owner().await?,
    )
    .await?;

    update!(setlist_song { ..input }).await?;
    setlist_song
        .load((
            SetlistSong::group_song,
            SetlistSong::vocalists.with(SetlistSongVocalist::user),
        ))
        .await?;

    Ok(json_api::resource(&SETLIST_SONGS, song_attributes(&setlist_song))?.message("setlists.song_updated_success"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, setlist_song: SetlistSong) -> ApiResult {
    user.authorize(
        GroupPolicy::manage,
        &setlist_song.parent().await?.parent().await?.owner().await?,
    )
    .await?;

    setlist_song.delete().await?;

    json_api::message("setlists.song_removed_success")
}
