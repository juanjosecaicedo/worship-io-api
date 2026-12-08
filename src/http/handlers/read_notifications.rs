//! The user's read notifications, as a collection to mark or clear at once...

use laravel::auth::Authenticated;
use laravel::model::update;

use crate::http::json_api::{self, ApiResult};
use crate::models::{Notification, User};

/// Marks every notification as read...
pub async fn update(Authenticated(user): Authenticated<User>) -> ApiResult {
    update!(Notification::query().filter(Notification::user_id.eq(user.id) & Notification::is_unread()) {
        read_at: laravel::now(),
    })
    .await?;

    json_api::message("notifications.all_marked_read")
}

/// Deletes every notification already read...
pub async fn destroy(Authenticated(user): Authenticated<User>) -> ApiResult {
    Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::is_read())
        .delete()
        .await?;

    json_api::message("notifications.read_deleted")
}
