//! The user's settings, as one `preferences` resource: saved values over the defaults...

use std::collections::BTreeMap;

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Field, RuleError, ValidationRule, invalid};
use serde::Deserialize;
use serde_json::json;

use crate::http::json_api::{self, ApiResult, PREFERENCES};
use crate::lang;
use crate::models::{User, UserPreference};

/// Every key of the map must be a preference the app knows...
pub struct KnownKeys;

impl ValidationRule for KnownKeys {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let unknown = field
            .value
            .and_then(|value| value.as_object())
            .is_some_and(|map| map.keys().any(|key| UserPreference::default_for(key).is_none()));

        if unknown {
            return Err(field.reject(lang::t("users.invalid_preference_key")));
        }

        Ok(())
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct Changes {
    #[validate(required, KnownKeys, each(required, max_length(255)))]
    pub preferences: BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct KeyParams {
    key: String,
}

pub async fn show(Authenticated(user): Authenticated<User>) -> ApiResult {
    resource(&user).await
}

/// Saves several preferences at once: `{ "preferences": { "theme": "dark" } }`...
pub async fn update(Authenticated(user): Authenticated<User>, Valid(input): Valid<Changes>) -> ApiResult {
    for (key, value) in &input.preferences {
        UserPreference::update_or_create(
            UserPreference::user_id.eq(user.id) & UserPreference::key.eq(key),
            create!(UserPreference { value, .. }),
        )
        .await?;
    }

    Ok(resource(&user).await?.message("users.preference_updated"))
}

/// Resets one preference to its default...
pub async fn destroy(Authenticated(user): Authenticated<User>, Params(params): Params<KeyParams>) -> ApiResult {
    if UserPreference::default_for(&params.key).is_none() {
        invalid!(key => lang::t("users.invalid_preference_key"));
    }

    UserPreference::query()
        .filter(UserPreference::user_id.eq(user.id) & UserPreference::key.eq(&params.key))
        .delete()
        .await?;

    Ok(resource(&user).await?.message("users.preference_reset"))
}

/// Resets every preference...
pub async fn destroy_all(Authenticated(user): Authenticated<User>) -> ApiResult {
    UserPreference::query()
        .filter(UserPreference::user_id.eq(user.id))
        .delete()
        .await?;

    Ok(resource(&user).await?.message("users.all_preferences_reset"))
}

async fn resource(user: &User) -> ApiResult {
    let saved = UserPreference::query()
        .filter(UserPreference::user_id.eq(user.id))
        .get()
        .await?;

    let mut attributes = UserPreference::resolve(&saved);
    attributes["id"] = json!(user.id);

    Ok(json_api::resource(&PREFERENCES, attributes)?.meta("defaults", UserPreference::defaults()))
}
