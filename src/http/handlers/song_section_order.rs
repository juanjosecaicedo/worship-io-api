//! The order of a song's sections, set all at once: `{ "order": [{ "id": 3, "position": 0 }, ...] }`...

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;

use crate::events::SongChanged;
use crate::http::json_api::{self, ApiResult, GROUP_SONG_SECTIONS};
use crate::models::{GroupPolicy, GroupSong, GroupSongSection, User};

#[laravel::input]
pub struct Position {
    #[validate(required)]
    pub id: i64,
    #[validate(min_value(0), max_value(500))]
    pub position: i16,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Order {
    #[validate(required, max_items(200))]
    pub order: Vec<Position>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group_song: GroupSong,
    Valid(input): Valid<Order>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group_song.owner().await?).await?;

    for item in &input.order {
        update!(GroupSongSection::query()
            .filter(GroupSongSection::id.eq(item.id) & GroupSongSection::group_song_id.eq(group_song.id))
        {
            order: item.position,
        })
        .await?;
    }

    let sections = GroupSongSection::query()
        .filter(GroupSongSection::group_song_id.eq(group_song.id))
        .order_by(GroupSongSection::order)
        .order_by(GroupSongSection::id)
        .get()
        .await?;

    SongChanged::new(group_song.id, "sections_order", &user)
        .data(json_api::collection(&GROUP_SONG_SECTIONS, &sections)?.into_value())
        .publish()
        .await?;

    Ok(json_api::collection(&GROUP_SONG_SECTIONS, sections)?.message("group_songs.section_reordered_success"))
}
