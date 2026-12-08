use std::collections::BTreeMap;

use laravel::mail::{self, Mailable, Message};
use laravel::model::create;
use serde_json::Value;

use crate::jobs::SendPushNotification;
use crate::models::{Channel, GroupMember, Notification, User, UserPreference};

/// A notification for one or more users, stored in their inbox and delivered on its channel...
pub struct Notice {
    pub kind: &'static str,
    pub title: String,
    pub body: String,
    pub data: Value,
    pub channel: Channel,
}

/// Sends the notice to one user, unless they turned this kind of notification off...
pub async fn user(user: &User, notice: &Notice) -> laravel::Result<Option<Notification>> {
    let preference = format!("notifications_{}", notice.kind);

    if UserPreference::default_for(&preference).is_some() && !UserPreference::is_enabled(user.id, &preference).await? {
        return Ok(None);
    }

    let notification = create!(Notification {
        user_id: user.id,
        kind: notice.kind,
        title: &notice.title,
        body: &notice.body,
        data: notice.data.clone(),
        channel: notice.channel,
    })
    .await?;

    if notice.channel.sends_push()
        && user.fcm_token.is_some()
        && UserPreference::is_enabled(user.id, "notifications_push").await?
    {
        SendPushNotification {
            user_id: user.id,
            title: notice.title.clone(),
            body: notice.body.clone(),
            data: push_data(&notice.data, notice.kind),
        }
        .dispatch()
        .await?;
    }

    if notice.channel.sends_email() && UserPreference::is_enabled(user.id, "notifications_email").await? {
        mail::to(user.email.as_str())
            .queue(NoticeMail {
                title: notice.title.clone(),
                body: notice.body.clone(),
            })
            .await?;
    }

    Ok(Some(notification))
}

pub async fn users(users: &[User], notice: &Notice) -> laravel::Result<()> {
    for recipient in users {
        user(recipient, notice).await?;
    }

    Ok(())
}

/// Sends the notice to every active member of a group, optionally skipping whoever caused it...
pub async fn group(group_id: i64, except: Option<i64>, notice: &Notice) -> laravel::Result<()> {
    let members = GroupMember::query()
        .filter(GroupMember::group_id.eq(group_id) & GroupMember::is_active.eq(true))
        .filter(except.map(|id| GroupMember::user_id.ne(id)))
        .with(GroupMember::user)
        .get()
        .await?;

    for member in &members {
        user(&member.user, notice).await?;
    }

    Ok(())
}

/// FCM only carries string values in `data`...
fn push_data(data: &Value, kind: &str) -> BTreeMap<String, String> {
    let mut fields: BTreeMap<String, String> = data
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| {
            let value = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };

            (key.clone(), value)
        })
        .collect();

    fields.insert("type".to_owned(), kind.to_owned());

    fields
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct NoticeMail {
    pub title: String,
    pub body: String,
}

impl Mailable for NoticeMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new().subject(&self.title).text(self.body.clone()))
    }
}
