//! The signed-in user's subscription, as a single resource...

use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use super::plans::plan_attributes;
use crate::actions::subscriptions;
use crate::http::json_api::{self, ApiResult, SUBSCRIPTIONS};
use crate::models::{PaymentGateway, Subscription, SubscriptionPlan, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Subscribe {
    #[validate(required, exists(SubscriptionPlan::slug, filter = SubscriptionPlan::is_active.eq(true)))]
    pub plan_slug: String,
    pub gateway: Option<PaymentGateway>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangePlan {
    #[validate(required, exists(SubscriptionPlan::slug, filter = SubscriptionPlan::is_active.eq(true)))]
    pub plan_slug: String,
}

/// The live subscription, or `null` data when the user has none...
pub async fn show(Authenticated(user): Authenticated<User>) -> ApiResult {
    match Subscription::active_for(user.id).await? {
        Some(subscription) => json_api::resource(&SUBSCRIPTIONS, attributes(&subscription)),
        None => Ok(json_api::resource(&SUBSCRIPTIONS, Value::Null)?.message("subscriptions.not_active")),
    }
}

pub async fn store(Authenticated(user): Authenticated<User>, Valid(input): Valid<Subscribe>) -> ApiResult {
    let plan = active_plan(&input.plan_slug).await?;

    if let Some(current) = Subscription::active_for(user.id).await?
        && current.subscription_plan_id == plan.id
    {
        return Err(json_api::abort(409, "subscriptions.already_subscribed"));
    }

    subscriptions::subscribe(&user, &plan, input.gateway.unwrap_or(PaymentGateway::Stripe)).await?;

    let subscription = Subscription::active_for(user.id).await?.or_abort(500)?;

    Ok(json_api::resource(&SUBSCRIPTIONS, attributes(&subscription))?
        .created()
        .message("subscriptions.created_success"))
}

/// Moves the subscription to another plan...
pub async fn update(Authenticated(user): Authenticated<User>, Valid(input): Valid<ChangePlan>) -> ApiResult {
    let subscription = live(&user).await?;
    let plan = active_plan(&input.plan_slug).await?;

    subscriptions::change_plan(subscription, &plan).await?;

    let subscription = live(&user).await?;

    Ok(json_api::resource(&SUBSCRIPTIONS, attributes(&subscription))?.message("subscriptions.updated_success"))
}

/// Cancels at the end of the paid period...
pub async fn destroy(Authenticated(user): Authenticated<User>) -> ApiResult {
    let subscription = live(&user).await?;

    if subscription.plan.is_free() {
        return Err(json_api::abort(422, "subscriptions.cannot_cancel_free"));
    }

    let subscription = subscriptions::cancel(subscription).await?;

    Ok(json_api::resource(&SUBSCRIPTIONS, attributes(&subscription))?.message("subscriptions.canceled_success"))
}

async fn live(user: &User) -> laravel::Result<Subscription> {
    Subscription::active_for(user.id)
        .await?
        .ok_or_else(|| json_api::abort(404, "subscriptions.not_active"))
}

async fn active_plan(slug: &str) -> laravel::Result<SubscriptionPlan> {
    SubscriptionPlan::query()
        .filter(SubscriptionPlan::slug.eq(slug) & SubscriptionPlan::is_active.eq(true))
        .with(SubscriptionPlan::features)
        .first_or_fail()
        .await
}

fn attributes(subscription: &Subscription) -> Value {
    let mut data = serde_json::to_value(subscription).unwrap_or_default();

    data["is_active"] = json!(subscription.is_active());
    data["is_trialing"] = json!(subscription.is_trialing());
    data["is_cancelled"] = json!(subscription.is_cancelled());

    if let Some(plan) = subscription.plan.try_loaded() {
        data["plan"] = plan_attributes(plan);
    }

    data
}
