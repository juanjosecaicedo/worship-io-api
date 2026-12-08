//! Who sings each song of a setlist, in which role and key...

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;

use crate::http::json_api::{self, ApiResult, SETLIST_VOCALISTS};
use crate::models::{GroupPolicy, MusicalKey, SetlistSong, SetlistSongVocalist, User, UserSongKey, VocalRole};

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
    setlist_song: SetlistSong,
    Valid(input): Valid<NewVocalist>,
) -> ApiResult {
    let group = setlist_song.parent().await?.parent().await?.owner().await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    if !group.has_member(input.user_id).await? {
        return Err(json_api::abort(422, "setlists.user_not_group_member"));
    }

    let taken = SetlistSongVocalist::query()
        .filter(SetlistSongVocalist::setlist_song_id.eq(setlist_song.id))
        .filter(SetlistSongVocalist::user_id.eq(input.user_id) & SetlistSongVocalist::vocal_role.eq(input.vocal_role))
        .exists()
        .await?;

    if taken {
        return Err(json_api::abort(409, "setlists.vocalist_role_exists"));
    }

    let key_override = match input.key_override {
        Some(key) => Some(key),
        None => {
            UserSongKey::query()
                .filter(
                    UserSongKey::user_id.eq(input.user_id) & UserSongKey::group_song_id.eq(setlist_song.group_song_id),
                )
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

    Ok(json_api::resource(&SETLIST_VOCALISTS, vocalist)?
        .created()
        .message("setlists.vocalist_added_success"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut setlist_song_vocalist: SetlistSongVocalist,
    Valid(input): Valid<EditVocalist>,
) -> ApiResult {
    let group = setlist_song_vocalist
        .parent()
        .await?
        .parent()
        .await?
        .parent()
        .await?
        .owner()
        .await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(setlist_song_vocalist { ..input }).await?;
    setlist_song_vocalist.load(SetlistSongVocalist::user).await?;

    Ok(json_api::resource(&SETLIST_VOCALISTS, setlist_song_vocalist)?.message("setlists.vocalist_assignment_updated"))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    setlist_song_vocalist: SetlistSongVocalist,
) -> ApiResult {
    let group = setlist_song_vocalist
        .parent()
        .await?
        .parent()
        .await?
        .parent()
        .await?
        .owner()
        .await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    setlist_song_vocalist.delete().await?;

    json_api::message("setlists.vocalist_removed_success")
}
