//! Notifications that follow model changes, replacing the PHP observers. A failed notification is
//! reported rather than failing the request that caused it...

use laravel::event::{Event as Dispatched, listener};
use laravel::model::{Created, Updated};
use serde_json::json;

use crate::actions::notify::{self, Notice};
use crate::lang;
use crate::models::{Channel, Event, EventRole, EventStatus, Group, GroupMember, User};

#[listener]
pub async fn notify_member_added(event: Dispatched<Created<GroupMember>>) {
    report(member_added(&event.model).await);
}

#[listener]
pub async fn notify_event_created(event: Dispatched<Created<Event>>) {
    report(event_created(&event.model).await);
}

#[listener]
pub async fn notify_event_changed(event: Dispatched<Updated<Event>>) {
    let cancelled = event.changes.has(Event::status) && event.model.status == EventStatus::Cancelled;
    let rescheduled = event.changes.has(Event::title)
        || event.changes.has(Event::start_datetime)
        || event.changes.has(Event::location);

    if cancelled {
        report(event_cancelled(&event.model).await);
    } else if rescheduled {
        report(event_updated(&event.model).await);
    }
}

#[listener]
pub async fn notify_role_assigned(event: Dispatched<Created<EventRole>>) {
    report(role_assigned(&event.model).await);
}

async fn member_added(member: &GroupMember) -> laravel::Result<()> {
    let group = Group::find_or_fail(member.group_id).await?;

    if group.created_by == member.user_id {
        return Ok(());
    }

    let user = User::find_or_fail(member.user_id).await?;
    let role = lang::t(&format!("groups.role_{}", member.role.as_str()));

    notify::user(
        &user,
        &Notice {
            kind: "member_added",
            title: lang::t("notifications.member_added_title"),
            body: lang::t_with(
                "notifications.member_added_body",
                &[("group", &group.name), ("role", &role)],
            ),
            data: json!({ "group_id": group.id, "role": member.role }),
            channel: Channel::Push,
        },
    )
    .await?;

    Ok(())
}

/// One notification per event: occurrences materialized from a recurring event stay quiet...
async fn event_created(event: &Event) -> laravel::Result<()> {
    if event.recurrence_id.is_some() {
        return Ok(());
    }

    let datetime = event.start_datetime.strftime("%d/%m/%Y %H:%M").to_string();

    notify::group(
        event.group_id,
        event.created_by,
        &Notice {
            kind: "event_created",
            title: lang::t("notifications.event_created_title"),
            body: lang::t_with(
                "notifications.event_created_body",
                &[("title", &event.title), ("datetime", &datetime)],
            ),
            data: json!({ "event_id": event.id, "group_id": event.group_id, "type": event.kind }),
            channel: Channel::Push,
        },
    )
    .await
}

async fn event_cancelled(event: &Event) -> laravel::Result<()> {
    notify::group(
        event.group_id,
        None,
        &Notice {
            kind: "event_cancelled",
            title: lang::t("notifications.event_cancelled_title"),
            body: lang::t_with("notifications.event_cancelled_body", &[("title", &event.title)]),
            data: json!({ "event_id": event.id, "group_id": event.group_id }),
            channel: Channel::Push,
        },
    )
    .await
}

async fn event_updated(event: &Event) -> laravel::Result<()> {
    if event.is_template {
        return Ok(());
    }

    notify::group(
        event.group_id,
        None,
        &Notice {
            kind: "event_updated",
            title: lang::t("notifications.event_updated_title"),
            body: lang::t_with("notifications.event_updated_body", &[("title", &event.title)]),
            data: json!({ "event_id": event.id, "group_id": event.group_id }),
            channel: Channel::InApp,
        },
    )
    .await
}

async fn role_assigned(role: &EventRole) -> laravel::Result<()> {
    let event = Event::find_or_fail(role.event_id).await?;
    let user = User::find_or_fail(role.user_id).await?;
    let role_name = lang::t(&format!("events.role_{}", role.role.as_str()));

    notify::user(
        &user,
        &Notice {
            kind: "role_assigned",
            title: lang::t("notifications.user_assigned_to_event_title"),
            body: lang::t_with(
                "notifications.user_assigned_to_event_body",
                &[("event", &event.title), ("role", &role_name)],
            ),
            data: json!({ "event_id": event.id, "group_id": event.group_id, "role": role.role }),
            channel: Channel::Push,
        },
    )
    .await?;

    Ok(())
}

fn report(result: laravel::Result<()>) {
    if let Err(error) = result {
        laravel::report(error);
    }
}
