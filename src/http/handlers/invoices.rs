use laravel::auth::Authenticated;
use serde_json::{Value, json};

use crate::http::json_api::{self, ApiResult, INVOICES};
use crate::models::{SubscriptionInvoice, User};

pub async fn index(Authenticated(user): Authenticated<User>) -> ApiResult {
    let invoices = SubscriptionInvoice::query()
        .filter(SubscriptionInvoice::user_id.eq(user.id))
        .order_by(SubscriptionInvoice::created_at.desc())
        .order_by(SubscriptionInvoice::id.desc())
        .paginate(10)
        .await?
        .map(|invoice| attributes(&invoice));

    json_api::page(&INVOICES, invoices)
}

pub async fn show(Authenticated(user): Authenticated<User>, subscription_invoice: SubscriptionInvoice) -> ApiResult {
    laravel::abort_if(subscription_invoice.user_id != user.id, 404)?;

    json_api::resource(&INVOICES, attributes(&subscription_invoice))
}

fn attributes(invoice: &SubscriptionInvoice) -> Value {
    let mut data = serde_json::to_value(invoice).unwrap_or_default();
    data["amount_formatted"] = json!(invoice.formatted_amount());

    data
}
