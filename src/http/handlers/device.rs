//! The device that receives push notifications...

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;

use crate::http::json_api::{self, ApiResult};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct Device {
    #[validate(max_length(4096))]
    pub fcm_token: Option<String>,
}

/// Registers the device's FCM token, or clears it with `null` when the user signs out...
pub async fn update(Authenticated(mut user): Authenticated<User>, Valid(input): Valid<Device>) -> ApiResult {
    update!(user {
        fcm_token: input.fcm_token
    })
    .await?;

    json_api::message("users.device_updated")
}
