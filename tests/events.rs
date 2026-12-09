mod support;

use app::actions::reminders;
use app::models::{AttendanceStatus, Event, EventAttendee, EventRecurrence, GroupRole, Notification, Reminder, User};
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use serde_json::Value;

fn in_days(days: i64) -> Date {
    laravel::time::today().checked_add(days.days()).unwrap()
}

async fn create_event(app: &Application, user: &User, group_id: i64, days_ahead: i64) -> i64 {
    let day = in_days(days_ahead);

    let response = app
        .post(format!("/api/v1/groups/{group_id}/events"))
        .acting_as(user)
        .json(json!({
            "title": "Servicio",
            "type": "service",
            "start_datetime": format!("{day}T10:00:00"),
            "end_datetime": format!("{day}T12:00:00"),
        }))
        .await;

    response.assert_created();

    support::id(&response)
}

#[laravel::test]
async fn events_convene_every_active_member(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let day = in_days(3);

    app.post(format!("/api/v1/groups/{}/events", group.id))
        .acting_as(&ana)
        .json(json!({
            "title": "Servicio dominical",
            "type": "service",
            "start_datetime": format!("{day}T09:00:00"),
            "end_datetime": format!("{day}T11:00:00"),
        }))
        .await
        .assert_created()
        .assert_json_path("data.type", "events")
        .assert_json_path("data.attributes.type", "service")
        .assert_json_path("data.attributes.status", "scheduled")
        .assert_json_count_at("data.relationships.attendees.data", 2);

    let notified = Notification::query()
        .filter(Notification::user_id.eq(luis.id) & Notification::kind.eq("event_created"))
        .exists()
        .await?;
    assert!(notified);

    app.post(format!("/api/v1/groups/{}/events", group.id))
        .acting_as(&luis)
        .json(json!({ "title": "x", "type": "service", "start_datetime": format!("{day}T09:00:00"), "end_datetime": format!("{day}T10:00:00") }))
        .await
        .assert_forbidden();

    app.post(format!("/api/v1/groups/{}/events", group.id))
        .acting_as(&ana)
        .json(json!({ "title": "Mal", "type": "service", "start_datetime": format!("{day}T09:00:00"), "end_datetime": format!("{day}T08:00:00") }))
        .await
        .assert_json_path("errors.0.source.pointer", "/data/attributes/end_datetime");

    Ok(())
}

#[laravel::test]
async fn members_answer_and_leaders_record_attendance(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let event = create_event(&app, &ana, group.id, 2).await;

    app.put(format!("/api/v1/events/{event}/attendance"))
        .acting_as(&luis)
        .json(json!({ "status": "confirmed", "notes": "Llego temprano" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.status", "confirmed");

    app.put(format!("/api/v1/events/{event}/attendees"))
        .acting_as(&luis)
        .json(json!({ "attendances": [{ "user_id": luis.id, "attended": true }] }))
        .await
        .assert_forbidden();

    app.put(format!("/api/v1/events/{event}/attendees"))
        .acting_as(&ana)
        .json(json!({ "attendances": [{ "user_id": luis.id, "attended": true }, { "user_id": ana.id, "attended": false }] }))
        .await
        .assert_ok();

    app.get(format!("/api/v1/events/{event}/attendees"))
        .acting_as(&luis)
        .await
        .assert_ok()
        .assert_json_count_at("data", 2)
        .assert_json_path("meta.counts.attended", 1)
        .assert_json_path("meta.counts.absent", 1);

    Ok(())
}

#[laravel::test]
async fn roles_allow_one_band_director_and_notify_the_member(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let outsider = support::user("eva@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Musician).await?;

    let event = create_event(&app, &ana, group.id, 2).await;
    let roles = format!("/api/v1/events/{event}/roles");

    let role = app
        .post(&roles)
        .acting_as(&ana)
        .json(json!({ "user_id": luis.id, "role": "band_director" }))
        .await;
    role.assert_created()
        .assert_json_path("data.relationships.user.data.id", luis.id.to_string());

    app.post(&roles)
        .acting_as(&ana)
        .json(json!({ "user_id": ana.id, "role": "band_director" }))
        .await
        .assert_status(409);

    app.post(&roles)
        .acting_as(&ana)
        .json(json!({ "user_id": outsider.id, "role": "vocalist" }))
        .await
        .assert_unprocessable();

    app.patch(format!("/api/v1/roles/{}", support::id(&role)))
        .acting_as(&ana)
        .json(json!({ "notes": "Llega a las 8" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.notes", "Llega a las 8");

    let notified = Notification::query()
        .filter(Notification::user_id.eq(luis.id) & Notification::kind.eq("role_assigned"))
        .exists()
        .await?;
    assert!(notified);

    Ok(())
}

#[laravel::test]
async fn weekly_events_expand_into_occurrences(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;

    let starts = in_days(1);
    let weekday = i16::from(starts.weekday().to_sunday_zero_offset());

    app.post(format!("/api/v1/groups/{}/recurring-events", group.id))
        .acting_as(&ana)
        .json(json!({
            "title": "Ensayo",
            "type": "rehearsal",
            "start_time": "19:00",
            "end_time": "21:00",
            "recurrence": { "frequency": "weekly", "days_of_week": [weekday], "starts_at": starts, "occurrences_limit": 8 },
        }))
        .await
        .assert_created()
        .assert_json_path("data.attributes.is_template", true);

    let materialized = Event::query()
        .filter(Event::group_id.eq(group.id) & Event::recurrence_id.is_not_null())
        .count()
        .await?;
    assert_eq!(materialized, 4, "the next four occurrences get real events");

    let to = starts.checked_add(10.weeks())?;
    let list = app
        .get(format!(
            "/api/v1/groups/{}/events?from={starts}&to={to}&per_page=50",
            group.id
        ))
        .acting_as(&ana)
        .await;

    list.assert_ok().assert_json_path("meta.page.total", 8);

    let items = list.json()["data"].as_array().cloned().unwrap_or_default();
    let virtual_count = items
        .iter()
        .filter(|item| item["attributes"]["is_virtual"] == Value::Bool(true))
        .count();
    assert_eq!(virtual_count, 4);
    assert!(items.iter().all(|item| {
        item["attributes"]["start_datetime"]
            .as_str()
            .unwrap()
            .ends_with("19:00:00")
    }));
    assert!(
        items
            .iter()
            .any(|item| item["id"].as_str().unwrap().starts_with("recurring_"))
    );

    Ok(())
}

#[laravel::test]
async fn occurrences_are_cancelled_edited_and_split(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let starts = in_days(1);

    app.post(format!("/api/v1/groups/{}/recurring-events", group.id))
        .acting_as(&ana)
        .json(json!({
            "title": "Oración",
            "type": "meeting",
            "start_time": "06:00",
            "end_time": "07:00",
            "recurrence": { "frequency": "daily", "interval": 2, "starts_at": starts },
        }))
        .await
        .assert_created();

    let recurrence = EventRecurrence::query().first().await?.unwrap();
    let base = format!("/api/v1/recurrences/{}/occurrences", recurrence.id);

    let off_day = starts.checked_add(1.day())?;
    app.post(format!("{base}/{off_day}"))
        .acting_as(&ana)
        .await
        .assert_not_found();

    let tenth = starts.checked_add(10.days())?;
    app.patch(format!("{base}/{tenth}"))
        .acting_as(&luis)
        .json(json!({ "scope": "all", "title": "x" }))
        .await
        .assert_forbidden();

    app.patch(format!("{base}/{tenth}"))
        .acting_as(&ana)
        .json(json!({ "scope": "this", "status": "cancelled" }))
        .await
        .assert_ok();

    let twelfth = starts.checked_add(12.days())?;
    app.patch(format!("{base}/{twelfth}"))
        .acting_as(&ana)
        .json(json!({ "scope": "this", "title": "Oración especial", "start_time": "05:30" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.title", "Oración especial")
        .assert_json_path("data.attributes.start_datetime", format!("{twelfth}T05:30:00"));

    let to = starts.checked_add(14.days())?;
    let list = app
        .get(format!(
            "/api/v1/groups/{}/events?from={starts}&to={to}&per_page=50",
            group.id
        ))
        .acting_as(&ana)
        .await;

    let dates: Vec<String> = list.json()["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["attributes"]["start_datetime"].as_str().unwrap()[..10].to_owned())
        .collect();

    assert!(!dates.contains(&tenth.to_string()), "the cancelled date is gone");
    assert_eq!(
        dates.iter().filter(|date| **date == twelfth.to_string()).count(),
        1,
        "edited dates appear once"
    );
    assert_eq!(dates.len(), 7);

    let sixteenth = starts.checked_add(16.days())?;
    app.patch(format!("{base}/{sixteenth}"))
        .acting_as(&ana)
        .json(json!({ "scope": "this_and_following", "start_time": "07:00", "end_time": "08:00" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.is_template", true);

    let mut original = recurrence.clone();
    original.refresh().await?;
    assert_eq!(original.ends_at, Some(sixteenth.yesterday()?));

    Ok(())
}

#[laravel::test]
async fn due_reminders_go_out_once(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let event = create_event(&app, &ana, group.id, 3).await;

    app.post(format!("/api/v1/events/{event}/reminders"))
        .acting_as(&ana)
        .json(json!({ "minutes_before": 1440, "channel": "in_app" }))
        .await
        .assert_created()
        .assert_json_path("data.type", "reminders")
        .assert_json_path("data.attributes.label", "1 días antes");

    app.post(format!("/api/v1/events/{event}/reminders"))
        .acting_as(&ana)
        .json(json!({ "minutes_before": 1440, "channel": "in_app" }))
        .await
        .assert_status(409);

    reminders::dispatch_due().await?;
    assert!(!Reminder::query().first().await?.unwrap().is_sent, "not due yet");

    // The event is at 10:00 Bogotá in three days; a day before is due whatever the hour this test runs.
    app.travel_to(in_days(2).at(10, 1, 0, 0).in_tz("America/Bogota")?);

    reminders::dispatch_due().await?;
    reminders::dispatch_due().await?;

    let sent = Notification::query()
        .filter(Notification::kind.eq("event_reminder"))
        .count()
        .await?;
    assert_eq!(sent, 2, "each attendee once");

    Ok(())
}

#[laravel::test]
async fn cancelling_an_event_keeps_it_and_notifies(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let event = create_event(&app, &ana, group.id, 4).await;

    app.delete(format!("/api/v1/events/{event}"))
        .acting_as(&luis)
        .await
        .assert_forbidden();
    app.delete(format!("/api/v1/events/{event}"))
        .acting_as(&ana)
        .await
        .assert_ok();

    let event = Event::find_or_fail(event).await?;
    assert!(event.is_cancelled());

    let attendees = EventAttendee::query()
        .filter(EventAttendee::event_id.eq(event.id) & EventAttendee::status.eq(AttendanceStatus::Pending))
        .count()
        .await?;
    assert_eq!(attendees, 2);

    let notified = Notification::query()
        .filter(Notification::user_id.eq(luis.id) & Notification::kind.eq("event_cancelled"))
        .exists()
        .await?;
    assert!(notified);

    Ok(())
}

#[laravel::test]
async fn outsiders_cannot_reach_an_event_by_its_id(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let eva = support::user("eva@example.com").await?;
    let group = support::group_of(&ana).await?;

    let event = create_event(&app, &ana, group.id, 2).await;

    app.get(format!("/api/v1/events/{event}"))
        .acting_as(&eva)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/events/{event}/setlists"))
        .acting_as(&eva)
        .await
        .assert_not_found();

    Ok(())
}
