//! Lets the app check a reset code before asking for the new password...

use laravel::prelude::*;

use super::password_resets::{CheckCode, verify};
use crate::http::json_api::{self, ApiResult};

pub async fn store(Valid(form): Valid<CheckCode>) -> ApiResult {
    verify(&form.email, &form.code).await?;

    json_api::message("auth.code_verified_success")
}
