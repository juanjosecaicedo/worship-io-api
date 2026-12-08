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
        .assert_header("content-type", "application/vnd.api+json")
        .assert_json_path("data.type", "users")
        .assert_json_path("data.attributes.email", "ana.gomez@example.com")
        .assert_json_path("data.attributes.username", "anagomez")
        .assert_json_missing_path("data.attributes.password");

    let token = response.json()["meta"]["token"].as_str().unwrap().to_owned();

    app.get("/api/v1/me")
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.attributes.name", "Ana Gómez")
        .assert_json_path("meta.preferences.appearance.language", "es");

    app.delete("/api/v1/auth/session").token(&token).await.assert_ok();

    app.get("/api/v1/me")
        .token(&token)
        .header("accept", "application/json")
        .await
        .assert_unauthorized()
        .assert_json_path("errors.0.status", "401");

    Ok(())
}

#[laravel::test]
async fn validation_errors_point_at_their_attribute(app: Application) -> laravel::Result<()> {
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
        .assert_header("content-type", "application/vnd.api+json")
        .assert_json_path("errors.0.status", "422")
        .assert_json_path("errors.0.source.pointer", "/data/attributes/email");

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
            .assert_json_path_where("meta.token", |token: String| token.contains('|'));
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
        .assert_json_path("errors.0.source.pointer", "/data/attributes/email");

    Ok(())
}

#[laravel::test]
async fn deactivated_users_cannot_log_in(app: Application) -> laravel::Result<()> {
    laravel::model::create!(User::factory().inactive() { email: "off@example.com", username: "off" }).await?;

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "off@example.com", "password": "password" }))
        .await
        .assert_forbidden()
        .assert_json_path("errors.0.status", "403");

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
        .assert_json_path("meta.message", "Login successful.");

    Ok(())
}

#[laravel::test]
async fn passwords_reset_with_the_emailed_code(app: Application) -> laravel::Result<()> {
    let mail = laravel::mail::fake();
    support::user("ana@example.com").await?;

    app.post("/api/v1/auth/password-resets")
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

    app.post("/api/v1/auth/password-resets/verification")
        .json(json!({ "email": "ana@example.com", "code": wrong }))
        .await
        .assert_unprocessable()
        .assert_json_path("errors.0.source.pointer", "/data/attributes/code");

    app.post("/api/v1/auth/password-resets/verification")
        .json(json!({ "email": "ana@example.com", "code": code }))
        .await
        .assert_ok();

    app.put("/api/v1/auth/password-resets")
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
    app.post("/api/v1/auth/password-resets")
        .json(json!({ "email": "nobody@example.com" }))
        .await
        .assert_ok();

    Ok(())
}
