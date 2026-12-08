use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use super::{SectionInput, create_section};
use crate::http::json::{self, ApiResponse};
use crate::models::{Group, GroupPolicy, GroupSong, GroupSongSection, User};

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
    group: Group,
    group_song: GroupSong,
    Valid(input): Valid<SectionInput>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    let section = create_section(&group_song, &input).await?;

    Ok(json::created("group_songs.section_added_success", section))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _group_song: GroupSong,
    mut group_song_section: GroupSongSection,
    Valid(input): Valid<SectionInput>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(group_song_section {
        kind: input.kind,
        label: input.label,
        lyrics: input.lyrics,
        chords: input.chords.unwrap_or_else(|| json!([])),
        order: input.order,
        global_section_id: input.global_section_id,
    })
    .await?;

    Ok(json::saved("group_songs.section_updated_success", group_song_section))
}

pub async fn reorder(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
    Valid(input): Valid<Reorder>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    for position in &input.sections {
        update!(GroupSongSection::query()
            .filter(GroupSongSection::id.eq(position.id))
            .filter(GroupSongSection::group_song_id.eq(group_song.id))
        {
            order: position.order,
        })
        .await?;
    }

    let sections = GroupSongSection::query()
        .filter(GroupSongSection::group_song_id.eq(group_song.id))
        .order_by(GroupSongSection::order)
        .order_by(GroupSongSection::id)
        .get()
        .await?;

    Ok(json::saved("group_songs.section_reordered_success", sections))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _group_song: GroupSong,
    group_song_section: GroupSongSection,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    group_song_section.delete().await?;

    Ok(json::message("group_songs.section_deleted_success"))
}
