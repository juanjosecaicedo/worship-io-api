mod support;

use app::models::{Subscription, SubscriptionInvoice, SubscriptionStatus};
use hmac::{Hmac, KeyInit, Mac};
use laravel::model::update;
use laravel::testing::prelude::*;
use sha2::Sha256;

#[laravel::test]
async fn users_subscribe_change_plan_and_cancel(app: Application) -> laravel::Result<()> {
    app.seed(app::seeders::plans).await;
    let ana = support::user("ana@example.com").await?;

    app.get("/api/v1/plans")
        .await
        .assert_ok()
        .assert_json_count_at("data", 3)
        .assert_json_path("data.0.type", "subscription-plans")
        .assert_json_path("data.0.attributes.slug", "free")
        .assert_json_path("data.0.attributes.price_formatted", "Gratis")
        .assert_json_path("data.1.attributes.features.max_groups", "3");

    app.get("/api/v1/plans/church")
        .await
        .assert_ok()
        .assert_json_path("data.attributes.name", "Iglesia");

    app.post("/api/v1/me/subscription")
        .acting_as(&ana)
        .json(json!({ "plan_slug": "ministry" }))
        .await
        .assert_created()
        .assert_json_path("data.type", "subscriptions")
        .assert_json_path("data.attributes.status", "trialing")
        .assert_json_path("data.attributes.is_trialing", true)
        .assert_json_path("data.relationships.plan.data.type", "subscription-plans");

    app.post("/api/v1/me/subscription")
        .acting_as(&ana)
        .json(json!({ "plan_slug": "ministry" }))
        .await
        .assert_status(409);

    app.patch("/api/v1/me/subscription")
        .acting_as(&ana)
        .json(json!({ "plan_slug": "church" }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.status", "active");

    app.delete("/api/v1/me/subscription")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.attributes.status", "cancelled")
        .assert_json_path("data.attributes.is_cancelled", true);

    app.get("/api/v1/me/subscription")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data", serde_json::Value::Null);

    Ok(())
}

#[laravel::test]
async fn stripe_webhooks_need_a_valid_signature(app: Application) -> laravel::Result<()> {
    app.seed(app::seeders::plans).await;
    let ana = support::user("ana@example.com").await?;

    app.post("/api/v1/me/subscription")
        .acting_as(&ana)
        .json(json!({ "plan_slug": "ministry" }))
        .await
        .assert_created();

    let mut subscription = Subscription::query().first().await?.unwrap();
    update!(subscription {
        stripe_subscription_id: "sub_123"
    })
    .await?;

    let payload = json!({
        "type": "invoice.paid",
        "data": { "object": { "id": "in_1", "subscription": "sub_123", "amount_paid": 999, "currency": "usd" } },
    })
    .to_string();

    app.post("/api/v1/webhooks/stripe")
        .header("content-type", "application/json")
        .header("stripe-signature", "t=1,v1=deadbeef")
        .body(payload.clone())
        .await
        .assert_status(400);

    let timestamp = laravel::now().timestamp().as_second();
    let mut mac = Hmac::<Sha256>::new_from_slice(b"whsec_test").unwrap();
    mac.update(format!("{timestamp}.{payload}").as_bytes());
    let signature = hex::encode(mac.finalize().into_bytes());

    for _ in 0..2 {
        app.post("/api/v1/webhooks/stripe")
            .header("content-type", "application/json")
            .header("stripe-signature", format!("t={timestamp},v1={signature}"))
            .body(payload.clone())
            .await
            .assert_ok();
    }

    subscription.refresh().await?;
    assert_eq!(subscription.status, SubscriptionStatus::Active);

    let invoices = SubscriptionInvoice::query().get().await?;
    assert_eq!(invoices.len(), 1, "a replayed webhook records the invoice once");

    app.get("/api/v1/me/invoices")
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.0.type", "invoices")
        .assert_json_path("data.0.attributes.amount_formatted", "$9.99 USD");

    app.get(format!("/api/v1/me/invoices/{}", invoices[0].id))
        .acting_as(&ana)
        .await
        .assert_ok();

    Ok(())
}
