//! The shared catalog that every group can copy songs from...

use laravel::auth::Authenticated;
use laravel::db::{self, Json as DbJson};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::Sometimes;

use super::catalog_sections::{SectionInput, create_section};
use crate::http::json_api::{self, ApiResult, GLOBAL_SONGS};
use crate::models::{GlobalSong, GlobalSongSection, MusicalKey, TimeSignature, User};

#[laravel::input(fills = GlobalSong)]
#[validate(authenticated)]
pub struct NewSong {
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(max_length(150))]
    pub author: Option<String>,
    pub original_key: Option<MusicalKey>,
    #[validate(min_value(20), max_value(300))]
    pub tempo: Option<i32>,
    pub time_signature: Option<TimeSignature>,
    #[validate(min_value(1))]
    pub duration_seconds: Option<i32>,
    #[validate(max_length(50))]
    pub genre: Option<String>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(max_items(20), each(max_length(30)))]
    pub tags: Vec<String>,
    #[validate(url, max_length(500))]
    pub youtube_url: Option<String>,
    #[validate(url, max_length(500))]
    pub spotify_url: Option<String>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(max_items(50))]
    pub sections: Vec<SectionInput>,
}

#[laravel::input(fills = GlobalSong)]
#[validate(authenticated)]
pub struct EditSong {
    #[validate(required, max_length(200))]
    pub title: Sometimes<String>,
    #[validate(max_length(150))]
    pub author: Sometimes<Option<String>>,
    pub original_key: Sometimes<Option<MusicalKey>>,
    #[validate(min_value(20), max_value(300))]
    pub tempo: Sometimes<Option<i32>>,
    pub time_signature: Sometimes<Option<TimeSignature>>,
    #[validate(min_value(1))]
    pub duration_seconds: Sometimes<Option<i32>>,
    #[validate(max_length(50))]
    pub genre: Sometimes<Option<String>>,
    #[fill(skip)]
    #[validate(max_items(20), each(max_length(30)))]
    pub tags: Sometimes<Vec<String>>,
    #[validate(url, max_length(500))]
    pub youtube_url: Sometimes<Option<String>>,
    #[validate(url, max_length(500))]
    pub spotify_url: Sometimes<Option<String>>,
    pub is_active: Sometimes<bool>,
}

#[laravel::query]
pub struct Filters {
    #[validate(max_length(100))]
    search: Option<String>,
    key: Option<MusicalKey>,
    #[validate(max_length(50))]
    genre: Option<String>,
    #[validate(max_length(30))]
    tag: Option<String>,
    #[default = 20]
    #[validate(min_value(5), max_value(100))]
    per_page: u64,
}

pub async fn index(Query(filters): Query<Filters>) -> ApiResult {
    let songs = GlobalSong::query()
        .filter(GlobalSong::is_active.eq(true))
        .filter(filters.search.as_deref().map(GlobalSong::matches))
        .filter(filters.key.map(|key| GlobalSong::original_key.eq(key)))
        .filter(filters.genre.as_deref().map(|genre| GlobalSong::genre.eq(genre)))
        .filter(filters.tag.as_deref().map(|tag| db::col("tags").json_contains(tag)))
        .with_count(GlobalSong::sections)
        .order_by(GlobalSong::created_at.desc())
        .order_by(GlobalSong::id.desc())
        .paginate(filters.per_page)
        .await?;

    json_api::page(&GLOBAL_SONGS, songs)
}

pub async fn store(Authenticated(user): Authenticated<User>, Valid(input): Valid<NewSong>) -> ApiResult {
    let mut song = db::transaction(async |_| {
        let song = laravel::model::create!(GlobalSong {
            created_by: user.id,
            tags: DbJson(input.tags.clone()),
            ..&input
        })
        .await?;

        for section in &input.sections {
            create_section(&song, section).await?;
        }

        Ok(song)
    })
    .await?;

    song.load((ordered_sections(), GlobalSong::creator)).await?;

    Ok(json_api::resource(&GLOBAL_SONGS, song)?
        .created()
        .message("global_songs.added_success"))
}

pub async fn show(mut global_song: GlobalSong) -> ApiResult {
    laravel::abort_unless(global_song.is_active, 404)?;

    global_song.load((ordered_sections(), GlobalSong::creator)).await?;

    json_api::resource(&GLOBAL_SONGS, global_song)
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut global_song: GlobalSong,
    Valid(input): Valid<EditSong>,
) -> ApiResult {
    ensure_creator(&global_song, &user, "global_songs.only_creator_edit")?;

    let mut changes = global_song.update().fill(&input);

    if let Some(tags) = input.tags.present() {
        changes = changes.tags(DbJson(tags.clone()));
    }

    changes.await?;
    global_song.load(ordered_sections()).await?;

    Ok(json_api::resource(&GLOBAL_SONGS, global_song)?.message("global_songs.updated_success"))
}

/// Retires the song from the catalog; groups keep their copies...
pub async fn destroy(Authenticated(user): Authenticated<User>, mut global_song: GlobalSong) -> ApiResult {
    ensure_creator(&global_song, &user, "global_songs.only_creator_delete")?;

    update!(global_song { is_active: false }).await?;

    json_api::message("global_songs.deleted_success")
}

pub fn ensure_creator(song: &GlobalSong, user: &User, message: &str) -> laravel::Result<()> {
    if song.is_created_by(user) {
        Ok(())
    } else {
        Err(json_api::abort(403, message))
    }
}

fn ordered_sections() -> impl laravel::model::IntoEager<GlobalSong> {
    GlobalSong::sections.query(|sections| {
        sections
            .order_by(GlobalSongSection::order)
            .order_by(GlobalSongSection::id)
    })
}
