//! Copies a song from the global catalog into a group's repertoire, sections included...

use laravel::auth::Authenticated;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;

use super::resource;
use crate::http::json::{self, ApiResponse};
use crate::models::{
    GlobalSong, GlobalSongSection, Group, GroupPolicy, GroupSong, GroupSongSection, MusicalKey, TimeSignature, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct Fork {
    pub custom_key: Option<MusicalKey>,
    #[validate(min_value(20), max_value(300))]
    pub custom_tempo: Option<i32>,
    pub custom_time_signature: Option<TimeSignature>,
    #[serde(default)]
    pub is_public: bool,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    global_song: GlobalSong,
    Valid(input): Valid<Fork>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    laravel::abort_unless(global_song.is_active, 404)?;

    let already_forked = GroupSong::query()
        .filter(GroupSong::group_id.eq(group.id) & GroupSong::global_song_id.eq(global_song.id))
        .exists()
        .await?;

    if already_forked {
        return Err(json::abort(409, "group_songs.already_forked"));
    }

    let sections = GlobalSongSection::query()
        .filter(GlobalSongSection::global_song_id.eq(global_song.id))
        .order_by(GlobalSongSection::order)
        .get()
        .await?;

    let mut song = db::transaction(async |_| {
        let song = create!(GroupSong {
            group_id: group.id,
            global_song_id: global_song.id,
            created_by: user.id,
            title: &global_song.title,
            author: global_song.author.clone(),
            custom_key: input.custom_key.or(global_song.original_key),
            custom_tempo: input.custom_tempo.or(global_song.tempo),
            custom_time_signature: input.custom_time_signature.or(global_song.time_signature),
            duration_seconds: global_song.duration_seconds,
            genre: global_song.genre.clone(),
            tags: global_song.tags.clone(),
            youtube_url: global_song.youtube_url.clone(),
            is_public: input.is_public,
        })
        .await?;

        for section in &sections {
            create!(GroupSongSection {
                group_song_id: song.id,
                global_section_id: section.id,
                kind: section.kind,
                label: &section.label,
                lyrics: section.lyrics.clone(),
                chords: section.chords.clone(),
                order: section.order,
            })
            .await?;
        }

        Ok(song)
    })
    .await?;

    song.load((
        GroupSong::sections.query(|sections| sections.order_by(GroupSongSection::order)),
        GroupSong::global_song,
    ))
    .await?;

    Ok(json::created("group_songs.forked_success", resource(&song)))
}
