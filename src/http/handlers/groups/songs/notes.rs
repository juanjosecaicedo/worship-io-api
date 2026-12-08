//! Personal notes: each member sees and edits only their own...

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::http::json::{self, ApiResponse};
use crate::models::{Group, GroupPolicy, GroupSong, GroupSongSection, SectionType, SongNote, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NoteInput {
    pub section_id: Option<i64>,
    #[serde(rename = "type")]
    pub kind: SectionType,
    #[validate(required, max_length(5000))]
    pub content: String,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    let notes = SongNote::query()
        .filter(SongNote::group_song_id.eq(group_song.id) & SongNote::user_id.eq(user.id))
        .with(SongNote::section)
        .order_by(SongNote::id)
        .get()
        .await?;

    Ok(json::data(notes))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
    Valid(input): Valid<NoteInput>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    ensure_section_of(&group_song, input.section_id).await?;

    let mut note = create!(SongNote {
        user_id: user.id,
        group_song_id: group_song.id,
        section_id: input.section_id,
        kind: input.kind,
        content: input.content,
    })
    .await?;
    note.load(SongNote::section).await?;

    Ok(json::created("group_songs.note_created_success", note))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
    mut song_note: SongNote,
    Valid(input): Valid<NoteInput>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    if song_note.user_id != user.id {
        return Err(json::abort(403, "group_songs.only_owner_edit_note"));
    }

    ensure_section_of(&group_song, input.section_id).await?;

    update!(song_note {
        section_id: input.section_id,
        kind: input.kind,
        content: input.content,
    })
    .await?;

    Ok(json::saved("group_songs.note_updated_success", song_note))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _group_song: GroupSong,
    song_note: SongNote,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    if song_note.user_id != user.id {
        return Err(json::abort(403, "group_songs.only_owner_delete_note"));
    }

    song_note.delete().await?;

    Ok(json::message("group_songs.note_deleted_success"))
}

async fn ensure_section_of(song: &GroupSong, section_id: Option<i64>) -> laravel::Result<()> {
    let Some(section_id) = section_id else {
        return Ok(());
    };

    let belongs = GroupSongSection::query()
        .filter(GroupSongSection::id.eq(section_id) & GroupSongSection::group_song_id.eq(song.id))
        .exists()
        .await?;

    if !belongs {
        laravel::validation::invalid!(section_id => crate::lang::t("group_songs.section_not_found"));
    }

    Ok(())
}
