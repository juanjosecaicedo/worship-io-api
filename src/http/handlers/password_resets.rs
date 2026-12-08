//! Password resets by a 6-digit code emailed to the user, for the mobile app...

use laravel::db::{self, col, values};
use laravel::hash::{self, Password};
use laravel::mail::{self, Mailable, Message};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::http::guards;
use crate::http::json::{self, ApiResponse};
use crate::lang;
use crate::models::User;

const TABLE: &str = "password_reset_codes";
const MAX_ATTEMPTS: i16 = 5;

#[laravel::input]
#[validate(anyone)]
pub struct RequestCode {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct CheckCode {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, digits(6))]
    code: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, digits(6))]
    code: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

#[derive(db::FromRow)]
struct ResetCode {
    code: String,
    attempts: i16,
    created_at: Timestamp,
}

/// Emails a reset code. Answers the same whether or not the account exists...
pub async fn store(Valid(form): Valid<RequestCode>) -> laravel::Result<ApiResponse> {
    let user = User::first_where(User::email.eq(&form.email) & User::is_active.eq(true)).await?;

    if user.is_some() {
        let code = format!("{:06}", laravel::str::uuid().as_u128() % 1_000_000);

        db::table(TABLE).filter(col("email").eq(&form.email)).delete().await?;
        db::table(TABLE)
            .insert(values! {
                email: &form.email,
                code: digest(&code),
                attempts: 0,
                created_at: laravel::now().timestamp(),
            })
            .await?;

        mail::to(form.email.as_str()).queue(ResetCodeMail { code }).await?;
    }

    Ok(json::message("auth.password_reset_code_sent"))
}

pub async fn check(Valid(form): Valid<CheckCode>) -> laravel::Result<ApiResponse> {
    verify(&form.email, &form.code).await?;

    Ok(json::message("auth.code_verified_success"))
}

pub async fn update(Valid(form): Valid<ResetPassword>) -> laravel::Result<ApiResponse> {
    verify(&form.email, &form.code).await?;

    let Some(mut user) = User::first_where(User::email.eq(&form.email)).await? else {
        invalid!(code => lang::t("auth.invalid_reset_code"));
    };

    update!(user {
        password: hash::make(&form.password).await?,
        has_password: true,
    })
    .await?;

    guards::revoke_all(user.id).await?;
    db::table(TABLE).filter(col("email").eq(&form.email)).delete().await?;

    Ok(json::message("auth.password_reset_success"))
}

/// Checks the code, counting failures so it can't be guessed...
async fn verify(email: &str, code: &str) -> laravel::Result<()> {
    let record: Option<ResetCode> = db::table(TABLE).filter(col("email").eq(email)).first().await?;

    let Some(record) = record else {
        invalid!(code => lang::t("auth.invalid_reset_code"));
    };

    let expired = record.created_at < laravel::now().minus(60.minutes()).timestamp();

    if expired || record.attempts >= MAX_ATTEMPTS {
        db::table(TABLE).filter(col("email").eq(email)).delete().await?;
        invalid!(code => lang::t("auth.invalid_reset_code"));
    }

    if record.code != digest(code) {
        db::table(TABLE)
            .filter(col("email").eq(email))
            .increment("attempts", 1)
            .await?;
        invalid!(code => lang::t("auth.invalid_reset_code"));
    }

    Ok(())
}

fn digest(code: &str) -> String {
    hex::encode(Sha256::digest(code.as_bytes()))
}

#[derive(Serialize, Deserialize)]
pub struct ResetCodeMail {
    pub code: String,
}

impl Mailable for ResetCodeMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new()
            .subject(lang::t("auth.password_reset_subject"))
            .text(lang::t_with("auth.password_reset_body", &[("code", &self.code)])))
    }
}
