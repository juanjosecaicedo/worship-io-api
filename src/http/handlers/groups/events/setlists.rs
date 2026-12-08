pub mod songs;

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::http::handlers::groups::songs as group_songs;
use crate::http::json::{self, ApiResponse};
use crate::models::{
    Event, Group, GroupPolicy, GroupSong, GroupSongSection, Setlist, SetlistSong, SetlistSongVocalist, User, VocalRole,
};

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

pub async fn index(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event: Event,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    let setlists = Setlist::query()
        .filter(Setlist::event_id.eq(event.id))
        .with(Setlist::creator)
        .with_count(Setlist::songs)
        .order_by(Setlist::id)
        .get()
        .await?;

    Ok(json::data(setlists))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event: Event,
    Valid(input): Valid<NewSetlist>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    let mut setlist = create!(Setlist {
        event_id: event.id,
        created_by: user.id,
        ..input
    })
    .await?;
    setlist.load(Setlist::creator).await?;

    Ok(json::created("setlists.created_success", setlist))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    mut setlist: Setlist,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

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
    data["songs"] = json!(setlist.songs.iter().map(song_resource).collect::<Vec<_>>());
    data["total_duration"] = json!(total_duration(&setlist.songs));

    Ok(json::data(data))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    mut setlist: Setlist,
    Valid(input): Valid<EditSetlist>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(setlist { ..input }).await?;
    setlist.load(Setlist::creator).await?;

    Ok(json::saved("setlists.updated_success", setlist))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    setlist: Setlist,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    setlist.delete().await?;

    Ok(json::message("setlists.deleted_success"))
}

/// A setlist song with its effective key and its vocalists grouped by role...
pub fn song_resource(song: &SetlistSong) -> Value {
    let mut data = serde_json::to_value(song).unwrap_or_default();

    if let Some(group_song) = song.group_song.try_loaded() {
        data["effective_key"] = json!(song.key_override.or(group_song.custom_key));
        data["group_song"] = group_songs::resource(group_song);
    } else {
        data["effective_key"] = json!(song.key_override);
    }

    if let Some(vocalists) = song.vocalists.try_loaded() {
        let of = |role: VocalRole| vocalists.iter().filter(|v| v.vocal_role == role).collect::<Vec<_>>();

        data["vocalists"] = json!({
            "lead": of(VocalRole::Lead),
            "harmony": of(VocalRole::Harmony),
            "choir": of(VocalRole::Choir),
        });
    }

    data
}

/// Seconds, from each song's override or its own duration...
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
