use laravel::model::row;
use laravel::time::Timestamp;

use crate::models::{AttendanceStatus, Event, EventAttendee, Group, GroupMember};

/// Adds every active member of the event's group to its attendance list as pending...
pub async fn convene(event: &Event) -> laravel::Result<()> {
    let member_ids = GroupMember::query()
        .filter(GroupMember::group_id.eq(event.group_id) & GroupMember::is_active.eq(true))
        .pluck(GroupMember::user_id)
        .await?;

    let already = EventAttendee::query()
        .filter(EventAttendee::event_id.eq(event.id))
        .pluck(EventAttendee::user_id)
        .await?;

    let rows: Vec<_> = member_ids
        .into_iter()
        .filter(|user_id| !already.contains(user_id))
        .map(|user_id| {
            row!(EventAttendee {
                event_id: event.id,
                user_id,
                status: AttendanceStatus::Pending,
            })
        })
        .collect();

    if !rows.is_empty() {
        EventAttendee::insert(rows).await?;
    }

    Ok(())
}

/// The moment an event starts, reading its wall-clock time in the group's time zone...
pub fn starts_at(event: &Event, group: &Group) -> laravel::Result<Timestamp> {
    Ok(event.start_datetime.in_tz(&group.timezone)?.timestamp())
}
