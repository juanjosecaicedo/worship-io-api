//! The signed-in member's own answer to an event: coming or not...

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::http::json_api::{self, ApiResult, EVENT_ATTENDEES};
use crate::models::{AttendanceStatus, Event, EventAttendee, GroupPolicy, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Confirmed,
    Declined,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Answer {
    pub status: Reply,
    #[validate(max_length(255))]
    pub notes: Option<String>,
}

pub async fn show(Authenticated(user): Authenticated<User>, event: Event) -> ApiResult {
    user.authorize(GroupPolicy::view, &event.owner().await?).await?;

    json_api::resource(&EVENT_ATTENDEES, mine(&user, &event).await?)
}

pub async fn update(Authenticated(user): Authenticated<User>, event: Event, Valid(input): Valid<Answer>) -> ApiResult {
    user.authorize(GroupPolicy::view, &event.owner().await?).await?;

    let mut attendee = mine(&user, &event).await?;

    let status = match input.status {
        Reply::Confirmed => AttendanceStatus::Confirmed,
        Reply::Declined => AttendanceStatus::Declined,
    };

    update!(attendee {
        status,
        notes: input.notes,
        responded_at: laravel::now()
    })
    .await?;

    Ok(json_api::resource(&EVENT_ATTENDEES, attendee)?.message("events.attendance_responded"))
}

async fn mine(user: &User, event: &Event) -> laravel::Result<EventAttendee> {
    EventAttendee::query()
        .filter(EventAttendee::event_id.eq(event.id) & EventAttendee::user_id.eq(user.id))
        .first_or_fail()
        .await
}
