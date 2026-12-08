//! A song's arrangement, read and replaced as a whole:
//! `{ "items": [{ "section_id": 3, "repeat": 1 }, { "section_id": 5, "repeat": 2 }, ...] }`.

use laravel::auth::Authenticated;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;

use crate::events::SongChanged;
use crate::http::json_api::{self, ARRANGEMENT_ITEMS, ApiResult};
use crate::models::{GroupPolicy, GroupSong, GroupSongSection, SongArrangementItem, User};

#[laravel::input]
pub struct Step {
    #[validate(required)]
    pub section_id: i64,
    #[validate(min_value(1), max_value(16))]
    pub repeat: Option<i16>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Arrangement {
    #[validate(present, max_items(100))]
    pub items: Vec<Step>,
}

pub async fn show(Authenticated(user): Authenticated<User>, group_song: GroupSong) -> ApiResult {
    user.authorize(GroupPolicy::view, &group_song.owner().await?).await?;

    json_api::collection(&ARRANGEMENT_ITEMS, items_of(&group_song).await?)
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group_song: GroupSong,
    Valid(input): Valid<Arrangement>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group_song.owner().await?).await?;

    let section_ids: Vec<i64> = GroupSongSection::query()
        .filter(GroupSongSection::group_song_id.eq(group_song.id))
        .get()
        .await?
        .into_iter()
        .map(|section| section.id)
        .collect();

    if input.items.iter().any(|step| !section_ids.contains(&step.section_id)) {
        laravel::validation::invalid!(items => crate::lang::t("group_songs.arrangement_section_invalid"));
    }

    let song_id = group_song.id;

    db::transaction(async |_| {
        SongArrangementItem::query()
            .filter(SongArrangementItem::group_song_id.eq(song_id))
            .delete()
            .await?;

        for (position, step) in input.items.iter().enumerate() {
            create!(SongArrangementItem {
                group_song_id: song_id,
                section_id: step.section_id,
                position: position as i16,
                repeat: step.repeat.unwrap_or(1),
            })
            .await?;
        }

        Ok(())
    })
    .await?;

    let items = items_of(&group_song).await?;
    SongChanged::new(group_song.id, "arrangement", &user)
        .data(json_api::collection(&ARRANGEMENT_ITEMS, &items)?.into_value())
        .publish()
        .await?;

    Ok(json_api::collection(&ARRANGEMENT_ITEMS, items)?.message("group_songs.arrangement_saved"))
}

async fn items_of(song: &GroupSong) -> laravel::Result<Vec<SongArrangementItem>> {
    SongArrangementItem::query()
        .filter(SongArrangementItem::group_song_id.eq(song.id))
        .order_by(SongArrangementItem::position)
        .with(SongArrangementItem::section)
        .get()
        .await
}
