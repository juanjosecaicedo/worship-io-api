//! Recurring events follow Google Calendar's model: a template event holds the rule, occurrences stay
//! virtual until someone edits one, and an exception records each date that was cancelled or replaced...

use laravel::db;
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{ToSpan, Unit};
use serde::Serialize;

use crate::actions::events;
use crate::models::{
    Event, EventRecurrence, EventRecurrenceException, EventStatus, EventType, ExceptionType, Frequency,
};

/// The rule a recurring event follows...
pub struct Rule {
    pub frequency: Frequency,
    pub interval: i16,
    pub days_of_week: Vec<i16>,
    pub day_of_month: Option<i16>,
    pub starts_at: Date,
    pub ends_at: Option<Date>,
    pub occurrences_limit: Option<i16>,
}

/// What a recurring event's template holds...
pub struct Template {
    pub group_id: i64,
    pub created_by: Option<i64>,
    pub title: String,
    pub kind: EventType,
    pub description: Option<String>,
    pub location: Option<String>,
    pub color: Option<String>,
    pub start_time: Time,
    pub end_time: Time,
}

/// How many upcoming occurrences get real events (and attendee lists) right away...
const CONVENE_AHEAD: usize = 4;

/// An occurrence that hasn't been materialized into a real event yet...
#[derive(Serialize)]
pub struct VirtualOccurrence {
    pub id: String,
    pub group_id: i64,
    pub title: String,
    #[serde(rename = "type")]
    pub kind: EventType,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start_datetime: DateTime,
    pub end_datetime: DateTime,
    pub status: EventStatus,
    pub color: String,
    pub is_recurring: bool,
    pub is_virtual: bool,
    pub recurrence_id: i64,
    pub original_date: Date,
}

pub async fn create(template: Template, rule: Rule) -> laravel::Result<Event> {
    let mut event = db::transaction(async |_| {
        let event = Event::create()
            .group_id(template.group_id)
            .created_by(template.created_by)
            .title(&template.title)
            .kind(template.kind)
            .description(template.description.clone())
            .location(template.location.clone())
            .start_datetime(rule.starts_at.to_datetime(template.start_time))
            .end_datetime(rule.starts_at.to_datetime(template.end_time))
            .status(EventStatus::Scheduled)
            .is_template(true);

        let event = match &template.color {
            Some(color) => event.color(color).await?,
            None => event.await?,
        };

        store_rule(event.id, &rule).await?;

        Ok(event)
    })
    .await?;

    event.load(Event::recurrence).await?;

    let recurrence = (*event.recurrence).clone().or_abort(500)?;
    let today = laravel::time::today();

    for date in dates(&recurrence, &[], today, today.saturating_add(3.months()))
        .into_iter()
        .take(CONVENE_AHEAD)
    {
        materialize(&recurrence, date).await?;
    }

    Ok(event)
}

/// Every date of the recurrence between `from` and `to`, leaving out dates that have an exception...
pub fn dates(recurrence: &EventRecurrence, exceptions: &[EventRecurrenceException], from: Date, to: Date) -> Vec<Date> {
    let last = match recurrence.ends_at {
        Some(ends_at) if ends_at < to => ends_at,
        _ => to,
    };

    let limit = recurrence.occurrences_limit.map(|limit| limit.max(0) as usize);
    let interval = i64::from(recurrence.interval.max(1));

    let mut dates = Vec::new();
    let mut count = 0;
    let mut current = recurrence.starts_at;

    while current <= last {
        if limit.is_some_and(|limit| count >= limit) {
            break;
        }

        if occurs_on(recurrence, interval, current) {
            count += 1;

            let has_exception = exceptions.iter().any(|exception| exception.original_date == current);

            if current >= from && !has_exception {
                dates.push(current);
            }
        }

        current = current.tomorrow().unwrap_or(Date::MAX);
    }

    dates
}

pub fn occurs_on_date(recurrence: &EventRecurrence, date: Date) -> bool {
    !dates(recurrence, &[], date, date).is_empty()
}

/// Turns one occurrence into a real event so it can get roles, setlists, and attendance...
pub async fn materialize(recurrence: &EventRecurrence, date: Date) -> laravel::Result<Event> {
    if let Some(existing) = materialized(recurrence.id, date).await? {
        return Ok(existing);
    }

    let template = Event::find_or_fail(recurrence.event_id).await?;

    let event = db::transaction(async |_| {
        let event = create!(Event {
            group_id: template.group_id,
            created_by: template.created_by,
            title: &template.title,
            kind: template.kind,
            description: template.description.clone(),
            location: template.location.clone(),
            start_datetime: date.to_datetime(template.start_datetime.time()),
            end_datetime: date.to_datetime(template.end_datetime.time()),
            status: EventStatus::Scheduled,
            color: &template.color,
            is_template: false,
            recurrence_id: recurrence.id,
            original_date: date,
        })
        .await?;

        record_exception(recurrence.id, date, ExceptionType::Modified, Some(event.id)).await?;

        events::convene(&event).await?;

        Ok(event)
    })
    .await?;

    Ok(event)
}

pub async fn materialized(recurrence_id: i64, date: Date) -> laravel::Result<Option<Event>> {
    Event::query()
        .filter(Event::recurrence_id.eq(recurrence_id) & Event::original_date.eq(date))
        .first()
        .await
}

/// Cancels one occurrence, including its real event when it was already materialized...
pub async fn cancel(recurrence: &EventRecurrence, date: Date) -> laravel::Result<()> {
    if let Some(mut event) = materialized(recurrence.id, date).await? {
        update!(event {
            status: EventStatus::Cancelled
        })
        .await?;
        return Ok(());
    }

    record_exception(recurrence.id, date, ExceptionType::Cancelled, None).await
}

/// Changes to an occurrence or a whole series...
#[derive(Default)]
pub struct Changes {
    pub title: Option<String>,
    pub description: Option<String>,
    pub location: Option<String>,
    pub color: Option<String>,
    pub start_time: Option<Time>,
    pub end_time: Option<Time>,
}

pub async fn update_occurrence(recurrence: &EventRecurrence, date: Date, changes: Changes) -> laravel::Result<Event> {
    let mut event = materialize(recurrence, date).await?;

    apply(&mut event, &changes).await?;

    Ok(event)
}

pub async fn update_series(recurrence: &EventRecurrence, changes: Changes) -> laravel::Result<Event> {
    let mut template = Event::find_or_fail(recurrence.event_id).await?;

    apply(&mut template, &changes).await?;

    Ok(template)
}

/// Ends the series the day before `date` and starts a new one from `date` with the changes...
pub async fn split_from(recurrence: &EventRecurrence, date: Date, changes: Changes) -> laravel::Result<Event> {
    let template = Event::find_or_fail(recurrence.event_id).await?;

    let mut recurrence = recurrence.clone();
    let original_end = recurrence.ends_at;

    let start_time = changes.start_time.unwrap_or(template.start_datetime.time());
    let end_time = changes.end_time.unwrap_or(template.end_datetime.time());

    let new_template = Template {
        group_id: template.group_id,
        created_by: template.created_by,
        title: changes.title.clone().unwrap_or(template.title.clone()),
        kind: template.kind,
        description: changes.description.clone().or(template.description.clone()),
        location: changes.location.clone().or(template.location.clone()),
        color: Some(changes.color.clone().unwrap_or(template.color.clone())),
        start_time,
        end_time,
    };

    let rule = Rule {
        frequency: recurrence.frequency,
        interval: recurrence.interval,
        days_of_week: recurrence.days_of_week.0.clone(),
        day_of_month: recurrence.day_of_month,
        starts_at: date,
        ends_at: original_end,
        occurrences_limit: None,
    };

    update!(recurrence {
        ends_at: date.yesterday().ok()
    })
    .await?;

    create(new_template, rule).await
}

async fn apply(event: &mut Event, changes: &Changes) -> laravel::Result<()> {
    let start_date = event.start_datetime.date();
    let end_date = event.end_datetime.date();
    let mut builder = event.update();

    if let Some(title) = &changes.title {
        builder = builder.title(title);
    }

    if let Some(description) = &changes.description {
        builder = builder.description(description.clone());
    }

    if let Some(location) = &changes.location {
        builder = builder.location(location.clone());
    }

    if let Some(color) = &changes.color {
        builder = builder.color(color);
    }

    if let Some(start) = changes.start_time {
        builder = builder.start_datetime(start_date.to_datetime(start));
    }

    if let Some(end) = changes.end_time {
        builder = builder.end_datetime(end_date.to_datetime(end));
    }

    builder.await?;

    Ok(())
}

pub fn virtual_occurrence(template: &Event, recurrence: &EventRecurrence, date: Date) -> VirtualOccurrence {
    VirtualOccurrence {
        id: format!("recurring_{}_{date}", recurrence.id),
        group_id: template.group_id,
        title: template.title.clone(),
        kind: template.kind,
        description: template.description.clone(),
        location: template.location.clone(),
        start_datetime: date.to_datetime(template.start_datetime.time()),
        end_datetime: date.to_datetime(template.end_datetime.time()),
        status: EventStatus::Scheduled,
        color: template.color.clone(),
        is_recurring: true,
        is_virtual: true,
        recurrence_id: recurrence.id,
        original_date: date,
    }
}

async fn store_rule(event_id: i64, rule: &Rule) -> laravel::Result<EventRecurrence> {
    create!(EventRecurrence {
        event_id,
        frequency: rule.frequency,
        interval: rule.interval.max(1),
        days_of_week: Json(rule.days_of_week.clone()),
        day_of_month: rule.day_of_month,
        starts_at: rule.starts_at,
        ends_at: rule.ends_at,
        occurrences_limit: rule.occurrences_limit,
    })
    .await
}

async fn record_exception(
    recurrence_id: i64,
    date: Date,
    kind: ExceptionType,
    event_id: Option<i64>,
) -> laravel::Result<()> {
    EventRecurrenceException::update_or_create(
        EventRecurrenceException::event_recurrence_id.eq(recurrence_id)
            & EventRecurrenceException::original_date.eq(date),
        create!(EventRecurrenceException { kind, event_id, .. }),
    )
    .await?;

    Ok(())
}

fn occurs_on(recurrence: &EventRecurrence, interval: i64, date: Date) -> bool {
    let start = recurrence.starts_at;

    match recurrence.frequency {
        Frequency::Daily => days_between(start, date) % interval == 0,
        Frequency::Weekly => {
            let weekday = i16::from(date.weekday().to_sunday_zero_offset());
            let weeks = days_between(week_start(start), week_start(date)) / 7;

            recurrence.days_of_week.0.contains(&weekday) && weeks % interval == 0
        }
        Frequency::Monthly => {
            let day = recurrence.day_of_month.unwrap_or(start.day().into());
            let months = (i64::from(date.year()) - i64::from(start.year())) * 12
                + (i64::from(date.month()) - i64::from(start.month()));

            i16::from(date.day()) == day && months % interval == 0
        }
    }
}

fn week_start(date: Date) -> Date {
    let offset = i64::from(date.weekday().to_sunday_zero_offset());

    date.checked_sub(offset.days()).unwrap_or(date)
}

fn days_between(from: Date, to: Date) -> i64 {
    from.until((Unit::Day, to))
        .map(|span| i64::from(span.get_days()))
        .unwrap_or(0)
}
