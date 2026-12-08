use laravel::auth::Authenticated;
use laravel::db;
use laravel::model::{create, update};
use laravel::pagination::{self, Paginator};
use laravel::prelude::*;
use laravel::time::civil::{Date, DateTime};
use laravel::time::{ToSpan, ZonedDateTime};
use laravel::validation::{Sometimes, invalid};
use serde_json::{Value, json};

use crate::actions::{events, recurrences};
use crate::http::json_api::{self, ApiResult, EVENTS};
use crate::lang;
use crate::models::{
    Event, EventAttendee, EventRecurrence, EventRole, EventStatus, EventType, Group, GroupPolicy, User,
};

#[laravel::input(fills = Event)]
#[validate(authenticated)]
pub struct NewEvent {
    #[validate(required, max_length(150))]
    pub title: String,
    #[serde(rename = "type")]
    pub kind: EventType,
    pub description: Option<String>,
    #[validate(max_length(200))]
    pub location: Option<String>,
    pub start_datetime: DateTime,
    pub end_datetime: DateTime,
    #[validate(hex_color)]
    pub color: Sometimes<String>,
}

#[laravel::input(fills = Event)]
#[validate(authenticated)]
pub struct EditEvent {
    #[validate(required, max_length(150))]
    pub title: Sometimes<String>,
    #[serde(rename = "type")]
    pub kind: Sometimes<EventType>,
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(200))]
    pub location: Sometimes<Option<String>>,
    pub start_datetime: Sometimes<DateTime>,
    pub end_datetime: Sometimes<DateTime>,
    pub status: Sometimes<EventStatus>,
    #[validate(required, hex_color)]
    pub color: Sometimes<String>,
}

#[laravel::query]
pub struct Filters {
    from: Option<Date>,
    to: Option<Date>,
    #[serde(rename = "type")]
    kind: Option<EventType>,
    status: Option<EventStatus>,
    #[validate(min_value(1), max_value(12))]
    month: Option<i8>,
    #[validate(min_value(2000), max_value(2100))]
    year: Option<i16>,
    #[default]
    upcoming: bool,
    #[default]
    past: bool,
    #[default = 20]
    #[validate(min_value(1), max_value(100))]
    per_page: u64,
}

/// A group's events in a date range, with recurring events expanded into their occurrences.
/// Occurrences not yet materialized have an ID like `recurring_{recurrence}_{date}` and `is_virtual: true`...
pub async fn index(
    Authenticated(user): Authenticated<User>,
    group: Group,
    Query(filters): Query<Filters>,
) -> ApiResult {
    user.authorize(GroupPolicy::view, &group).await?;

    let now = laravel::now().in_tz(&group.timezone)?;
    let (from, to) = range(&filters, &now)?;

    let regular = Event::query()
        .filter(Event::group_id.eq(group.id) & Event::is_template.eq(false))
        .filter(Event::start_datetime.between(from.to_datetime(DateTime::MIN.time()), end_of(to)))
        .filter(filters.kind.map(|kind| Event::kind.eq(kind)))
        .filter(filters.status.map(|status| Event::status.eq(status)))
        .with((Event::roles.with(EventRole::user), Event::creator))
        .with_count(Event::attendees)
        .get()
        .await?;

    let mut items: Vec<(DateTime, Value)> = regular
        .iter()
        .map(|event| (event.start_datetime, attributes(event)))
        .collect();

    if filters.status.is_none_or(|status| status == EventStatus::Scheduled) {
        let templates = Event::query()
            .filter(Event::group_id.eq(group.id) & Event::is_template.eq(true))
            .filter(filters.kind.map(|kind| Event::kind.eq(kind)))
            .with(Event::recurrence.with(EventRecurrence::exceptions))
            .get()
            .await?;

        for template in &templates {
            let Some(recurrence) = template.recurrence.as_ref() else {
                continue;
            };

            for date in recurrences::dates(recurrence, &recurrence.exceptions, from, to) {
                let occurrence = recurrences::virtual_occurrence(template, recurrence, date);
                items.push((occurrence.start_datetime, serde_json::to_value(occurrence)?));
            }
        }
    }

    items.sort_by_key(|(start, _)| *start);

    let page = pagination::current_page();
    let total = items.len() as u64;
    let offset = usize::try_from(page.saturating_sub(1) * filters.per_page).unwrap_or(usize::MAX);

    let rows: Vec<Value> = items
        .into_iter()
        .skip(offset)
        .take(filters.per_page as usize)
        .map(|(_, item)| item)
        .collect();

    Ok(
        json_api::page(&EVENTS, Paginator::new(rows, total, filters.per_page, page))?
            .meta("range", json!({ "from": from, "to": to })),
    )
}

/// Schedules an event and convenes every active member...
pub async fn store(Authenticated(user): Authenticated<User>, group: Group, Valid(input): Valid<NewEvent>) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group).await?;

    let now = laravel::now().in_tz(&group.timezone)?.datetime();

    if input.start_datetime <= now {
        invalid!(start_datetime => lang::t("events.start_datetime_after"));
    }

    if input.end_datetime <= input.start_datetime {
        invalid!(end_datetime => lang::t("events.end_datetime_after"));
    }

    let mut event = db::transaction(async |_| {
        let event = create!(Event {
            group_id: group.id,
            created_by: user.id,
            status: EventStatus::Scheduled,
            ..&input
        })
        .await?;

        events::convene(&event).await?;

        Ok(event)
    })
    .await?;

    event
        .load((Event::creator, Event::attendees.with(EventAttendee::user)))
        .await?;

    Ok(json_api::resource(&EVENTS, attributes(&event))?
        .created()
        .message("events.created_success"))
}

pub async fn show(Authenticated(user): Authenticated<User>, mut event: Event) -> ApiResult {
    user.authorize(GroupPolicy::view, &event.owner().await?).await?;

    event
        .load((
            Event::creator,
            Event::roles.with(EventRole::user),
            Event::attendees.with(EventAttendee::user),
            Event::setlists,
            Event::recurrence,
        ))
        .await?;

    json_api::resource(&EVENTS, attributes(&event))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut event: Event,
    Valid(input): Valid<EditEvent>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &event.owner().await?).await?;

    let starts = input.start_datetime.present().copied().unwrap_or(event.start_datetime);
    let ends = input.end_datetime.present().copied().unwrap_or(event.end_datetime);

    if ends <= starts {
        invalid!(end_datetime => lang::t("events.end_datetime_after"));
    }

    update!(event { ..input }).await?;
    event.load((Event::creator, Event::roles.with(EventRole::user))).await?;

    Ok(json_api::resource(&EVENTS, attributes(&event))?.message("events.updated_success"))
}

/// Cancels the event; its attendance and setlists stay...
pub async fn destroy(Authenticated(user): Authenticated<User>, mut event: Event) -> ApiResult {
    user.authorize(GroupPolicy::manage, &event.owner().await?).await?;

    update!(event {
        status: EventStatus::Cancelled
    })
    .await?;

    json_api::message("events.cancelled_success")
}

/// An event with the flags the app uses to tell real events from recurring ones...
pub fn attributes(event: &Event) -> Value {
    let mut data = serde_json::to_value(event).unwrap_or_default();

    data["is_recurring"] = json!(event.recurrence_id.is_some() || event.is_template);
    data["is_virtual"] = json!(false);

    data
}

fn range(filters: &Filters, now: &ZonedDateTime) -> laravel::Result<(Date, Date)> {
    let today = now.date();

    if filters.upcoming {
        return Ok((today, today.checked_add(6.months())?));
    }

    if filters.past {
        return Ok((today.checked_sub(6.months())?, today));
    }

    if filters.month.is_some() || filters.year.is_some() {
        let first = Date::new(
            filters.year.unwrap_or(today.year()),
            filters.month.unwrap_or(today.month()),
            1,
        )?;

        return Ok((first, first.last_of_month()));
    }

    let from = filters.from.unwrap_or(today.first_of_month());
    let to = filters.to.unwrap_or(from.last_of_month());

    if to < from || to > from.checked_add(1.year())? {
        laravel::abort!(422, "{}", lang::t("events.invalid_range"));
    }

    Ok((from, to))
}

fn end_of(date: Date) -> DateTime {
    date.to_datetime(DateTime::MAX.time())
}
