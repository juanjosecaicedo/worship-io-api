use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::http::json_api::{self, ApiResult, NOTIFICATIONS};
use crate::models::{Notification, User};

#[laravel::query]
pub struct Filters {
    #[default]
    unread: bool,
    #[default = 20]
    #[validate(min_value(1), max_value(100))]
    per_page: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Change {
    pub read: bool,
}

/// The user's inbox, newest first, with how many are unread in `meta`...
pub async fn index(Authenticated(user): Authenticated<User>, Query(filters): Query<Filters>) -> ApiResult {
    let notifications = Notification::query()
        .filter(Notification::user_id.eq(user.id))
        .filter(filters.unread.then(Notification::is_unread))
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .paginate(filters.per_page)
        .await?;

    let unread_count = Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::is_unread())
        .count()
        .await?;

    Ok(json_api::page(&NOTIFICATIONS, notifications)?.meta("unread_count", unread_count))
}

/// Marks one notification as read (`{ "read": true }`) or unread again...
pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut notification: Notification,
    Valid(input): Valid<Change>,
) -> ApiResult {
    ensure_owner(&user, &notification)?;

    match (input.read, notification.read_at.is_some()) {
        (true, false) => {
            update!(notification {
                read_at: laravel::now()
            })
            .await?
        }
        (false, true) => {
            update!(notification {
                read_at: None::<Timestamp>
            })
            .await?
        }
        _ => {}
    }

    json_api::resource(&NOTIFICATIONS, notification)
}

pub async fn destroy(Authenticated(user): Authenticated<User>, notification: Notification) -> ApiResult {
    ensure_owner(&user, &notification)?;

    notification.delete().await?;

    json_api::message("notifications.deleted_success")
}

fn ensure_owner(user: &User, notification: &Notification) -> laravel::Result<()> {
    laravel::abort_if(notification.user_id != user.id, 404)
}
