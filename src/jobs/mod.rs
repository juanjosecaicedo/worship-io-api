use std::collections::BTreeMap;

use laravel::model::update;
use laravel::queue::{Queueable, job};

use crate::actions::{chat, reminders};
use crate::models::{Message, Reminder, User};
use crate::services::fcm::{self, Delivery};

#[derive(Queueable)]
pub struct SendPushNotification {
    pub user_id: i64,
    pub title: String,
    pub body: String,
    pub data: BTreeMap<String, String>,
}

#[job(queue = "notifications", tries = 3, backoff = 30.seconds(), timeout = 30.seconds())]
impl SendPushNotification {
    async fn handle(self) -> laravel::Result<()> {
        let Some(mut user) = User::find(self.user_id).await? else {
            return Ok(());
        };

        let Some(token) = user.fcm_token.clone() else {
            return Ok(());
        };

        if fcm::send(&token, &self.title, &self.body, &self.data).await? == Delivery::Unregistered {
            update!(user {
                fcm_token: None::<String>
            })
            .await?;
        }

        Ok(())
    }
}

#[derive(Queueable)]
pub struct SendEventReminder {
    pub reminder_id: i64,
}

#[job(queue = "reminders", tries = 3, backoff = 1.minutes(), timeout = 90.seconds())]
impl SendEventReminder {
    async fn handle(self) -> laravel::Result<()> {
        let Some(reminder) = Reminder::find(self.reminder_id).await? else {
            return Ok(());
        };

        if reminder.is_sent {
            return Ok(());
        }

        reminders::deliver(reminder).await
    }
}

/// Fans a new chat message out as pushes, off the request that sent it.
#[derive(Queueable)]
pub struct NotifyChatMessage {
    pub message_id: i64,
}

#[job(queue = "notifications", tries = 3, backoff = 30.seconds(), timeout = 60.seconds())]
impl NotifyChatMessage {
    async fn handle(self) -> laravel::Result<()> {
        match Message::find(self.message_id).await? {
            Some(message) => chat::notify(&message).await,
            None => Ok(()),
        }
    }
}
