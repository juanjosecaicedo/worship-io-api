use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;

use super::{SectionInput, create_section, ensure_creator};
use crate::http::json::{self, ApiResponse};
use crate::models::{GlobalSong, GlobalSongSection, User};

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
    #[validate(required, max_items(100))]
    pub sections: Vec<Position>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    global_song: GlobalSong,
    Valid(input): Valid<SectionInput>,
) -> laravel::Result<ApiResponse> {
    ensure_creator(&global_song, &user, "global_songs.only_creator_add_sections")?;

    let section = create_section(&global_song, &input).await?;

    Ok(json::created("global_songs.section_added_success", section))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    global_song: GlobalSong,
    mut global_song_section: GlobalSongSection,
    Valid(input): Valid<SectionInput>,
) -> laravel::Result<ApiResponse> {
    ensure_creator(&global_song, &user, "global_songs.only_creator_edit_sections")?;

    update!(global_song_section {
        kind: input.kind,
        label: input.label,
        lyrics: input.lyrics,
        chords: input.chords.unwrap_or_else(|| serde_json::json!([])),
        order: input.order,
    })
    .await?;

    Ok(json::saved("global_songs.section_updated_success", global_song_section))
}

pub async fn reorder(
    Authenticated(user): Authenticated<User>,
    global_song: GlobalSong,
    Valid(input): Valid<Reorder>,
) -> laravel::Result<ApiResponse> {
    ensure_creator(&global_song, &user, "global_songs.only_creator_reorder_sections")?;

    for position in &input.sections {
        update!(GlobalSongSection::query()
            .filter(GlobalSongSection::id.eq(position.id))
            .filter(GlobalSongSection::global_song_id.eq(global_song.id))
        {
            order: position.order,
        })
        .await?;
    }

    let sections = GlobalSongSection::query()
        .filter(GlobalSongSection::global_song_id.eq(global_song.id))
        .order_by(GlobalSongSection::order)
        .get()
        .await?;

    Ok(json::saved("global_songs.section_reordered_success", sections))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    global_song: GlobalSong,
    global_song_section: GlobalSongSection,
) -> laravel::Result<ApiResponse> {
    ensure_creator(&global_song, &user, "global_songs.only_creator_delete_sections")?;

    global_song_section.delete().await?;

    Ok(json::message("global_songs.section_deleted_success"))
}
