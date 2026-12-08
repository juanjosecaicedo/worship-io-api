use serde_json::{Map, Value, json};

use crate::http::json_api::{self, ApiResult, PLANS};
use crate::models::SubscriptionPlan;

pub async fn index() -> ApiResult {
    let plans = SubscriptionPlan::query()
        .filter(SubscriptionPlan::is_active.eq(true))
        .with(SubscriptionPlan::features)
        .order_by(SubscriptionPlan::price)
        .get()
        .await?;

    json_api::collection(&PLANS, plans.iter().map(plan_attributes).collect::<Vec<_>>())
}

pub async fn show(subscription_plan: SubscriptionPlan) -> ApiResult {
    laravel::abort_unless(subscription_plan.is_active, 404)?;

    let mut plan = subscription_plan;
    plan.load(SubscriptionPlan::features).await?;

    json_api::resource(&PLANS, plan_attributes(&plan))
}

/// A plan with its formatted price and its features as a `{ feature: value }` map...
pub fn plan_attributes(plan: &SubscriptionPlan) -> Value {
    let mut data = serde_json::to_value(plan).unwrap_or_default();

    data["price_formatted"] = json!(plan.formatted_price());

    if let Some(features) = plan.features.try_loaded() {
        let features: Map<String, Value> = features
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
