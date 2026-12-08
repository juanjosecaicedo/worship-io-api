use laravel::db::Json;
use laravel::model::{BelongsTo, HasMany, HasOne, model};
use laravel::prelude::*;
use laravel::time::{
    Timestamp,
    civil::{Date, DateTime},
};
use serde::{Deserialize, Serialize};

use crate::models::{Group, Setlist, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    Service,
    Rehearsal,
    Concert,
    Meeting,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EventStatus {
    Scheduled,
    InProgress,
    Completed,
    Cancelled,
    Postponed,
}

#[model]
pub struct Event {
    pub id: i64,
    pub group_id: i64,
    pub created_by: Option<i64>,
    pub title: String,
    #[column("type")]
    #[serde(rename = "type")]
    pub kind: EventType,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start_datetime: DateTime,
    pub end_datetime: DateTime,
    pub status: EventStatus,
    #[default]
    pub color: String,
    pub gcal_event_id: Option<String>,
    #[default]
    pub is_template: bool,
    pub recurrence_id: Option<i64>,
    pub original_date: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group: BelongsTo<Group>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
    #[has_many]
    pub roles: HasMany<EventRole>,
    #[has_many]
    pub attendees: HasMany<EventAttendee>,
    #[has_many]
    pub setlists: HasMany<Setlist>,
    #[has_one]
    pub recurrence: HasOne<Option<EventRecurrence>>,
}

impl Event {
    pub fn is_cancelled(&self) -> bool {
        self.status == EventStatus::Cancelled
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EventRoleKind {
    BandDirector,
    Vocalist,
    Choir,
    Musician,
    Technician,
}

impl EventRoleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BandDirector => "band_director",
            Self::Vocalist => "vocalist",
            Self::Choir => "choir",
            Self::Musician => "musician",
            Self::Technician => "technician",
        }
    }
}

#[model]
pub struct EventRole {
    pub id: i64,
    #[serde(skip)]
    pub event_id: i64,
    pub user_id: i64,
    pub role: EventRoleKind,
    pub notes: Option<String>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub event: BelongsTo<Event>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AttendanceStatus {
    Pending,
    Confirmed,
    Declined,
    Attended,
    Absent,
}

#[model]
pub struct EventAttendee {
    pub id: i64,
    #[serde(skip)]
    pub event_id: i64,
    pub user_id: i64,
    pub status: AttendanceStatus,
    pub notes: Option<String>,
    pub responded_at: Option<Timestamp>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub event: BelongsTo<Event>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
}

#[model]
pub struct EventRecurrence {
    pub id: i64,
    pub event_id: i64,
    pub frequency: Frequency,
    #[default]
    pub interval: i16,
    #[default]
    pub days_of_week: Json<Vec<i16>>,
    pub day_of_month: Option<i16>,
    pub starts_at: Date,
    pub ends_at: Option<Date>,
    pub occurrences_limit: Option<i16>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub event: BelongsTo<Event>,
    #[has_many]
    pub exceptions: HasMany<EventRecurrenceException>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ExceptionType {
    Cancelled,
    Modified,
}

#[model]
pub struct EventRecurrenceException {
    pub id: i64,
    pub event_recurrence_id: i64,
    pub original_date: Date,
    #[column("type")]
    #[serde(rename = "type")]
    pub kind: ExceptionType,
    pub event_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub event_recurrence: BelongsTo<EventRecurrence>,
}

impl Event {
    pub async fn owner(&self) -> laravel::Result<Group> {
        Group::find_or_fail(self.group_id).await
    }
}

impl EventRole {
    pub async fn parent(&self) -> laravel::Result<Event> {
        Event::find_or_fail(self.event_id).await
    }
}

impl EventRecurrence {
    pub async fn template(&self) -> laravel::Result<Event> {
        Event::find_or_fail(self.event_id).await
    }
}
