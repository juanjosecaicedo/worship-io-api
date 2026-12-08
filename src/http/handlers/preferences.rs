use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Field, RuleError, ValidationRule, invalid};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::http::json::{self, ApiResponse};
use crate::lang;
use crate::models::{User, UserPreference};

/// A key the app knows how to show...
pub struct KnownKey;

impl ValidationRule for KnownKey {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(key) if UserPreference::default_for(key).is_some() => Ok(()),
            _ => Err(field.reject(lang::t("users.invalid_preference_key"))),
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct PreferenceInput {
    #[validate(required, KnownKey)]
    pub key: String,
    #[validate(required, max_length(255))]
    pub value: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BulkPreferences {
    #[validate(required, max_items(50))]
    pub preferences: Vec<PreferenceInput>,
}

#[derive(Deserialize)]
pub struct KeyParams {
    key: String,
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    user.load(User::preferences).await?;

    Ok(json::data(UserPreference::resolve(&user.preferences)))
}

pub async fn defaults() -> ApiResponse {
    json::data(UserPreference::defaults())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<PreferenceInput>,
) -> laravel::Result<ApiResponse> {
    let preference = save(&user, &input).await?;

    Ok(json::saved(
        "users.preference_updated",
        json!({ "key": preference.key, "value": preference.value }),
    ))
}

pub async fn bulk_update(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<BulkPreferences>,
) -> laravel::Result<ApiResponse> {
    let mut updated = Map::new();

    for item in &input.preferences {
        let preference = save(&user, item).await?;
        updated.insert(preference.key, Value::String(preference.value));
    }

    let message = lang::t_with(
        "users.bulk_preferences_updated",
        &[("count", &updated.len().to_string())],
    );

    Ok((StatusCode::OK, Json(json!({ "message": message, "data": updated }))))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<KeyParams>,
) -> laravel::Result<ApiResponse> {
    let Some(default) = UserPreference::default_for(&params.key) else {
        invalid!(key => lang::t("users.invalid_preference_key"));
    };

    UserPreference::query()
        .filter(UserPreference::user_id.eq(user.id) & UserPreference::key.eq(&params.key))
        .delete()
        .await?;

    Ok(json::saved(
        "users.preference_reset",
        json!({ "key": params.key, "value": default }),
    ))
}

pub async fn reset(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    UserPreference::query()
        .filter(UserPreference::user_id.eq(user.id))
        .delete()
        .await?;

    Ok(json::saved("users.all_preferences_reset", UserPreference::defaults()))
}

async fn save(user: &User, input: &PreferenceInput) -> laravel::Result<UserPreference> {
    UserPreference::update_or_create(
        UserPreference::user_id.eq(user.id) & UserPreference::key.eq(&input.key),
        create!(UserPreference {
            value: &input.value,
            ..
        }),
    )
    .await
}
