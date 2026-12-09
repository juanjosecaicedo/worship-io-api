use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::events::SongChanged;
use crate::http::json_api::{self, ApiResult, GROUP_SONG_SECTIONS};
use crate::models::{GlobalSongSection, GroupPolicy, GroupSong, GroupSongSection, SectionType, User};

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
    #[validate(exists(GlobalSongSection::id))]
    pub global_section_id: Option<i64>,
    /// The revision the editor started from; a save over a newer one is refused with a `409`.
    pub revision: Option<i32>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group_song: GroupSong,
    Valid(input): Valid<SectionInput>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group_song.owner().await?).await?;

    let section = create_section(&group_song, &input).await?;
    announce(&section, "section", &user).await?;

    Ok(json_api::resource(&GROUP_SONG_SECTIONS, section)?
        .created()
        .message("group_songs.section_added_success"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut group_song_section: GroupSongSection,
    Valid(input): Valid<SectionInput>,
) -> ApiResult {
    let song = group_song_section.parent().await?;
    user.authorize(GroupPolicy::manage, &song.owner().await?).await?;

    if input
        .revision
        .is_some_and(|revision| revision != group_song_section.revision)
    {
        return Err(json_api::abort(409, "group_songs.section_conflict"));
    }

    let revision = group_song_section.revision + 1;

    update!(group_song_section {
        kind: input.kind,
        label: input.label,
        lyrics: input.lyrics,
        chords: input.chords.unwrap_or_else(|| json!([])),
        order: input.order,
        global_section_id: input.global_section_id,
        revision,
    })
    .await?;
    announce(&group_song_section, "section", &user).await?;

    Ok(json_api::resource(&GROUP_SONG_SECTIONS, group_song_section)?.message("group_songs.section_updated_success"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, group_song_section: GroupSongSection) -> ApiResult {
    let song = group_song_section.parent().await?;
    user.authorize(GroupPolicy::manage, &song.owner().await?).await?;

    let deleted = SongChanged::new(song.id, "section_deleted", &user).section(group_song_section.id);
    group_song_section.delete().await?;
    deleted.publish().await?;

    json_api::message("group_songs.section_deleted_success")
}

pub async fn create_section(song: &GroupSong, section: &SectionInput) -> laravel::Result<GroupSongSection> {
    create!(GroupSongSection {
        group_song_id: song.id,
        global_section_id: section.global_section_id,
        kind: section.kind,
        label: &section.label,
        lyrics: section.lyrics.clone(),
        chords: section.chords.clone().unwrap_or_else(|| json!([])),
        order: section.order,
    })
    .await
}

async fn announce(section: &GroupSongSection, change: &str, by: &User) -> laravel::Result<()> {
    SongChanged::new(section.group_song_id, change, by)
        .section(section.id)
        .data(json_api::resource(&GROUP_SONG_SECTIONS, section)?.into_value())
        .publish()
        .await
}
