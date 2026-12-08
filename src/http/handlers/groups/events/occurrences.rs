//! A single date of a recurring event: materializing it into a real event, or editing it,
//! the rest of the series from it, or the whole series...

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

use super::recurring::parse_time;
use super::resource;
use crate::actions::recurrences::{self, Changes};
use crate::http::json::{self, ApiResponse};
use crate::lang;
use crate::models::{Event, EventAttendee, EventRecurrence, EventRole, Group, GroupPolicy, User};

#[derive(Deserialize)]
pub struct OccurrenceParams {
    date: Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    This,
    ThisAndFollowing,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OccurrenceStatus {
    Scheduled,
    Cancelled,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditOccurrence {
    pub scope: Scope,
    #[validate(max_length(150))]
    pub title: Option<String>,
    pub description: Option<String>,
    #[validate(max_length(200))]
    pub location: Option<String>,
    #[validate(hex_color)]
    pub color: Option<String>,
    #[validate(date_format("%H:%M"))]
    pub start_time: Option<String>,
    #[validate(date_format("%H:%M"))]
    pub end_time: Option<String>,
    pub status: Option<OccurrenceStatus>,
}

/// Materializes the occurrence so it can get roles, setlists, and attendance...
pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event_recurrence: EventRecurrence,
    Params(params): Params<OccurrenceParams>,
) -> laravel::Result<Response> {
    user.authorize(GroupPolicy::manage, &group).await?;
    ensure_occurrence(&group, &event_recurrence, params.date).await?;

    if let Some(existing) = recurrences::materialized(event_recurrence.id, params.date).await? {
        return Ok(json::saved("events.occurrence_already_materialized", resource(&existing)).into_response());
    }

    let mut event = recurrences::materialize(&event_recurrence, params.date).await?;
    event
        .load((
            Event::roles.with(EventRole::user),
            Event::attendees.with(EventAttendee::user),
        ))
        .await?;

    Ok(json::created("events.occurrence_ready", resource(&event)).into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    group: Group,
    event_recurrence: EventRecurrence,
    Params(params): Params<OccurrenceParams>,
    Valid(input): Valid<EditOccurrence>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;
    ensure_occurrence(&group, &event_recurrence, params.date).await?;

    let changes = Changes {
        title: input.title,
        description: input.description,
        location: input.location,
        color: input.color,
        start_time: input.start_time.as_deref().map(parse_time).transpose()?,
        end_time: input.end_time.as_deref().map(parse_time).transpose()?,
    };

    if let (Some(start), Some(end)) = (changes.start_time, changes.end_time)
        && end <= start
    {
        invalid!(end_time => lang::t("events.end_time_after"));
    }

    let event = match input.scope {
        Scope::This if input.status == Some(OccurrenceStatus::Cancelled) => {
            recurrences::cancel(&event_recurrence, params.date).await?;
            None
        }
        Scope::This => Some(recurrences::update_occurrence(&event_recurrence, params.date, changes).await?),
        Scope::ThisAndFollowing => Some(recurrences::split_from(&event_recurrence, params.date, changes).await?),
        Scope::All => Some(recurrences::update_series(&event_recurrence, changes).await?),
    };

    Ok(json::saved("events.occurrence_updated", event.as_ref().map(resource)))
}

/// The recurrence must belong to the group, and the date must be one of its occurrences...
async fn ensure_occurrence(group: &Group, recurrence: &EventRecurrence, date: Date) -> laravel::Result<()> {
    let template = Event::find_or_fail(recurrence.event_id).await?;

    laravel::abort_if(template.group_id != group.id, 404)?;

    let materialized = recurrences::materialized(recurrence.id, date).await?.is_some();

    if !materialized && !recurrences::occurs_on_date(recurrence, date) {
        return Err(json::abort(404, "events.occurrence_not_found"));
    }

    Ok(())
}
