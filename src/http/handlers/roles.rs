//! Who plays which part at an event: one band director, and any number of vocalists, musicians...

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::http::json_api::{self, ApiResult, EVENT_ROLES};
use crate::models::{Event, EventRole, EventRoleKind, GroupPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewRole {
    #[validate(required)]
    pub user_id: i64,
    pub role: EventRoleKind,
    #[validate(max_length(255))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditRole {
    #[validate(max_length(255))]
    pub notes: Option<String>,
}

pub async fn store(Authenticated(user): Authenticated<User>, event: Event, Valid(input): Valid<NewRole>) -> ApiResult {
    let group = event.owner().await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    if !group.has_member(input.user_id).await? {
        return Err(json_api::abort(422, "events.user_not_group_member"));
    }

    let is_director = input.role == EventRoleKind::BandDirector;

    let taken = EventRole::query()
        .filter(EventRole::event_id.eq(event.id))
        .filter(if is_director {
            EventRole::role.eq(EventRoleKind::BandDirector)
        } else {
            EventRole::role.eq(input.role) & EventRole::user_id.eq(input.user_id)
        })
        .exists()
        .await?;

    if taken {
        let message = if is_director {
            "events.band_director_exists"
        } else {
            "events.role_exists"
        };
        return Err(json_api::abort(409, message));
    }

    let mut role = create!(EventRole {
        event_id: event.id,
        user_id: input.user_id,
        role: input.role,
        notes: input.notes
    })
    .await?;
    role.load(EventRole::user).await?;

    Ok(json_api::resource(&EVENT_ROLES, role)?
        .created()
        .message("events.role_assigned"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut event_role: EventRole,
    Valid(input): Valid<EditRole>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &event_role.parent().await?.owner().await?)
        .await?;

    update!(event_role { notes: input.notes }).await?;
    event_role.load(EventRole::user).await?;

    Ok(json_api::resource(&EVENT_ROLES, event_role)?.message("events.role_updated"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, event_role: EventRole) -> ApiResult {
    user.authorize(GroupPolicy::manage, &event_role.parent().await?.owner().await?)
        .await?;

    event_role.delete().await?;

    json_api::message("events.role_removed")
}
