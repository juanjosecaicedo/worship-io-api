pub mod forks;
pub mod keys;
pub mod notes;
pub mod sections;

use laravel::auth::Authenticated;
use laravel::db::{self, Json as DbJson};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::http::json::{self, ApiResponse};
use crate::models::{
    GlobalSongSection, Group, GroupPolicy, GroupSong, GroupSongSection, MusicalKey, SectionType, SongNote,
    TimeSignature, User, UserSongKey,
};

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
}

#[laravel::input(fills = GroupSong)]
#[validate(authenticated)]
pub struct NewGroupSong {
    #[validate(required, max_length(200))]
    pub title: String,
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
    #[fill(skip)]
    #[serde(default)]
    #[validate(max_items(20), each(max_length(30)))]
    pub tags: Vec<String>,
    #[validate(url, max_length(500))]
    pub youtube_url: Option<String>,
    #[serde(default)]
    pub is_public: bool,
    #[fill(skip)]
    #[serde(default)]
    #[validate(max_items(50))]
    pub sections: Vec<SectionInput>,
}

#[laravel::input(fills = GroupSong)]
#[validate(authenticated)]
pub struct EditGroupSong {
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
) -> laravel::Result<ApiResponse> {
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
        .map(|song| resource(&song));

    Ok(json::paginated(songs))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    Valid(input): Valid<NewGroupSong>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    let mut song = db::transaction(async |_| {
        let song = create!(GroupSong {
            group_id: group.id,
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

    song.load((ordered_sections(), GroupSong::creator)).await?;

    Ok(json::created("group_songs.created_success", resource(&song)))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    group: Group,
    mut group_song: GroupSong,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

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
            GroupSong::global_song,
            GroupSong::creator,
            GroupSong::user_song_keys.query(move |keys| keys.filter(UserSongKey::user_id.eq(user_id))),
        ))
        .await?;

    Ok(json::data(resource(&group_song)))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    mut group_song: GroupSong,
    Valid(input): Valid<EditGroupSong>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    let mut changes = group_song.update().fill(&input);

    if let Some(tags) = input.tags.present() {
        changes = changes.tags(DbJson(tags.clone()));
    }

    if let Some(order) = input.sections_order.present() {
        changes = changes.sections_order(order.clone().map(DbJson));
    }

    changes.await?;

    group_song.load(ordered_sections()).await?;

    Ok(json::saved("group_songs.updated_success", resource(&group_song)))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    group_song: GroupSong,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    group_song.delete().await?;

    Ok(json::message("group_songs.deleted_success"))
}

/// A group song with the fields the app derives from it...
pub fn resource(song: &GroupSong) -> Value {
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

fn ordered_sections() -> impl laravel::model::IntoEager<GroupSong> {
    GroupSong::sections.query(|sections| {
        sections
            .order_by(GroupSongSection::order)
            .order_by(GroupSongSection::id)
    })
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
