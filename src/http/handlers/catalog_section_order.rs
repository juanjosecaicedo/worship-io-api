//! The order of a catalog song's sections...

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;

use super::catalog_songs::ensure_creator;
use super::song_section_order::Order;
use crate::http::json_api::{self, ApiResult, GLOBAL_SONG_SECTIONS};
use crate::models::{GlobalSong, GlobalSongSection, User};

pub async fn update(
    Authenticated(user): Authenticated<User>,
    global_song: GlobalSong,
    Valid(input): Valid<Order>,
) -> ApiResult {
    ensure_creator(&global_song, &user, "global_songs.only_creator_reorder_sections")?;

    for item in &input.order {
        update!(GlobalSongSection::query()
            .filter(GlobalSongSection::id.eq(item.id) & GlobalSongSection::global_song_id.eq(global_song.id))
        {
            order: item.position,
        })
        .await?;
    }

    let sections = GlobalSongSection::query()
        .filter(GlobalSongSection::global_song_id.eq(global_song.id))
        .order_by(GlobalSongSection::order)
        .order_by(GlobalSongSection::id)
        .get()
        .await?;

    Ok(json_api::collection(&GLOBAL_SONG_SECTIONS, sections)?.message("global_songs.section_reordered_success"))
}
