use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::hash::{self, Password};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::config::services::{Google, Tokens};
use crate::http::guards;
use crate::http::json::{self, ApiResponse};
use crate::lang;
use crate::models::{GroupMember, User, UserPreference};
use crate::services::google;

const DEFAULT_DEVICE: &str = "worship-io-app";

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

pub async fn register(tokens: Section<Tokens>, Valid(form): Valid<Register>) -> laravel::Result<ApiResponse> {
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

    Ok((
        StatusCode::CREATED,
        Json(json!({ "message": lang::t("auth.register_success"), "data": user, "token": token })),
    ))
}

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

pub async fn login(tokens: Section<Tokens>, Valid(form): Valid<Login>) -> laravel::Result<ApiResponse> {
    let user = User::first_where(User::email.eq(&form.email)).await?;

    let Some(mut user) = user.filter(|user| user.has_password) else {
        hash::make(&form.password).await?;
        invalid!(email => lang::t("auth.invalid_credentials"));
    };

    if !hash::check(&form.password, &user.password).await {
        invalid!(email => lang::t("auth.invalid_credentials"));
    }

    if !user.is_active {
        return Err(json::abort(403, "auth.account_deactivated"));
    }

    update!(user {
        last_login_at: laravel::now()
    })
    .await?;

    let device = form.device_name.as_deref().unwrap_or(DEFAULT_DEVICE);
    let token = guards::issue(&user, device, tokens.lifetime_days).await?;

    Ok((
        StatusCode::OK,
        Json(json!({ "message": lang::t("auth.login_success"), "data": user, "token": token })),
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct GoogleLogin {
    #[validate(required)]
    id_token: String,
    #[validate(max_length(100))]
    device_name: Option<String>,
}

pub async fn google(
    tokens: Section<Tokens>,
    config: Section<Google>,
    Valid(form): Valid<GoogleLogin>,
) -> laravel::Result<ApiResponse> {
    let Some(profile) = google::verify(&form.id_token, &config.client_ids).await? else {
        invalid!(id_token => lang::t("auth.google_token_invalid"));
    };

    let (user, is_new_user) = google::find_or_create_user(profile).await?;

    if !user.is_active {
        return Err(json::abort(403, "auth.account_disabled"));
    }

    let device = form.device_name.as_deref().unwrap_or(DEFAULT_DEVICE);
    let token = guards::issue(&user, device, tokens.lifetime_days).await?;

    Ok((
        StatusCode::OK,
        Json(json!({
            "message": lang::t("auth.google_login_success"),
            "data": user,
            "token": token,
            "is_new_user": is_new_user,
        })),
    ))
}

pub async fn logout(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    if let Some(id) = guards::current_token_id() {
        crate::models::PersonalAccessToken::query()
            .filter(crate::models::PersonalAccessToken::id.eq(id))
            .filter(crate::models::PersonalAccessToken::user_id.eq(user.id))
            .delete()
            .await?;
    }

    Ok(json::message("auth.logout_success"))
}

pub async fn me(Authenticated(mut user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    user.load((User::vocal_profile, User::preferences)).await?;

    let memberships = GroupMember::query()
        .filter(GroupMember::user_id.eq(user.id))
        .filter(GroupMember::is_active.eq(true))
        .has_where(GroupMember::group, crate::models::Group::is_active.eq(true))
        .with(GroupMember::group)
        .get()
        .await?;

    let groups: Vec<_> = memberships
        .iter()
        .map(|membership| {
            json!({
                "id": membership.group.id,
                "name": membership.group.name,
                "color": membership.group.color,
                "avatar": membership.group.avatar,
                "role": membership.role,
                "instrument": membership.instrument,
            })
        })
        .collect();

    let preferences = UserPreference::resolve(&user.preferences);

    let mut data = serde_json::to_value(&user)?;
    data["preferences"] = json!(preferences);
    data["groups"] = json!(groups);

    Ok(json::data(data))
}
