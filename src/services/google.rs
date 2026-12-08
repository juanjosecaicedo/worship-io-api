use laravel::http::client;
use laravel::model::update;
use serde::Deserialize;

use crate::models::User;

const TOKEN_INFO_URL: &str = "https://oauth2.googleapis.com/tokeninfo";
const ISSUERS: [&str; 2] = ["accounts.google.com", "https://accounts.google.com"];

#[derive(Debug, Deserialize)]
pub struct GoogleProfile {
    pub sub: String,
    pub email: String,
    pub name: Option<String>,
    pub picture: Option<String>,
    #[serde(default, deserialize_with = "flexible_bool")]
    pub email_verified: bool,
    aud: String,
    iss: String,
}

/// Verifies a Google ID token sent by the mobile app, returning its profile when it's valid for one of our clients...
pub async fn verify(id_token: &str, client_ids: &[String]) -> laravel::Result<Option<GoogleProfile>> {
    let response = client::get(TOKEN_INFO_URL).query([("id_token", id_token)]).await?;

    if !response.successful() {
        tracing::warn!(status = %response.status(), "Google token verification failed");
        return Ok(None);
    }

    let profile: GoogleProfile = response.json()?;

    let issued_to_us = client_ids.iter().any(|id| id == &profile.aud);
    let issued_by_google = ISSUERS.contains(&profile.iss.as_str());

    Ok((issued_to_us && issued_by_google).then_some(profile))
}

/// Finds the user by Google ID, then by a verified email, or signs them up. Returns whether they're new...
pub async fn find_or_create_user(profile: GoogleProfile) -> laravel::Result<(User, bool)> {
    let email = profile.email.to_lowercase();

    if let Some(mut user) = User::first_where(User::google_id.eq(&profile.sub)).await? {
        update!(user {
            avatar: profile.picture.or(user.avatar.clone()),
            last_login_at: laravel::now(),
        })
        .await?;

        return Ok((user, false));
    }

    if let Some(mut user) = User::first_where(User::email.eq(&email)).await? {
        if !profile.email_verified {
            laravel::abort!(409, "{}", crate::lang::t("auth.google_email_unverified"));
        }

        update!(user {
            google_id: profile.sub,
            avatar: profile.picture.or(user.avatar.clone()),
            email_verified_at: user.email_verified_at.unwrap_or(laravel::now().timestamp()),
            last_login_at: laravel::now(),
        })
        .await?;

        return Ok((user, false));
    }

    let name = profile.name.unwrap_or_else(|| email.clone());
    let username = User::available_username(&email).await?;
    let mut create = User::create()
        .name(name)
        .email(&email)
        .username(username)
        .google_id(profile.sub)
        .avatar(profile.picture)
        .password(laravel::str::password(32))
        .has_password(false)
        .last_login_at(laravel::now());

    if profile.email_verified {
        create = create.email_verified_at(laravel::now());
    }

    let user = create.await?;

    Ok((user, true))
}

fn flexible_bool<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flexible {
        Bool(bool),
        Text(String),
    }

    Ok(match Flexible::deserialize(deserializer)? {
        Flexible::Bool(value) => value,
        Flexible::Text(value) => value == "true",
    })
}
