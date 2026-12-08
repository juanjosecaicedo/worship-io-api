//! The signed-in user's own account: profile, vocal profile, push device, and deactivation...

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, Sometimes, ValidatesRequest};

use crate::http::guards;
use crate::http::json::{self, ApiResponse};
use crate::models::{MusicalKey, User, UserVocalProfile, VoiceType};

#[laravel::input(fills = User)]
pub struct EditProfile {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(20))]
    pub phone: Sometimes<Option<String>>,
    #[transform(lowercase)]
    #[validate(required, max_length(100), alpha_dash)]
    pub username: Sometimes<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(150))]
    pub email: Sometimes<String>,
    pub avatar: Sometimes<Option<String>>,
}

impl ValidatesRequest for EditProfile {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        request.authenticated().await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let user: User = request.user().await?.or_abort(401)?;

        Ok(rules
            .field("email", [Rule::unique(User::email).ignore(user.id)])
            .field("username", [Rule::unique(User::username).ignore(user.id)]))
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditVocalProfile {
    pub voice_type: Option<VoiceType>,
    pub comfortable_key: Option<MusicalKey>,
    #[validate(max_length(5))]
    pub range_min: Option<String>,
    #[validate(max_length(5))]
    pub range_max: Option<String>,
    #[serde(default)]
    pub can_lead: bool,
    #[serde(default)]
    pub can_harmony: bool,
    #[validate(max_length(1000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Device {
    pub fcm_token: Option<String>,
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<EditProfile>,
) -> laravel::Result<ApiResponse> {
    update!(user { ..input }).await?;

    Ok(json::saved("users.profile_updated", user))
}

pub async fn update_vocal_profile(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<EditVocalProfile>,
) -> laravel::Result<ApiResponse> {
    let profile = UserVocalProfile::update_or_create(
        UserVocalProfile::user_id.eq(user.id),
        create!(UserVocalProfile {
            voice_type: input.voice_type,
            comfortable_key: input.comfortable_key,
            range_min: input.range_min,
            range_max: input.range_max,
            can_lead: input.can_lead,
            can_harmony: input.can_harmony,
            notes: input.notes,
            ..
        }),
    )
    .await?;

    Ok(json::saved("users.vocal_profile_updated", profile))
}

/// Registers (or clears, on logout) the device that receives push notifications...
pub async fn update_device(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<Device>,
) -> laravel::Result<ApiResponse> {
    update!(user {
        fcm_token: input.fcm_token
    })
    .await?;

    Ok(json::message("users.device_updated"))
}

/// Deactivates the account and signs it out everywhere...
pub async fn destroy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    update!(user {
        is_active: false,
        fcm_token: None::<String>
    })
    .await?;

    guards::revoke_all(user.id).await?;

    Ok(json::message("users.account_deactivated"))
}
