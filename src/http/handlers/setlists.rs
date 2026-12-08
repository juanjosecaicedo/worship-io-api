use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use super::songs;
use crate::http::json_api::{self, ApiResult, SETLISTS};
use crate::models::{Event, GroupPolicy, GroupSong, GroupSongSection, Setlist, SetlistSong, SetlistSongVocalist, User};

#[laravel::input(fills = Setlist)]
#[validate(authenticated)]
pub struct NewSetlist {
    #[validate(required, max_length(150))]
    pub name: String,
    pub notes: Option<String>,
    pub is_active: Sometimes<bool>,
}

#[laravel::input(fills = Setlist)]
#[validate(authenticated)]
pub struct EditSetlist {
    #[validate(required, max_length(150))]
    pub name: Sometimes<String>,
    pub notes: Sometimes<Option<String>>,
    pub is_active: Sometimes<bool>,
}

pub async fn index(Authenticated(user): Authenticated<User>, event: Event) -> ApiResult {
    user.authorize(GroupPolicy::view, &event.owner().await?).await?;

    let setlists = Setlist::query()
        .filter(Setlist::event_id.eq(event.id))
        .with(Setlist::creator)
        .with_count(Setlist::songs)
        .order_by(Setlist::id)
        .get()
        .await?;

    json_api::collection(&SETLISTS, setlists)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    event: Event,
    Valid(input): Valid<NewSetlist>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &event.owner().await?).await?;

    let mut setlist = create!(Setlist {
        event_id: event.id,
        created_by: user.id,
        ..input
    })
    .await?;
    setlist.load(Setlist::creator).await?;

    Ok(json_api::resource(&SETLISTS, setlist)?
        .created()
        .message("setlists.created_success"))
}

/// The setlist with its songs (and their sections) and vocalists, plus its total length in seconds...
pub async fn show(Authenticated(user): Authenticated<User>, mut setlist: Setlist) -> ApiResult {
    user.authorize(GroupPolicy::view, &setlist.parent().await?.owner().await?)
        .await?;

    setlist
        .load((
            Setlist::creator,
            Setlist::songs
                .query(|songs| songs.order_by(SetlistSong::order).order_by(SetlistSong::id))
                .with((
                    SetlistSong::group_song
                        .with(GroupSong::sections.query(|sections| sections.order_by(GroupSongSection::order))),
                    SetlistSong::vocalists.with(SetlistSongVocalist::user),
                )),
        ))
        .await?;

    let mut data = serde_json::to_value(&setlist)?;
    data["songs"] = json!(setlist.songs.iter().map(song_attributes).collect::<Vec<_>>());
    data["total_duration"] = json!(total_duration(&setlist.songs));

    json_api::resource(&SETLISTS, data)
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut setlist: Setlist,
    Valid(input): Valid<EditSetlist>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &setlist.parent().await?.owner().await?)
        .await?;

    update!(setlist { ..input }).await?;
    setlist.load(Setlist::creator).await?;

    Ok(json_api::resource(&SETLISTS, setlist)?.message("setlists.updated_success"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, setlist: Setlist) -> ApiResult {
    user.authorize(GroupPolicy::manage, &setlist.parent().await?.owner().await?)
        .await?;

    setlist.delete().await?;

    json_api::message("setlists.deleted_success")
}

/// A setlist song with the key it's played in: its own override, or the group's key for the song...
pub fn song_attributes(song: &SetlistSong) -> Value {
    let mut data = serde_json::to_value(song).unwrap_or_default();

    match song.group_song.try_loaded() {
        Some(group_song) => {
            data["effective_key"] = json!(song.key_override.or(group_song.custom_key));
            data["group_song"] = songs::attributes(group_song);
        }
        None => data["effective_key"] = json!(song.key_override),
    }

    data
}

fn total_duration(songs: &[SetlistSong]) -> i64 {
    songs
        .iter()
        .map(|song| {
            let own = song
                .group_song
                .try_loaded()
                .and_then(|group_song| group_song.duration_seconds);
            i64::from(song.duration_override.or(own).unwrap_or(0))
        })
        .sum()
}
