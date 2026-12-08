use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::context;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

use crate::models::{PersonalAccessToken, User};

/// Authenticates the mobile app's `Authorization: Bearer {id}|{secret}` tokens...
#[singleton]
pub struct ApiTokens;

impl RequestGuard for ApiTokens {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(mut token) = find(request.bearer_token()).await? else {
            return Ok(None);
        };

        if token.expires_at.is_some_and(|expires| expires.is_past()) {
            return Ok(None);
        }

        let Some(user) = User::query()
            .filter(User::id.eq(token.user_id) & User::is_active.eq(true))
            .first()
            .await?
        else {
            return Ok(None);
        };

        if token
            .last_used_at
            .is_none_or(|used| used < laravel::now().minus(1.minute()).timestamp())
        {
            update!(token {
                last_used_at: laravel::now()
            })
            .quietly()
            .await?;
        }

        context::add_hidden("access_token_id", token.id);

        Ok(Some(user))
    }
}

/// The token behind the current request, if it came through `ApiTokens`...
pub fn current_token_id() -> Option<i64> {
    context::get_hidden::<i64>("access_token_id")
}

/// Issues a new token for the device, replacing any previous token with the same name...
pub async fn issue(user: &User, device: &str, lifetime_days: i64) -> laravel::Result<String> {
    PersonalAccessToken::query()
        .filter(PersonalAccessToken::user_id.eq(user.id))
        .filter(PersonalAccessToken::name.eq(device))
        .delete()
        .await?;

    let secret = laravel::str::random(40);
    let expires_at: Timestamp = laravel::now().plus(lifetime_days.days()).timestamp();

    let token = laravel::model::create!(PersonalAccessToken {
        user_id: user.id,
        name: device,
        token: hash(&secret),
        expires_at,
    })
    .await?;

    Ok(format!("{}|{secret}", token.id))
}

pub async fn revoke_all(user_id: i64) -> laravel::Result<u64> {
    PersonalAccessToken::query()
        .filter(PersonalAccessToken::user_id.eq(user_id))
        .delete()
        .await
}

async fn find(bearer: Option<&str>) -> laravel::Result<Option<PersonalAccessToken>> {
    let Some((id, secret)) = bearer.and_then(|value| value.split_once('|')) else {
        return Ok(None);
    };

    let Ok(id) = id.parse::<i64>() else {
        return Ok(None);
    };

    PersonalAccessToken::query()
        .filter(PersonalAccessToken::id.eq(id) & PersonalAccessToken::token.eq(hash(secret)))
        .first()
        .await
}

fn hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}
