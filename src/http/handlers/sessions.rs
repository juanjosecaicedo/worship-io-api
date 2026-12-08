//! Signing in and out of the mobile app. Each sign-in issues a token for one device...

use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::hash::{self, Password};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::config::services::Tokens;
use crate::http::guards;
use crate::http::json_api::{self, ApiResult, USERS};
use crate::lang;
use crate::models::{PersonalAccessToken, User};

pub const DEFAULT_DEVICE: &str = "worship-io-app";

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[validate(max_length(100))]
    device_name: Option<String>,
}

pub async fn store(tokens: Section<Tokens>, Valid(form): Valid<Login>) -> ApiResult {
    let user = User::first_where(User::email.eq(&form.email)).await?;

    let Some(mut user) = user.filter(|user| user.has_password) else {
        hash::make(&form.password).await?;
        invalid!(email => lang::t("auth.invalid_credentials"));
    };

    if !hash::check(&form.password, &user.password).await {
        invalid!(email => lang::t("auth.invalid_credentials"));
    }

    if !user.is_active {
        return Err(json_api::abort(403, "auth.account_deactivated"));
    }

    update!(user {
        last_login_at: laravel::now()
    })
    .await?;

    let device = form.device_name.as_deref().unwrap_or(DEFAULT_DEVICE);
    let token = guards::issue(&user, device, tokens.lifetime_days).await?;

    Ok(json_api::resource(&USERS, &user)?
        .message("auth.login_success")
        .meta("token", token))
}

/// Signs this device out by revoking the token it used...
pub async fn destroy(Authenticated(user): Authenticated<User>) -> ApiResult {
    if let Some(id) = guards::current_token_id() {
        PersonalAccessToken::query()
            .filter(PersonalAccessToken::id.eq(id) & PersonalAccessToken::user_id.eq(user.id))
            .delete()
            .await?;
    }

    json_api::message("auth.logout_success")
}
