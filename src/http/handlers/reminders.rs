use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::events;
use crate::http::json_api::{self, ApiResult, REMINDERS};
use crate::models::{Channel, Event, Group, GroupPolicy, Reminder, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewReminder {
    #[validate(required, min_value(5), max_value(20160))]
    pub minutes_before: i32,
    pub channel: Channel,
}

/// The event's reminders, with the usual choices in `meta.presets`...
pub async fn index(Authenticated(user): Authenticated<User>, event: Event) -> ApiResult {
    let group = event.owner().await?;
    user.authorize(GroupPolicy::view, &group).await?;

    let reminders = Reminder::query()
        .filter(Reminder::event_id.eq(event.id))
        .order_by(Reminder::minutes_before)
        .get()
        .await?;

    let data: Vec<Value> = reminders
        .iter()
        .map(|reminder| attributes(reminder, &event, &group))
        .collect();

    let presets: Vec<Value> = Reminder::PRESETS
        .iter()
        .map(|(minutes, label)| json!({ "label": label, "minutes": minutes }))
        .collect();

    Ok(json_api::collection(&REMINDERS, data)?.meta("presets", presets))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    event: Event,
    Valid(input): Valid<NewReminder>,
) -> ApiResult {
    let group = event.owner().await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    if events::starts_at(&event, &group)?.is_past() {
        return Err(json_api::abort(422, "notifications.reminder_event_past"));
    }

    let exists = Reminder::query()
        .filter(Reminder::event_id.eq(event.id))
        .filter(Reminder::minutes_before.eq(input.minutes_before) & Reminder::channel.eq(input.channel))
        .exists()
        .await?;

    if exists {
        return Err(json_api::abort(409, "notifications.reminder_exists"));
    }

    let reminder = create!(Reminder {
        event_id: event.id,
        created_by: user.id,
        minutes_before: input.minutes_before,
        channel: input.channel,
    })
    .await?;

    Ok(json_api::resource(&REMINDERS, attributes(&reminder, &event, &group))?
        .created()
        .message("notifications.reminder_created"))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, reminder: Reminder) -> ApiResult {
    user.authorize(GroupPolicy::manage, &reminder.parent().await?.owner().await?)
        .await?;

    if reminder.is_sent {
        return Err(json_api::abort(422, "notifications.cannot_delete_sent_reminder"));
    }

    reminder.delete().await?;

    json_api::message("notifications.reminder_deleted")
}

fn attributes(reminder: &Reminder, event: &Event, group: &Group) -> Value {
    let scheduled_at = events::starts_at(event, group)
        .ok()
        .and_then(|starts| starts.checked_sub(i64::from(reminder.minutes_before).minutes()).ok());

    let mut data = serde_json::to_value(reminder).unwrap_or_default();
    data["label"] = json!(reminder.label());
    data["scheduled_at"] = json!(scheduled_at);

    data
}
