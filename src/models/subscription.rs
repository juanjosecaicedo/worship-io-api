use laravel::model::{BelongsTo, HasMany, model};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PlanFeature {
    MaxGroups,
    MaxMembers,
    MaxSongs,
    GoogleCalendar,
    PushNotifications,
    RealTimeSync,
    PrioritySupport,
    CustomBranding,
    Analytics,
    ChatHistoryMonths,
}

#[model]
pub struct SubscriptionPlan {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub price: Decimal,
    pub currency: String,
    #[default]
    pub interval: String,
    #[default]
    pub trial_days: i32,
    #[default]
    pub is_active: bool,
    #[default]
    pub is_featured: bool,
    #[serde(skip)]
    pub stripe_price_id: Option<String>,
    #[serde(skip)]
    pub mercadopago_plan_id: Option<String>,
    #[serde(skip)]
    pub paypal_plan_id: Option<String>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[has_many]
    pub features: HasMany<SubscriptionPlanFeature>,
}

impl SubscriptionPlan {
    pub fn is_free(&self) -> bool {
        self.price.is_zero()
    }

    pub fn formatted_price(&self) -> String {
        if self.is_free() {
            return "Gratis".to_owned();
        }

        format!("${} {}", self.price.with_scale(2), self.currency)
    }

    /// The feature's raw value, once `features` is loaded...
    pub fn feature(&self, feature: PlanFeature) -> Option<&str> {
        self.features
            .iter()
            .find(|row| row.feature == feature)
            .map(|row| row.value.as_str())
    }

    pub fn has_feature(&self, feature: PlanFeature) -> bool {
        self.feature(feature) == Some("true")
    }

    /// `None` means unlimited...
    pub fn limit(&self, feature: PlanFeature) -> Option<u64> {
        match self.feature(feature) {
            Some("unlimited") => None,
            Some(value) => Some(value.parse().unwrap_or(0)),
            None => Some(0),
        }
    }
}

#[model]
pub struct SubscriptionPlanFeature {
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub subscription_plan_id: i64,
    pub feature: PlanFeature,
    pub value: String,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    Trialing,
    Active,
    PastDue,
    Cancelled,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PaymentGateway {
    Manual,
    Stripe,
    Mercadopago,
    Paypal,
}

#[model]
pub struct Subscription {
    pub id: i64,
    #[serde(skip)]
    pub user_id: i64,
    #[serde(skip)]
    pub subscription_plan_id: i64,
    pub status: SubscriptionStatus,
    pub trial_ends_at: Option<Timestamp>,
    pub current_period_start: Timestamp,
    pub current_period_end: Timestamp,
    pub cancelled_at: Option<Timestamp>,
    pub ends_at: Option<Timestamp>,
    #[default]
    pub payment_gateway: PaymentGateway,
    #[serde(skip)]
    pub stripe_subscription_id: Option<String>,
    #[serde(skip)]
    pub stripe_customer_id: Option<String>,
    #[serde(skip)]
    pub mercadopago_sub_id: Option<String>,
    #[serde(skip)]
    pub paypal_sub_id: Option<String>,
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to(foreign_key = "subscription_plan_id")]
    pub plan: BelongsTo<SubscriptionPlan>,
    #[has_many]
    pub groups: HasMany<SubscriptionGroup>,
    #[has_many]
    pub invoices: HasMany<SubscriptionInvoice>,
}

impl Subscription {
    pub const LIVE: [SubscriptionStatus; 2] = [SubscriptionStatus::Active, SubscriptionStatus::Trialing];

    pub fn is_active(&self) -> bool {
        Self::LIVE.contains(&self.status)
    }

    pub fn is_trialing(&self) -> bool {
        self.status == SubscriptionStatus::Trialing && self.trial_ends_at.is_some_and(|ends| ends.is_future())
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled_at.is_some()
    }

    pub async fn active_for(user_id: i64) -> laravel::Result<Option<Subscription>> {
        Subscription::query()
            .filter(Subscription::user_id.eq(user_id))
            .filter(Subscription::status.is_in(Self::LIVE))
            .order_by(Subscription::id.desc())
            .with((
                Subscription::plan.with(SubscriptionPlan::features),
                Subscription::groups,
            ))
            .first()
            .await
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceStatus {
    Paid,
    Pending,
    Failed,
    Refunded,
}

#[model]
pub struct SubscriptionInvoice {
    pub id: i64,
    #[serde(skip)]
    pub subscription_id: i64,
    #[serde(skip)]
    pub user_id: i64,
    pub amount: Decimal,
    pub currency: String,
    pub status: InvoiceStatus,
    pub gateway_invoice_id: Option<String>,
    pub gateway_payment_url: Option<String>,
    pub paid_at: Option<Timestamp>,
    pub due_at: Option<Timestamp>,
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub subscription: BelongsTo<Subscription>,
}

impl SubscriptionInvoice {
    pub fn formatted_amount(&self) -> String {
        format!("${} {}", self.amount.with_scale(2), self.currency)
    }
}

#[model]
pub struct SubscriptionGroup {
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub subscription_id: i64,
    #[serde(rename = "id")]
    pub group_id: i64,
    pub assigned_at: Timestamp,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub subscription: BelongsTo<Subscription>,
}
