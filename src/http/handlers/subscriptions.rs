use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::subscriptions;
use crate::http::json::{self, ApiResponse};
use crate::lang;
use crate::models::{PaymentGateway, Subscription, SubscriptionInvoice, SubscriptionPlan, User};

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

pub async fn plans() -> laravel::Result<ApiResponse> {
    let plans = SubscriptionPlan::query()
        .filter(SubscriptionPlan::is_active.eq(true))
        .with(SubscriptionPlan::features)
        .order_by(SubscriptionPlan::price)
        .get()
        .await?;

    Ok(json::data(plans.iter().map(plan_resource).collect::<Vec<_>>()))
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    let Some(subscription) = Subscription::active_for(user.id).await? else {
        return Ok((
            StatusCode::OK,
            Json(json!({ "message": lang::t("subscriptions.not_active"), "data": null })),
        ));
    };

    Ok(json::data(resource(&subscription)))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<Subscribe>,
) -> laravel::Result<ApiResponse> {
    let plan = active_plan(&input.plan_slug).await?;

    if let Some(current) = Subscription::active_for(user.id).await?
        && current.subscription_plan_id == plan.id
    {
        return Err(json::abort(409, "subscriptions.already_subscribed"));
    }

    let subscription = subscriptions::subscribe(&user, &plan, input.gateway.unwrap_or(PaymentGateway::Stripe)).await?;
    let subscription = Subscription::active_for(user.id).await?.unwrap_or(subscription);

    Ok(json::created("subscriptions.created_success", resource(&subscription)))
}

pub async fn change_plan(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<ChangePlan>,
) -> laravel::Result<ApiResponse> {
    let Some(subscription) = Subscription::active_for(user.id).await? else {
        return Err(json::abort(404, "subscriptions.not_active"));
    };

    let plan = active_plan(&input.plan_slug).await?;

    subscriptions::change_plan(subscription, &plan).await?;

    let subscription = Subscription::active_for(user.id).await?.or_abort(404)?;

    Ok(json::saved("subscriptions.updated_success", resource(&subscription)))
}

pub async fn cancel(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    let Some(subscription) = Subscription::active_for(user.id).await? else {
        return Err(json::abort(404, "subscriptions.not_active"));
    };

    if subscription.plan.is_free() {
        return Err(json::abort(422, "subscriptions.cannot_cancel_free"));
    }

    let subscription = subscriptions::cancel(subscription).await?;

    Ok(json::saved("subscriptions.canceled_success", resource(&subscription)))
}

pub async fn invoices(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    let invoices = SubscriptionInvoice::query()
        .filter(SubscriptionInvoice::user_id.eq(user.id))
        .order_by(SubscriptionInvoice::created_at.desc())
        .order_by(SubscriptionInvoice::id.desc())
        .paginate(10)
        .await?
        .map(|invoice| invoice_resource(&invoice));

    Ok(json::paginated(invoices))
}

pub async fn invoice(
    Authenticated(user): Authenticated<User>,
    subscription_invoice: SubscriptionInvoice,
) -> laravel::Result<ApiResponse> {
    laravel::abort_if(subscription_invoice.user_id != user.id, 404)?;

    Ok(json::data(invoice_resource(&subscription_invoice)))
}

async fn active_plan(slug: &str) -> laravel::Result<SubscriptionPlan> {
    SubscriptionPlan::query()
        .filter(SubscriptionPlan::slug.eq(slug) & SubscriptionPlan::is_active.eq(true))
        .with(SubscriptionPlan::features)
        .first_or_fail()
        .await
}

fn resource(subscription: &Subscription) -> Value {
    let mut data = serde_json::to_value(subscription).unwrap_or_default();

    data["is_active"] = json!(subscription.is_active());
    data["is_trialing"] = json!(subscription.is_trialing());
    data["is_cancelled"] = json!(subscription.is_cancelled());

    if let Some(plan) = subscription.plan.try_loaded() {
        data["plan"] = plan_resource(plan);
    }

    data
}

fn plan_resource(plan: &SubscriptionPlan) -> Value {
    let mut data = serde_json::to_value(plan).unwrap_or_default();

    data["price_formatted"] = json!(plan.formatted_price());

    if let Some(features) = plan.features.try_loaded() {
        let features: serde_json::Map<String, Value> = features
            .iter()
            .filter_map(|row| {
                let key = serde_json::to_value(row.feature).ok()?.as_str()?.to_owned();
                Some((key, Value::String(row.value.clone())))
            })
            .collect();

        data["features"] = Value::Object(features);
    }

    data
}

fn invoice_resource(invoice: &SubscriptionInvoice) -> Value {
    let mut data = serde_json::to_value(invoice).unwrap_or_default();
    data["amount_formatted"] = json!(invoice.formatted_amount());

    data
}
