pub mod vocalists;

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;

use super::song_resource;
use crate::http::json::{self, ApiResponse};
use crate::models::{
    Event, Group, GroupPolicy, GroupSong, MusicalKey, Setlist, SetlistSong, SetlistSongVocalist, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct NewSetlistSong {
    #[validate(required, exists(GroupSong::id, filter = GroupSong::group_id.eq(route::<Group>("group"))))]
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

#[laravel::input]
pub struct Position {
    #[validate(required)]
    pub id: i64,
    #[validate(min_value(0), max_value(500))]
    pub order: i16,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Reorder {
    #[validate(required, max_items(200))]
    pub songs: Vec<Position>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    setlist: Setlist,
    Valid(input): Valid<NewSetlistSong>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    let exists = SetlistSong::query()
        .filter(SetlistSong::setlist_id.eq(setlist.id) & SetlistSong::group_song_id.eq(input.group_song_id))
        .exists()
        .await?;

    if exists {
        return Err(json::abort(409, "setlists.song_already_in_setlist"));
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

    Ok(json::created("setlists.song_added_success", song_resource(&song)))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    _setlist: Setlist,
    mut setlist_song: SetlistSong,
    Valid(input): Valid<EditSetlistSong>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(setlist_song { ..input }).await?;
    setlist_song
        .load((
            SetlistSong::group_song,
            SetlistSong::vocalists.with(SetlistSongVocalist::user),
        ))
        .await?;

    Ok(json::saved(
        "setlists.song_updated_success",
        song_resource(&setlist_song),
    ))
}

pub async fn reorder(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    setlist: Setlist,
    Valid(input): Valid<Reorder>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    for position in &input.songs {
        update!(SetlistSong::query()
            .filter(SetlistSong::id.eq(position.id) & SetlistSong::setlist_id.eq(setlist.id))
        {
            order: position.order,
        })
        .await?;
    }

    let songs = SetlistSong::query()
        .filter(SetlistSong::setlist_id.eq(setlist.id))
        .with(SetlistSong::group_song)
        .order_by(SetlistSong::order)
        .order_by(SetlistSong::id)
        .get()
        .await?;

    let data: Vec<_> = songs.iter().map(song_resource).collect();

    Ok(json::saved("setlists.reordered_success", data))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    _setlist: Setlist,
    setlist_song: SetlistSong,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    setlist_song.delete().await?;

    Ok(json::message("setlists.song_removed_success"))
}
