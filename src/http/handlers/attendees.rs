//! An event's attendance list, which leaders fill in after the event...

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use crate::http::json_api::{self, ApiResult, EVENT_ATTENDEES};
use crate::models::{AttendanceStatus, Event, EventAttendee, GroupPolicy, User};

#[laravel::input]
pub struct Attendance {
    #[validate(required)]
    pub user_id: i64,
    pub attended: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Attendances {
    #[validate(required, max_items(500))]
    pub attendances: Vec<Attendance>,
}

/// Everyone convened, with how many are in each status in `meta.counts`...
pub async fn index(Authenticated(user): Authenticated<User>, event: Event) -> ApiResult {
    user.authorize(GroupPolicy::view, &event.owner().await?).await?;

    let attendees = EventAttendee::query()
        .filter(EventAttendee::event_id.eq(event.id))
        .with(EventAttendee::user)
        .order_by(EventAttendee::id)
        .get()
        .await?;

    let count = |status: AttendanceStatus| attendees.iter().filter(|attendee| attendee.status == status).count();

    let counts = json!({
        "pending": count(AttendanceStatus::Pending),
        "confirmed": count(AttendanceStatus::Confirmed),
        "declined": count(AttendanceStatus::Declined),
        "attended": count(AttendanceStatus::Attended),
        "absent": count(AttendanceStatus::Absent),
    });

    Ok(json_api::collection(&EVENT_ATTENDEES, attendees)?.meta("counts", counts))
}

/// Records who actually came...
pub async fn update(
    Authenticated(user): Authenticated<User>,
    event: Event,
    Valid(input): Valid<Attendances>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &event.owner().await?).await?;

    for attendance in &input.attendances {
        let status = if attendance.attended {
            AttendanceStatus::Attended
        } else {
            AttendanceStatus::Absent
        };

        update!(EventAttendee::query()
            .filter(EventAttendee::event_id.eq(event.id) & EventAttendee::user_id.eq(attendance.user_id))
        {
            status,
        })
        .await?;
    }

    json_api::message("events.attendance_marked")
}
