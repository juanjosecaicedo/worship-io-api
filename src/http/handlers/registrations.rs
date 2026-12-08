use laravel::config::Section;
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;

use super::sessions::DEFAULT_DEVICE;
use crate::config::services::Tokens;
use crate::http::guards;
use crate::http::json_api::{self, ApiResult, USERS};
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Register {
    #[validate(required, max_length(100))]
    name: String,
    #[transform(lowercase)]
    #[validate(bail, required, email, max_length(150), unique(User::email))]
    email: String,
    #[transform(lowercase)]
    #[validate(bail, max_length(100), alpha_dash, unique(User::username))]
    username: Option<String>,
    #[validate(required, password, confirmed)]
    password: Password,
    #[validate(max_length(20))]
    phone: Option<String>,
    #[validate(max_length(100))]
    device_name: Option<String>,
}

pub async fn store(tokens: Section<Tokens>, Valid(form): Valid<Register>) -> ApiResult {
    let username = match form.username {
        Some(username) => username,
        None => User::available_username(&form.email).await?,
    };

    let user = create!(User {
        name: &form.name,
        email: &form.email,
        username,
        password: &form.password,
        phone: form.phone,
    })
    .await?;

    let device = form.device_name.as_deref().unwrap_or(DEFAULT_DEVICE);
    let token = guards::issue(&user, device, tokens.lifetime_days).await?;

    Ok(json_api::resource(&USERS, &user)?
        .created()
        .message("auth.register_success")
        .meta("token", token))
}
