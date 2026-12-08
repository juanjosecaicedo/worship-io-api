use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::http::json::{self, ApiResponse};
use crate::models::{Event, EventRole, EventRoleKind, Group, GroupPolicy, User};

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

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event: Event,
    Valid(input): Valid<NewRole>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    if !group.has_member(input.user_id).await? {
        return Err(json::abort(422, "events.user_not_group_member"));
    }

    let taken = EventRole::query()
        .filter(EventRole::event_id.eq(event.id))
        .filter(if input.role == EventRoleKind::BandDirector {
            EventRole::role.eq(EventRoleKind::BandDirector)
        } else {
            EventRole::role.eq(input.role) & EventRole::user_id.eq(input.user_id)
        })
        .exists()
        .await?;

    if taken {
        let message = if input.role == EventRoleKind::BandDirector {
            "events.band_director_exists"
        } else {
            "events.role_exists"
        };

        return Err(json::abort(409, message));
    }

    let mut role = create!(EventRole {
        event_id: event.id,
        user_id: input.user_id,
        role: input.role,
        notes: input.notes,
    })
    .await?;
    role.load(EventRole::user).await?;

    Ok(json::created("events.role_assigned", role))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    mut event_role: EventRole,
    Valid(input): Valid<EditRole>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(event_role { notes: input.notes }).await?;
    event_role.load(EventRole::user).await?;

    Ok(json::saved("events.role_updated", event_role))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    group: Group,
    _event: Event,
    event_role: EventRole,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    event_role.delete().await?;

    Ok(json::message("events.role_removed"))
}
