mod support;

use app::models::{PersonalAccessToken, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn users_register_and_use_their_token(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/api/v1/auth/register")
        .json(json!({
            "name": "Ana Gómez",
            "email": "Ana.Gomez@Example.com",
            "password": "secreto123",
            "password_confirmation": "secreto123",
        }))
        .await;

    response
        .assert_created()
        .assert_json_path("data.email", "ana.gomez@example.com")
        .assert_json_path("data.username", "anagomez")
        .assert_json_missing_path("data.password");

    let token = response.json()["token"].as_str().unwrap().to_owned();

    app.get("/api/v1/auth/me")
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.name", "Ana Gómez")
        .assert_json_path("data.preferences.appearance.language", "es");

    app.post("/api/v1/auth/logout").token(&token).await.assert_ok();

    app.get("/api/v1/auth/me")
        .token(&token)
        .header("accept", "application/json")
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn registration_rejects_a_taken_email(app: Application) -> laravel::Result<()> {
    support::user("ana@example.com").await?;

    app.post("/api/v1/auth/register")
        .json(json!({
            "name": "Ana",
            "email": "ana@example.com",
            "password": "secreto123",
            "password_confirmation": "secreto123",
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);

    Ok(())
}

#[laravel::test]
async fn login_issues_one_token_per_device(app: Application) -> laravel::Result<()> {
    let user = support::user("ana@example.com").await?;

    for _ in 0..2 {
        app.post("/api/v1/auth/login")
            .json(json!({ "email": "ana@example.com", "password": "password", "device_name": "pixel" }))
            .await
            .assert_ok()
            .assert_json_path_where("token", |token: String| token.contains('|'));
    }

    let tokens = PersonalAccessToken::query()
        .filter(PersonalAccessToken::user_id.eq(user.id))
        .count()
        .await?;
    assert_eq!(tokens, 1);

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "ana@example.com", "password": "wrong-password" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);

    Ok(())
}

#[laravel::test]
async fn deactivated_users_cannot_log_in(app: Application) -> laravel::Result<()> {
    laravel::model::create!(User::factory().inactive() { email: "off@example.com", username: "off" }).await?;

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "off@example.com", "password": "password" }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn messages_follow_the_accept_language_header(app: Application) -> laravel::Result<()> {
    support::user("ana@example.com").await?;

    app.post("/api/v1/auth/login")
        .header("accept-language", "en-US,en;q=0.9")
        .json(json!({ "email": "ana@example.com", "password": "password" }))
        .await
        .assert_ok()
        .assert_json_path("message", "Login successful.");

    Ok(())
}

#[laravel::test]
async fn passwords_reset_with_the_emailed_code(app: Application) -> laravel::Result<()> {
    let mail = laravel::mail::fake();
    support::user("ana@example.com").await?;

    app.post("/api/v1/auth/forgot-password")
        .json(json!({ "email": "ana@example.com" }))
        .await
        .assert_ok();

    let queued = mail.queued::<app::http::handlers::password_resets::ResetCodeMail>();
    let code = queued
        .first()
        .expect("a reset code was emailed")
        .mailable()
        .code
        .clone();

    let wrong = if code == "000000" { "111111" } else { "000000" };

    app.post("/api/v1/auth/verify-code")
        .json(json!({ "email": "ana@example.com", "code": wrong }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["code"]);

    app.post("/api/v1/auth/verify-code")
        .json(json!({ "email": "ana@example.com", "code": code }))
        .await
        .assert_ok();

    app.post("/api/v1/auth/reset-password")
        .json(json!({
            "email": "ana@example.com",
            "code": code,
            "password": "nuevaClave9",
            "password_confirmation": "nuevaClave9",
        }))
        .await
        .assert_ok();

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "ana@example.com", "password": "nuevaClave9" }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn unknown_emails_get_the_same_answer(app: Application) -> laravel::Result<()> {
    app.post("/api/v1/auth/forgot-password")
        .json(json!({ "email": "nobody@example.com" }))
        .await
        .assert_ok();

    Ok(())
}
