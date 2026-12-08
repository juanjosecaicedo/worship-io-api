use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;

use crate::http::json_api::{self, ApiResult, VOCAL_PROFILES};
use crate::models::{MusicalKey, User, UserVocalProfile, VoiceType};

#[laravel::input]
#[validate(authenticated)]
pub struct VocalProfileInput {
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

pub async fn update(Authenticated(user): Authenticated<User>, Valid(input): Valid<VocalProfileInput>) -> ApiResult {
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

    Ok(json_api::resource(&VOCAL_PROFILES, profile)?.message("users.vocal_profile_updated"))
}
