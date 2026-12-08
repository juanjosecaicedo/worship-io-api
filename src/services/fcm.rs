use std::collections::BTreeMap;

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use laravel::cache;
use laravel::http::client;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::services::Fcm;

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";

/// What happened to a push message...
#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    Sent,
    /// The device token is gone (app uninstalled, token rotated): forget it...
    Unregistered,
    Skipped,
}

/// Sends a push notification through FCM's HTTP v1 API...
pub async fn send(token: &str, title: &str, body: &str, data: &BTreeMap<String, String>) -> laravel::Result<Delivery> {
    let config = laravel::config().section::<Fcm>().clone();

    let (Some(project), true) = (config.project_id.clone(), config.is_configured()) else {
        tracing::debug!("FCM is not configured; skipping push");
        return Ok(Delivery::Skipped);
    };

    let access_token = access_token(&config).await?;

    let response = client::post(format!(
        "https://fcm.googleapis.com/v1/projects/{project}/messages:send"
    ))
    .token(&access_token)
    .json(json!({
        "message": {
            "token": token,
            "notification": { "title": title, "body": body },
            "data": data,
            "android": { "priority": "high", "notification": { "sound": "default" } },
            "apns": { "payload": { "aps": { "sound": "default" } } },
        }
    }))
    .await?;

    if response.successful() {
        return Ok(Delivery::Sent);
    }

    if response.status() == 404 || response.text().contains("UNREGISTERED") {
        return Ok(Delivery::Unregistered);
    }

    Err(laravel::Error::msg(format!(
        "FCM rejected the message ({}): {}",
        response.status(),
        response.text()
    )))
}

async fn access_token(config: &Fcm) -> laravel::Result<String> {
    let config = config.clone();

    cache::remember("fcm:access_token", 50.minutes(), async move || {
        fetch_access_token(&config).await
    })
    .await
}

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    scope: &'a str,
    aud: &'a str,
    iat: i64,
    exp: i64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
}

async fn fetch_access_token(config: &Fcm) -> laravel::Result<String> {
    let email = config.client_email.as_deref().unwrap_or_default();
    let private_key = config.private_key.as_deref().unwrap_or_default().replace("\\n", "\n");

    let now = laravel::now().timestamp().as_second();
    let claims = Claims {
        iss: email,
        scope: SCOPE,
        aud: TOKEN_URL,
        iat: now,
        exp: now + 3600,
    };

    let key = EncodingKey::from_rsa_pem(private_key.as_bytes())?;
    let assertion = jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &key)?;

    let response = client::post(TOKEN_URL)
        .form([
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", assertion.as_str()),
        ])
        .await?;

    if !response.successful() {
        return Err(laravel::Error::msg(format!(
            "Google rejected the FCM service account: {}",
            response.text()
        )));
    }

    Ok(response.json::<TokenResponse>()?.access_token)
}
