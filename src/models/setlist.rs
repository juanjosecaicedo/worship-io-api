use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Event, GroupSong, MusicalKey, User};

#[model]
pub struct Setlist {
    pub id: i64,
    #[serde(skip)]
    pub event_id: i64,
    pub created_by: Option<i64>,
    pub name: String,
    pub notes: Option<String>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub event: BelongsTo<Event>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
    #[has_many]
    pub songs: HasMany<SetlistSong>,
}

#[model]
pub struct SetlistSong {
    pub id: i64,
    #[serde(skip)]
    pub setlist_id: i64,
    pub group_song_id: i64,
    #[default]
    pub order: i16,
    pub key_override: Option<MusicalKey>,
    pub duration_override: Option<i32>,
    pub notes: Option<String>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub setlist: BelongsTo<Setlist>,
    #[belongs_to]
    pub group_song: BelongsTo<GroupSong>,
    #[has_many]
    pub vocalists: HasMany<SetlistSongVocalist>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VocalRole {
    Lead,
    Harmony,
    Choir,
}

#[model]
pub struct SetlistSongVocalist {
    pub id: i64,
    #[serde(skip)]
    pub setlist_song_id: i64,
    pub user_id: i64,
    pub vocal_role: VocalRole,
    pub key_override: Option<MusicalKey>,
    pub notes: Option<String>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub setlist_song: BelongsTo<SetlistSong>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Setlist {
    pub async fn parent(&self) -> laravel::Result<Event> {
        Event::find_or_fail(self.event_id).await
    }
}

impl SetlistSong {
    pub async fn parent(&self) -> laravel::Result<Setlist> {
        Setlist::find_or_fail(self.setlist_id).await
    }
}

impl SetlistSongVocalist {
    pub async fn parent(&self) -> laravel::Result<SetlistSong> {
        SetlistSong::find_or_fail(self.setlist_song_id).await
    }
}
