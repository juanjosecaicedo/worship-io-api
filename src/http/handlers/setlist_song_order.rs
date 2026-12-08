//! The order of a setlist's songs, set all at once: `{ "order": [{ "id": 3, "position": 0 }, ...] }`...

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;

use super::setlists::song_attributes;
use super::song_section_order::Order;
use crate::http::json_api::{self, ApiResult, SETLIST_SONGS};
use crate::models::{GroupPolicy, Setlist, SetlistSong, User};

pub async fn update(
    Authenticated(user): Authenticated<User>,
    setlist: Setlist,
    Valid(input): Valid<Order>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &setlist.parent().await?.owner().await?)
        .await?;

    for item in &input.order {
        update!(SetlistSong::query()
            .filter(SetlistSong::id.eq(item.id) & SetlistSong::setlist_id.eq(setlist.id))
        {
            order: item.position,
        })
        .await?;
    }

    let songs = SetlistSong::query()
        .filter(SetlistSong::setlist_id.eq(setlist.id))
        .with(SetlistSong::group_song)
        .order_by(SetlistSong::order)
        .order_by(SetlistSong::id)
        .get()
        .await?;

    let data: Vec<_> = songs.iter().map(song_attributes).collect();

    Ok(json_api::collection(&SETLIST_SONGS, data)?.message("setlists.reordered_success"))
}
