use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::{events, notify};
use crate::jobs::SendEventReminder;
use crate::models::{AttendanceStatus, Event, EventAttendee, Reminder};

/// Queues every reminder whose time has come. The scheduler runs this each minute...
pub async fn dispatch_due() -> laravel::Result<()> {
    let pending = Reminder::query()
        .filter(Reminder::is_sent.eq(false))
        .with(Reminder::event.with(Event::group))
        .get()
        .await?;

    let now = laravel::now().timestamp();

    for reminder in pending {
        let starts_at = events::starts_at(&reminder.event, &reminder.event.group)?;
        let due_at = starts_at.checked_sub((reminder.minutes_before as i64).minutes())?;

        if due_at <= now {
            SendEventReminder {
                reminder_id: reminder.id,
            }
            .dispatch()
            .await?;
        }
    }

    Ok(())
}

/// Sends the reminder to everyone still expected at the event. Claims it first so it goes out once...
pub async fn deliver(reminder: Reminder) -> laravel::Result<()> {
    let claimed = update!(Reminder::query()
        .filter(Reminder::id.eq(reminder.id) & Reminder::is_sent.eq(false))
    {
        is_sent: true,
        sent_at: laravel::now(),
    })
    .await?;

    if claimed == 0 {
        return Ok(());
    }

    let event = Event::query()
        .with(Event::group)
        .find_or_fail(reminder.event_id)
        .await?;

    let starts_at = events::starts_at(&event, &event.group)?;

    if event.is_cancelled() || starts_at.is_past() {
        return Ok(());
    }

    let attendees = EventAttendee::query()
        .filter(EventAttendee::event_id.eq(event.id))
        .filter(EventAttendee::status.is_in([AttendanceStatus::Pending, AttendanceStatus::Confirmed]))
        .with(EventAttendee::user)
        .get()
        .await?;

    let location = event
        .location
        .as_ref()
        .map(|place| format!(" en {place}"))
        .unwrap_or_default();

    let notice = notify::Notice {
        kind: "event_reminder",
        title: format!("Recordatorio: {}", event.title),
        body: format!(
            "El evento \"{}\" comienza el {}{location}.",
            event.title,
            event.start_datetime.strftime("%d/%m/%Y %H:%M"),
        ),
        data: json!({
            "event_id": event.id,
            "group_id": event.group_id,
            "type": event.kind,
            "start_date": event.start_datetime,
        }),
        channel: reminder.channel,
    };

    for attendee in &attendees {
        notify::user(&attendee.user, &notice).await?;
    }

    Ok(())
}
