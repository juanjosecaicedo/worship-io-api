use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use crate::http::json::{self, ApiResponse};
use crate::models::{Notification, User};

#[laravel::query]
pub struct Filters {
    #[default]
    unread: bool,
    #[default = 20]
    #[validate(min_value(1), max_value(100))]
    per_page: u64,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<Filters>,
) -> laravel::Result<ApiResponse> {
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

    Ok(json::paginated_with(
        notifications,
        json!({ "unread_count": unread_count }),
    ))
}

pub async fn read(
    Authenticated(user): Authenticated<User>,
    mut notification: Notification,
) -> laravel::Result<ApiResponse> {
    ensure_owner(&user, &notification)?;

    if notification.read_at.is_none() {
        update!(notification {
            read_at: laravel::now()
        })
        .await?;
    }

    Ok(json::saved("notifications.marked_read", notification))
}

pub async fn read_all(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    update!(Notification::query().filter(Notification::user_id.eq(user.id) & Notification::is_unread()) {
        read_at: laravel::now(),
    })
    .await?;

    Ok(json::message("notifications.all_marked_read"))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    notification: Notification,
) -> laravel::Result<ApiResponse> {
    ensure_owner(&user, &notification)?;

    notification.delete().await?;

    Ok(json::message("notifications.deleted_success"))
}

pub async fn destroy_read(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::is_read())
        .delete()
        .await?;

    Ok(json::message("notifications.read_deleted"))
}

fn ensure_owner(user: &User, notification: &Notification) -> laravel::Result<()> {
    laravel::abort_if(notification.user_id != user.id, 404)
}
