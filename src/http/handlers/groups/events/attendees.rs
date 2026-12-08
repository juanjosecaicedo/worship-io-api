use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::http::json::{self, ApiResponse};
use crate::models::{AttendanceStatus, Event, EventAttendee, Group, GroupPolicy, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Confirmed,
    Declined,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Respond {
    pub status: Reply,
    #[validate(max_length(255))]
    pub notes: Option<String>,
}

#[laravel::input]
pub struct Attendance {
    #[validate(required)]
    pub user_id: i64,
    pub attended: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct MarkAttendance {
    #[validate(required, max_items(500))]
    pub attendances: Vec<Attendance>,
}

/// The attendance list grouped by status...
pub async fn index(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event: Event,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    let attendees = EventAttendee::query()
        .filter(EventAttendee::event_id.eq(event.id))
        .with(EventAttendee::user)
        .order_by(EventAttendee::id)
        .get()
        .await?;

    let of = |status: AttendanceStatus| -> Vec<&EventAttendee> {
        attendees.iter().filter(|attendee| attendee.status == status).collect()
    };

    Ok(json::data(json!({
        "confirmed": of(AttendanceStatus::Confirmed),
        "pending": of(AttendanceStatus::Pending),
        "declined": of(AttendanceStatus::Declined),
        "attended": of(AttendanceStatus::Attended),
        "absent": of(AttendanceStatus::Absent),
    })))
}

/// A member confirms or declines their own attendance...
pub async fn respond(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event: Event,
    Valid(input): Valid<Respond>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    let mut attendee = EventAttendee::query()
        .filter(EventAttendee::event_id.eq(event.id) & EventAttendee::user_id.eq(user.id))
        .first_or_fail()
        .await?;

    let status = match input.status {
        Reply::Confirmed => AttendanceStatus::Confirmed,
        Reply::Declined => AttendanceStatus::Declined,
    };

    update!(attendee {
        status,
        notes: input.notes,
        responded_at: laravel::now(),
    })
    .await?;

    Ok(json::saved("events.attendance_responded", attendee))
}

/// A leader records who actually came...
pub async fn mark(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event: Event,
    Valid(input): Valid<MarkAttendance>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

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

    Ok(json::message("events.attendance_marked"))
}
