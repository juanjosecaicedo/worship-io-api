use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;

use crate::http::json::{self, ApiResponse};
use crate::models::{
    Event, Group, GroupPolicy, MusicalKey, Setlist, SetlistSong, SetlistSongVocalist, User, UserSongKey, VocalRole,
};

#[laravel::input]
#[validate(authenticated)]
pub struct NewVocalist {
    #[validate(required)]
    pub user_id: i64,
    #[serde(default = "lead")]
    pub vocal_role: VocalRole,
    pub key_override: Option<MusicalKey>,
    #[validate(max_length(255))]
    pub notes: Option<String>,
}

#[laravel::input(fills = SetlistSongVocalist)]
#[validate(authenticated)]
pub struct EditVocalist {
    pub vocal_role: Sometimes<VocalRole>,
    pub key_override: Sometimes<Option<MusicalKey>>,
    #[validate(max_length(255))]
    pub notes: Sometimes<Option<String>>,
}

fn lead() -> VocalRole {
    VocalRole::Lead
}

/// Assigns a vocalist, defaulting their key to the one they prefer for this song...
pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    _setlist: Setlist,
    setlist_song: SetlistSong,
    Valid(input): Valid<NewVocalist>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    if !group.has_member(input.user_id).await? {
        return Err(json::abort(422, "setlists.user_not_group_member"));
    }

    let taken = SetlistSongVocalist::query()
        .filter(SetlistSongVocalist::setlist_song_id.eq(setlist_song.id))
        .filter(SetlistSongVocalist::user_id.eq(input.user_id) & SetlistSongVocalist::vocal_role.eq(input.vocal_role))
        .exists()
        .await?;

    if taken {
        return Err(json::abort(409, "setlists.vocalist_role_exists"));
    }

    let key_override = match input.key_override {
        Some(key) => Some(key),
        None => {
            UserSongKey::query()
                .filter(UserSongKey::user_id.eq(input.user_id))
                .filter(UserSongKey::group_song_id.eq(setlist_song.group_song_id))
                .value(UserSongKey::preferred_key)
                .await?
        }
    };

    let mut vocalist = create!(SetlistSongVocalist {
        setlist_song_id: setlist_song.id,
        user_id: input.user_id,
        vocal_role: input.vocal_role,
        key_override,
        notes: input.notes,
    })
    .await?;
    vocalist.load(SetlistSongVocalist::user).await?;

    Ok(json::created("setlists.vocalist_added_success", vocalist))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    _setlist: Setlist,
    _setlist_song: SetlistSong,
    mut setlist_song_vocalist: SetlistSongVocalist,
    Valid(input): Valid<EditVocalist>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(setlist_song_vocalist { ..input }).await?;
    setlist_song_vocalist.load(SetlistSongVocalist::user).await?;

    Ok(json::saved(
        "setlists.vocalist_assignment_updated",
        setlist_song_vocalist,
    ))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    _setlist: Setlist,
    _setlist_song: SetlistSong,
    setlist_song_vocalist: SetlistSongVocalist,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    setlist_song_vocalist.delete().await?;

    Ok(json::message("setlists.vocalist_removed_success"))
}
