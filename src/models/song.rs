use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Group, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum MusicalKey {
    C,
    #[serde(rename = "C#")]
    CSharp,
    Db,
    D,
    #[serde(rename = "D#")]
    DSharp,
    Eb,
    E,
    F,
    #[serde(rename = "F#")]
    FSharp,
    Gb,
    G,
    #[serde(rename = "G#")]
    GSharp,
    Ab,
    A,
    #[serde(rename = "A#")]
    ASharp,
    Bb,
    B,
    Cm,
    #[serde(rename = "C#m")]
    CSharpMinor,
    Dm,
    #[serde(rename = "D#m")]
    DSharpMinor,
    Ebm,
    Em,
    Fm,
    #[serde(rename = "F#m")]
    FSharpMinor,
    Gm,
    #[serde(rename = "G#m")]
    GSharpMinor,
    Am,
    #[serde(rename = "A#m")]
    ASharpMinor,
    Bbm,
    Bm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum TimeSignature {
    #[serde(rename = "4/4")]
    FourFour,
    #[serde(rename = "3/4")]
    ThreeFour,
    #[serde(rename = "6/8")]
    SixEight,
    #[serde(rename = "12/8")]
    TwelveEight,
    #[serde(rename = "2/4")]
    TwoFour,
    #[serde(rename = "5/4")]
    FiveFour,
    #[serde(rename = "7/8")]
    SevenEight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SectionType {
    Intro,
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Outro,
    Instrumental,
    /// A short musical bridge between sections, apart from a full instrumental.
    Interlude,
    Tag,
    Vamp,
}

#[model]
pub struct GlobalSong {
    pub id: i64,
    pub created_by: Option<i64>,
    pub title: String,
    pub author: Option<String>,
    pub original_key: Option<MusicalKey>,
    pub tempo: Option<i32>,
    pub time_signature: Option<TimeSignature>,
    pub duration_seconds: Option<i32>,
    pub genre: Option<String>,
    #[default]
    pub tags: Json<Vec<String>>,
    pub youtube_url: Option<String>,
    pub spotify_url: Option<String>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
    #[has_many]
    pub sections: HasMany<GlobalSongSection>,
}

impl GlobalSong {
    pub fn matches(term: &str) -> Condition {
        GlobalSong::title.contains(term) | GlobalSong::author.contains(term)
    }

    pub fn is_created_by(&self, user: &User) -> bool {
        self.created_by == Some(user.id)
    }
}

#[model]
pub struct GlobalSongSection {
    pub id: i64,
    #[serde(skip)]
    pub global_song_id: i64,
    #[column("type")]
    #[serde(rename = "type")]
    pub kind: SectionType,
    pub label: String,
    pub lyrics: Option<String>,
    #[default]
    pub chords: serde_json::Value,
    #[default]
    pub order: i16,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub global_song: BelongsTo<GlobalSong>,
}

#[model]
pub struct GroupSong {
    pub id: i64,
    pub group_id: i64,
    pub global_song_id: Option<i64>,
    pub created_by: Option<i64>,
    pub title: String,
    pub author: Option<String>,
    pub custom_key: Option<MusicalKey>,
    pub custom_tempo: Option<i32>,
    pub custom_time_signature: Option<TimeSignature>,
    pub duration_seconds: Option<i32>,
    pub genre: Option<String>,
    #[default]
    pub tags: Json<Vec<String>>,
    pub youtube_url: Option<String>,
    #[default]
    pub is_public: bool,
    pub sections_order: Option<Json<Vec<i64>>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group: BelongsTo<Group>,
    #[belongs_to]
    pub global_song: BelongsTo<Option<GlobalSong>>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
    #[has_many]
    pub sections: HasMany<GroupSongSection>,
    #[has_many]
    pub arrangement: HasMany<SongArrangementItem>,
    #[has_many]
    pub user_song_keys: HasMany<UserSongKey>,
}

impl GroupSong {
    pub fn matches(term: &str) -> Condition {
        GroupSong::title.contains(term) | GroupSong::author.contains(term)
    }

    pub fn is_forked(&self) -> bool {
        self.global_song_id.is_some()
    }
}

#[model]
pub struct GroupSongSection {
    pub id: i64,
    #[serde(skip)]
    pub group_song_id: i64,
    pub global_section_id: Option<i64>,
    #[column("type")]
    #[serde(rename = "type")]
    pub kind: SectionType,
    pub label: String,
    pub lyrics: Option<String>,
    #[default]
    pub chords: serde_json::Value,
    #[default]
    pub order: i16,
    /// Bumped on every save; a save that names an older revision is refused.
    #[default]
    pub revision: i32,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group_song: BelongsTo<GroupSong>,
    #[has_many(foreign_key = "section_id")]
    pub notes: HasMany<SongNote>,
}

/// One step of a song's arrangement: which section plays, in what place, how many times.
/// A section is written once and can appear in the arrangement several times.
#[model]
pub struct SongArrangementItem {
    pub id: i64,
    #[serde(skip)]
    pub group_song_id: i64,
    pub section_id: i64,
    pub position: i16,
    pub repeat: i16,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group_song: BelongsTo<GroupSong>,
    #[belongs_to(foreign_key = "section_id")]
    pub section: BelongsTo<GroupSongSection>,
}

#[model]
pub struct SongNote {
    pub id: i64,
    pub user_id: i64,
    #[serde(skip)]
    pub group_song_id: i64,
    pub section_id: Option<i64>,
    #[column("type")]
    #[serde(rename = "type")]
    pub kind: SectionType,
    pub content: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group_song: BelongsTo<GroupSong>,
    #[belongs_to(foreign_key = "section_id")]
    pub section: BelongsTo<Option<GroupSongSection>>,
}

#[model]
pub struct UserSongKey {
    pub id: i64,
    #[serde(skip)]
    pub user_id: i64,
    #[serde(skip)]
    pub group_song_id: i64,
    pub preferred_key: MusicalKey,
    #[default]
    pub capo: i16,
    pub notes: Option<String>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group_song: BelongsTo<GroupSong>,
}

impl GroupSong {
    pub async fn owner(&self) -> laravel::Result<Group> {
        Group::find_or_fail(self.group_id).await
    }
}

impl GroupSongSection {
    pub async fn parent(&self) -> laravel::Result<GroupSong> {
        GroupSong::find_or_fail(self.group_song_id).await
    }
}

impl SongNote {
    pub async fn parent(&self) -> laravel::Result<GroupSong> {
        GroupSong::find_or_fail(self.group_song_id).await
    }
}
