use laravel::db::Condition;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Event, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Push,
    Email,
    Sms,
    InApp,
    Whatsapp,
    Both,
}

impl Channel {
    pub fn sends_push(self) -> bool {
        matches!(self, Self::Push | Self::Both)
    }

    pub fn sends_email(self) -> bool {
        matches!(self, Self::Email | Self::Both)
    }
}

#[model]
pub struct Notification {
    pub id: i64,
    #[serde(skip)]
    pub user_id: i64,
    #[column("type")]
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub body: String,
    #[default]
    pub data: serde_json::Value,
    pub channel: Channel,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Notification {
    pub fn is_unread() -> Condition {
        Notification::read_at.is_null()
    }

    pub fn is_read() -> Condition {
        Notification::read_at.is_not_null()
    }
}

#[model]
pub struct Reminder {
    pub id: i64,
    #[serde(skip)]
    pub event_id: i64,
    pub created_by: Option<i64>,
    pub minutes_before: i32,
    pub channel: Channel,
    #[default]
    pub is_sent: bool,
    pub sent_at: Option<Timestamp>,
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub event: BelongsTo<Event>,
}

impl Reminder {
    pub const PRESETS: [(u32, &'static str); 7] = [
        (15, "15 minutos antes"),
        (30, "30 minutos antes"),
        (60, "1 hora antes"),
        (180, "3 horas antes"),
        (1440, "1 día antes"),
        (4320, "3 días antes"),
        (10080, "1 semana antes"),
    ];

    pub fn label(&self) -> String {
        let minutes = self.minutes_before;

        match minutes {
            m if m < 60 => format!("{m} minutos antes"),
            m if m < 1440 => format!("{} horas antes", m / 60),
            m if m < 10080 => format!("{} días antes", m / 1440),
            m => format!("{} semanas antes", m / 10080),
        }
    }
}

impl Reminder {
    pub async fn parent(&self) -> laravel::Result<Event> {
        Event::find_or_fail(self.event_id).await
    }
}
