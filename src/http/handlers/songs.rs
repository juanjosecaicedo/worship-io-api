//! A group's repertoire. A song is written from scratch, or copied from the catalog by sending `global_song_id`...

use laravel::auth::Authenticated;
use laravel::db::{self, Json as DbJson};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde_json::{Value, json};

use super::song_sections::{SectionInput, create_section};
use crate::events::SongChanged;
use crate::http::json_api::{self, ApiResult, GROUP_SONGS};
use crate::lang;
use crate::models::{
    GlobalSong, GlobalSongSection, Group, GroupPolicy, GroupSong, GroupSongSection, MusicalKey, SongArrangementItem,
    SongNote, TimeSignature, User, UserSongKey,
};

#[laravel::input]
#[validate(authenticated)]
pub struct NewSong {
    #[validate(exists(GlobalSong::id, filter = GlobalSong::is_active.eq(true)))]
    pub global_song_id: Option<i64>,
    #[validate(required_without(global_song_id), max_length(200))]
    pub title: Option<String>,
    #[validate(max_length(150))]
    pub author: Option<String>,
    pub custom_key: Option<MusicalKey>,
    #[validate(min_value(20), max_value(300))]
    pub custom_tempo: Option<i32>,
    pub custom_time_signature: Option<TimeSignature>,
    #[validate(min_value(1))]
    pub duration_seconds: Option<i32>,
    #[validate(max_length(50))]
    pub genre: Option<String>,
    #[serde(default)]
    #[validate(max_items(20), each(max_length(30)))]
    pub tags: Vec<String>,
    #[validate(url, max_length(500))]
    pub youtube_url: Option<String>,
    #[serde(default)]
    pub is_public: bool,
    #[serde(default)]
    #[validate(max_items(50))]
    pub sections: Vec<SectionInput>,
}

#[laravel::input(fills = GroupSong)]
#[validate(authenticated)]
pub struct EditSong {
    #[validate(required, max_length(200))]
    pub title: Sometimes<String>,
    #[validate(max_length(150))]
    pub author: Sometimes<Option<String>>,
    pub custom_key: Sometimes<Option<MusicalKey>>,
    #[validate(min_value(20), max_value(300))]
    pub custom_tempo: Sometimes<Option<i32>>,
    pub custom_time_signature: Sometimes<Option<TimeSignature>>,
    #[validate(min_value(1))]
    pub duration_seconds: Sometimes<Option<i32>>,
    #[validate(max_length(50))]
    pub genre: Sometimes<Option<String>>,
    #[fill(skip)]
    #[validate(max_items(20), each(max_length(30)))]
    pub tags: Sometimes<Vec<String>>,
    #[validate(url, max_length(500))]
    pub youtube_url: Sometimes<Option<String>>,
    pub is_public: Sometimes<bool>,
    #[fill(skip)]
    #[validate(max_items(200))]
    pub sections_order: Sometimes<Option<Vec<i64>>>,
}

#[laravel::query]
pub struct Filters {
    #[validate(max_length(100))]
    search: Option<String>,
    key: Option<MusicalKey>,
    #[default = 20]
    #[validate(min_value(5), max_value(100))]
    per_page: u64,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    group: Group,
    Query(filters): Query<Filters>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &group).await?;

    let songs = GroupSong::query()
        .filter(GroupSong::group_id.eq(group.id))
        .filter(filters.search.as_deref().map(GroupSong::matches))
        .filter(filters.key.map(|key| GroupSong::custom_key.eq(key)))
        .with(GroupSong::creator)
        .with_count(GroupSong::sections)
        .order_by(GroupSong::created_at.desc())
        .order_by(GroupSong::id.desc())
        .paginate(filters.per_page)
        .await?
        .map(|song| attributes(&song));

    json_api::page(&GROUP_SONGS, songs)
}

pub async fn store(Authenticated(user): Authenticated<User>, group: Group, Valid(input): Valid<NewSong>) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group).await?;

    let mut song = match input.global_song_id {
        Some(global_song_id) => fork(&group, &user, global_song_id, &input).await?,
        None => write(&group, &user, &input).await?,
    };

    song.load((ordered_sections(), GroupSong::creator, GroupSong::global_song))
        .await?;

    Ok(json_api::resource(&GROUP_SONGS, attributes(&song))?
        .created()
        .message("group_songs.created_success"))
}

pub async fn show(Authenticated(user): Authenticated<User>, mut group_song: GroupSong) -> ApiResult {
    user.authorize(GroupPolicy::view, &group_song.owner().await?).await?;

    let user_id = user.id;

    group_song
        .load((
            GroupSong::sections
                .query(|sections| {
                    sections
                        .order_by(GroupSongSection::order)
                        .order_by(GroupSongSection::id)
                })
                .with(GroupSongSection::notes.query(move |notes| notes.filter(SongNote::user_id.eq(user_id)))),
            GroupSong::arrangement.query(|items| items.order_by(SongArrangementItem::position)),
            GroupSong::global_song,
            GroupSong::creator,
            GroupSong::user_song_keys.query(move |keys| keys.filter(UserSongKey::user_id.eq(user_id))),
        ))
        .await?;

    json_api::resource(&GROUP_SONGS, attributes(&group_song))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut group_song: GroupSong,
    Valid(input): Valid<EditSong>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group_song.owner().await?).await?;

    let mut changes = group_song.update().fill(&input);

    if let Some(tags) = input.tags.present() {
        changes = changes.tags(DbJson(tags.clone()));
    }

    if let Some(order) = input.sections_order.present() {
        changes = changes.sections_order(order.clone().map(DbJson));
    }

    changes.await?;
    group_song.load(ordered_sections()).await?;

    SongChanged::new(group_song.id, "song", &user)
        .data(json_api::resource(&GROUP_SONGS, attributes(&group_song))?.into_value())
        .publish()
        .await?;

    Ok(json_api::resource(&GROUP_SONGS, attributes(&group_song))?.message("group_songs.updated_success"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, group_song: GroupSong) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group_song.owner().await?).await?;

    group_song.delete().await?;

    json_api::message("group_songs.deleted_success")
}

/// A group song as the app reads it: whether it came from the catalog, and the user's own key...
pub fn attributes(song: &GroupSong) -> Value {
    let mut data = serde_json::to_value(song).unwrap_or_default();

    data["is_forked"] = json!(song.is_forked());

    if let Some(keys) = song.user_song_keys.try_loaded() {
        data["my_key"] = json!(keys.first());

        if let Some(object) = data.as_object_mut() {
            object.remove("user_song_keys");
        }
    }

    data
}

async fn write(group: &Group, user: &User, input: &NewSong) -> laravel::Result<GroupSong> {
    let Some(title) = &input.title else {
        invalid!(title => lang::t("group_songs.title_required"));
    };

    db::transaction(async |_| {
        let song = create!(GroupSong {
            group_id: group.id,
            created_by: user.id,
            title,
            author: input.author.clone(),
            custom_key: input.custom_key,
            custom_tempo: input.custom_tempo,
            custom_time_signature: input.custom_time_signature,
            duration_seconds: input.duration_seconds,
            genre: input.genre.clone(),
            tags: DbJson(input.tags.clone()),
            youtube_url: input.youtube_url.clone(),
            is_public: input.is_public,
        })
        .await?;

        for section in &input.sections {
            create_section(&song, section).await?;
        }

        Ok(song)
    })
    .await
}

/// Copies a catalog song with its sections. Each group copies a song once...
async fn fork(group: &Group, user: &User, global_song_id: i64, input: &NewSong) -> laravel::Result<GroupSong> {
    let already_forked = GroupSong::query()
        .filter(GroupSong::group_id.eq(group.id) & GroupSong::global_song_id.eq(global_song_id))
        .exists()
        .await?;

    if already_forked {
        return Err(json_api::abort(409, "group_songs.already_forked"));
    }

    let original = GlobalSong::find_or_fail(global_song_id).await?;

    let sections = GlobalSongSection::query()
        .filter(GlobalSongSection::global_song_id.eq(original.id))
        .order_by(GlobalSongSection::order)
        .get()
        .await?;

    db::transaction(async |_| {
        let song = create!(GroupSong {
            group_id: group.id,
            global_song_id: original.id,
            created_by: user.id,
            title: input.title.clone().unwrap_or(original.title.clone()),
            author: original.author.clone(),
            custom_key: input.custom_key.or(original.original_key),
            custom_tempo: input.custom_tempo.or(original.tempo),
            custom_time_signature: input.custom_time_signature.or(original.time_signature),
            duration_seconds: original.duration_seconds,
            genre: original.genre.clone(),
            tags: original.tags.clone(),
            youtube_url: original.youtube_url.clone(),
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
    .await
}

fn ordered_sections() -> impl laravel::model::IntoEager<GroupSong> {
    GroupSong::sections.query(|sections| {
        sections
            .order_by(GroupSongSection::order)
            .order_by(GroupSongSection::id)
    })
}
