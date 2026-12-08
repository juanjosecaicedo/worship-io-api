use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};

use super::catalog_songs::ensure_creator;
use crate::http::json_api::{self, ApiResult, GLOBAL_SONG_SECTIONS};
use crate::models::{GlobalSong, GlobalSongSection, SectionType, User};

#[laravel::input]
#[validate(authenticated)]
pub struct SectionInput {
    #[serde(rename = "type")]
    pub kind: SectionType,
    #[validate(required, max_length(50))]
    pub label: String,
    pub lyrics: Option<String>,
    pub chords: Option<Value>,
    #[validate(min_value(0), max_value(500))]
    pub order: i16,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    global_song: GlobalSong,
    Valid(input): Valid<SectionInput>,
) -> ApiResult {
    ensure_creator(&global_song, &user, "global_songs.only_creator_add_sections")?;

    let section = create_section(&global_song, &input).await?;

    Ok(json_api::resource(&GLOBAL_SONG_SECTIONS, section)?
        .created()
        .message("global_songs.section_added_success"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut global_song_section: GlobalSongSection,
    Valid(input): Valid<SectionInput>,
) -> ApiResult {
    let song = GlobalSong::find_or_fail(global_song_section.global_song_id).await?;
    ensure_creator(&song, &user, "global_songs.only_creator_edit_sections")?;

    update!(global_song_section {
        kind: input.kind,
        label: input.label,
        lyrics: input.lyrics,
        chords: input.chords.unwrap_or_else(|| json!([])),
        order: input.order,
    })
    .await?;

    Ok(json_api::resource(&GLOBAL_SONG_SECTIONS, global_song_section)?.message("global_songs.section_updated_success"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, global_song_section: GlobalSongSection) -> ApiResult {
    let song = GlobalSong::find_or_fail(global_song_section.global_song_id).await?;
    ensure_creator(&song, &user, "global_songs.only_creator_delete_sections")?;

    global_song_section.delete().await?;

    json_api::message("global_songs.section_deleted_success")
}

pub async fn create_section(song: &GlobalSong, section: &SectionInput) -> laravel::Result<GlobalSongSection> {
    create!(GlobalSongSection {
        global_song_id: song.id,
        kind: section.kind,
        label: &section.label,
        lyrics: section.lyrics.clone(),
        chords: section.chords.clone().unwrap_or_else(|| json!([])),
        order: section.order,
    })
    .await
}
