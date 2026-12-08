//! Signing in with a Google ID token from the mobile app...

use laravel::config::Section;
use laravel::prelude::*;
use laravel::validation::invalid;

use super::sessions::DEFAULT_DEVICE;
use crate::config::services::{Google, Tokens};
use crate::http::guards;
use crate::http::json_api::{self, ApiResult, USERS};
use crate::lang;
use crate::services::google;

#[laravel::input]
#[validate(anyone)]
pub struct GoogleLogin {
    #[validate(required)]
    id_token: String,
    #[validate(max_length(100))]
    device_name: Option<String>,
}

pub async fn store(tokens: Section<Tokens>, config: Section<Google>, Valid(form): Valid<GoogleLogin>) -> ApiResult {
    let Some(profile) = google::verify(&form.id_token, &config.client_ids).await? else {
        invalid!(id_token => lang::t("auth.google_token_invalid"));
    };

    let (user, is_new_user) = google::find_or_create_user(profile).await?;

    if !user.is_active {
        return Err(json_api::abort(403, "auth.account_disabled"));
    }

    let device = form.device_name.as_deref().unwrap_or(DEFAULT_DEVICE);
    let token = guards::issue(&user, device, tokens.lifetime_days).await?;

    Ok(json_api::resource(&USERS, &user)?
        .message("auth.google_login_success")
        .meta("token", token)
        .meta("is_new_user", is_new_user))
}
