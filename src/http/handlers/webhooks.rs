//! Payment gateways tell us about renewals, failed charges, and cancellations here...

use hmac::{Hmac, KeyInit, Mac};
use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;
use sha2::Sha256;

use crate::actions::subscriptions;
use crate::config::services::Payments;

/// How far a Stripe signature's timestamp may drift, to stop replayed events...
const TOLERANCE_SECONDS: i64 = 300;

pub async fn stripe(payments: Section<Payments>, request: Request) -> laravel::Result<&'static str> {
    let payload = request.content().or_abort(400)?;
    let signature = request.header("stripe-signature").or_abort(400)?;

    let Some(secret) = payments.stripe_webhook_secret.as_deref() else {
        tracing::error!("STRIPE_WEBHOOK_SECRET is not set; rejecting the webhook");
        laravel::abort!(503);
    };

    if !verify_stripe(payload, signature, secret) {
        laravel::abort!(400, "Invalid signature.");
    }

    let event: Value = serde_json::from_slice(payload)?;
    let object = &event["data"]["object"];
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();

    match event["type"].as_str().unwrap_or_default() {
        "invoice.paid" => {
            subscriptions::invoice_paid(
                &text(&object["subscription"]),
                &text(&object["id"]),
                object["amount_paid"].as_i64().unwrap_or(0),
                &text(&object["currency"]),
            )
            .await?;
        }
        "invoice.payment_failed" => subscriptions::payment_failed(&text(&object["subscription"])).await?,
        "customer.subscription.deleted" => subscriptions::expired(&text(&object["id"])).await?,
        other => tracing::debug!(event = other, "Ignoring Stripe event"),
    }

    Ok("OK")
}

/// MercadoPago and PayPal aren't wired to a payment flow yet, so their notifications are acknowledged and logged...
pub async fn mercadopago(request: Request) -> &'static str {
    let body = request.content().map(|body| String::from_utf8_lossy(body).into_owned());

    tracing::info!(body, "MercadoPago notification received");

    "OK"
}

pub async fn paypal(request: Request) -> &'static str {
    let event_type = request
        .content()
        .and_then(|body| serde_json::from_slice::<Value>(body).ok())
        .and_then(|body| body["event_type"].as_str().map(str::to_owned));

    tracing::info!(event = event_type, "PayPal notification received");

    "OK"
}

/// Checks `Stripe-Signature: t=..,v1=..` against our webhook secret...
fn verify_stripe(payload: &[u8], header: &str, secret: &str) -> bool {
    let mut timestamp = None;
    let mut signatures = Vec::new();

    for part in header.split(',') {
        match part.split_once('=') {
            Some(("t", value)) => timestamp = value.parse::<i64>().ok(),
            Some(("v1", value)) => signatures.push(value),
            _ => {}
        }
    }

    let Some(timestamp) = timestamp else {
        return false;
    };

    if (laravel::now().timestamp().as_second() - timestamp).abs() > TOLERANCE_SECONDS {
        return false;
    }

    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };

    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(payload);

    let expected = mac.finalize().into_bytes();

    signatures
        .iter()
        .filter_map(|signature| hex::decode(signature).ok())
        .any(|signature| subtle::ConstantTimeEq::ct_eq(signature.as_slice(), expected.as_slice()).into())
}
