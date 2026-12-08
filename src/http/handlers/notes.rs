//! Personal notes on a song: each member sees and edits only their own...

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::json_api::{self, ApiResult, SONG_NOTES};
use crate::lang;
use crate::models::{GroupPolicy, GroupSong, GroupSongSection, SectionType, SongNote, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NoteInput {
    pub section_id: Option<i64>,
    #[serde(rename = "type")]
    pub kind: SectionType,
    #[validate(required, max_length(5000))]
    pub content: String,
}

pub async fn index(Authenticated(user): Authenticated<User>, group_song: GroupSong) -> ApiResult {
    user.authorize(GroupPolicy::view, &group_song.owner().await?).await?;

    let notes = SongNote::query()
        .filter(SongNote::group_song_id.eq(group_song.id) & SongNote::user_id.eq(user.id))
        .with(SongNote::section)
        .order_by(SongNote::id)
        .get()
        .await?;

    json_api::collection(&SONG_NOTES, notes)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group_song: GroupSong,
    Valid(input): Valid<NoteInput>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &group_song.owner().await?).await?;

    ensure_section_of(group_song.id, input.section_id).await?;

    let mut note = create!(SongNote {
        user_id: user.id,
        group_song_id: group_song.id,
        section_id: input.section_id,
        kind: input.kind,
        content: input.content,
    })
    .await?;
    note.load(SongNote::section).await?;

    Ok(json_api::resource(&SONG_NOTES, note)?
        .created()
        .message("group_songs.note_created_success"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut song_note: SongNote,
    Valid(input): Valid<NoteInput>,
) -> ApiResult {
    ensure_owner(&user, &song_note)?;
    ensure_section_of(song_note.group_song_id, input.section_id).await?;

    update!(song_note {
        section_id: input.section_id,
        kind: input.kind,
        content: input.content
    })
    .await?;

    Ok(json_api::resource(&SONG_NOTES, song_note)?.message("group_songs.note_updated_success"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, song_note: SongNote) -> ApiResult {
    ensure_owner(&user, &song_note)?;

    song_note.delete().await?;

    json_api::message("group_songs.note_deleted_success")
}

/// Someone else's note answers as if it didn't exist...
fn ensure_owner(user: &User, note: &SongNote) -> laravel::Result<()> {
    laravel::abort_if(note.user_id != user.id, 404)
}

async fn ensure_section_of(song_id: i64, section_id: Option<i64>) -> laravel::Result<()> {
    let Some(section_id) = section_id else {
        return Ok(());
    };

    let belongs = GroupSongSection::query()
        .filter(GroupSongSection::id.eq(section_id) & GroupSongSection::group_song_id.eq(song_id))
        .exists()
        .await?;

    if !belongs {
        invalid!(section_id => lang::t("group_songs.section_not_found"));
    }

    Ok(())
}
