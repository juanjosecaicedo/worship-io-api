use laravel::db;
use laravel::model::{create, update};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::models::{
    InvoiceStatus, PaymentGateway, PlanFeature, Subscription, SubscriptionGroup, SubscriptionInvoice, SubscriptionPlan,
    SubscriptionStatus, User,
};

/// Starts a subscription to the plan, cancelling whatever the user had before...
pub async fn subscribe(user: &User, plan: &SubscriptionPlan, gateway: PaymentGateway) -> laravel::Result<Subscription> {
    let now = laravel::now();
    let has_trial = !plan.is_free() && plan.trial_days > 0;

    let subscription = db::transaction(async |_| {
        cancel_live(user.id).await?;

        let status = if has_trial {
            SubscriptionStatus::Trialing
        } else {
            SubscriptionStatus::Active
        };
        let trial_ends_at: Option<Timestamp> =
            has_trial.then(|| now.plus(i64::from(plan.trial_days).days()).timestamp());

        create!(Subscription {
            user_id: user.id,
            subscription_plan_id: plan.id,
            status,
            trial_ends_at,
            current_period_start: now.timestamp(),
            current_period_end: now.plus(1.month()).timestamp(),
            payment_gateway: if plan.is_free() {
                PaymentGateway::Manual
            } else {
                gateway
            },
        })
        .await
    })
    .await?;

    Ok(subscription)
}

pub async fn change_plan(mut subscription: Subscription, plan: &SubscriptionPlan) -> laravel::Result<()> {
    let now = laravel::now();

    update!(subscription {
        subscription_plan_id: plan.id,
        status: SubscriptionStatus::Active,
        current_period_start: now.timestamp(),
        current_period_end: now.plus(1.month()).timestamp(),
        cancelled_at: None::<Timestamp>,
        ends_at: None::<Timestamp>,
    })
    .await?;

    enforce_group_limit(&subscription, plan).await
}

/// Cancels at the end of the paid period, so the user keeps access until then...
pub async fn cancel(mut subscription: Subscription) -> laravel::Result<Subscription> {
    let ends_at = subscription.current_period_end;

    update!(subscription {
        status: SubscriptionStatus::Cancelled,
        cancelled_at: laravel::now(),
        ends_at,
    })
    .await?;

    Ok(subscription)
}

/// Covers a group with the subscription when the plan has room for it...
pub async fn assign_group(
    subscription: &Subscription,
    plan: &SubscriptionPlan,
    group_id: i64,
) -> laravel::Result<bool> {
    let covered = SubscriptionGroup::query()
        .filter(SubscriptionGroup::subscription_id.eq(subscription.id))
        .count()
        .await?;

    if plan.limit(PlanFeature::MaxGroups).is_some_and(|limit| covered >= limit) {
        return Ok(false);
    }

    SubscriptionGroup::first_or_create(
        SubscriptionGroup::subscription_id.eq(subscription.id) & SubscriptionGroup::group_id.eq(group_id),
        create!(SubscriptionGroup {
            assigned_at: laravel::now(),
            ..
        }),
    )
    .await?;

    Ok(true)
}

/// Stripe's `invoice.paid`: records the invoice and starts a new period...
pub async fn invoice_paid(
    gateway_subscription_id: &str,
    gateway_invoice_id: &str,
    amount_in_cents: i64,
    currency: &str,
) -> laravel::Result<()> {
    let Some(mut subscription) = by_stripe_id(gateway_subscription_id).await? else {
        return Ok(());
    };

    let already_recorded = SubscriptionInvoice::query()
        .filter(SubscriptionInvoice::gateway_invoice_id.eq(gateway_invoice_id))
        .exists()
        .await?;

    if already_recorded {
        return Ok(());
    }

    let now = laravel::now();

    db::transaction(async |_| {
        create!(SubscriptionInvoice {
            subscription_id: subscription.id,
            user_id: subscription.user_id,
            amount: (Decimal::from(amount_in_cents as isize) / Decimal::from(100isize)).with_scale(2),
            currency: currency.to_uppercase(),
            status: InvoiceStatus::Paid,
            gateway_invoice_id,
            paid_at: now.timestamp(),
        })
        .await?;

        update!(subscription {
            status: SubscriptionStatus::Active,
            current_period_start: now.timestamp(),
            current_period_end: now.plus(1.month()).timestamp(),
        })
        .await?;

        Ok(())
    })
    .await
}

pub async fn payment_failed(gateway_subscription_id: &str) -> laravel::Result<()> {
    if let Some(mut subscription) = by_stripe_id(gateway_subscription_id).await? {
        update!(subscription {
            status: SubscriptionStatus::PastDue
        })
        .await?;
    }

    Ok(())
}

pub async fn expired(gateway_subscription_id: &str) -> laravel::Result<()> {
    if let Some(mut subscription) = by_stripe_id(gateway_subscription_id).await? {
        update!(subscription {
            status: SubscriptionStatus::Expired,
            ends_at: laravel::now()
        })
        .await?;
    }

    Ok(())
}

async fn by_stripe_id(id: &str) -> laravel::Result<Option<Subscription>> {
    Subscription::first_where(Subscription::stripe_subscription_id.eq(id)).await
}

async fn cancel_live(user_id: i64) -> laravel::Result<()> {
    update!(Subscription::query()
        .filter(Subscription::user_id.eq(user_id))
        .filter(Subscription::status.is_in(Subscription::LIVE))
    {
        status: SubscriptionStatus::Cancelled,
        cancelled_at: laravel::now(),
        ends_at: laravel::now(),
    })
    .await?;

    Ok(())
}

/// Drops the most recently covered groups when a smaller plan has room for fewer...
async fn enforce_group_limit(subscription: &Subscription, plan: &SubscriptionPlan) -> laravel::Result<()> {
    let mut plan = plan.clone();
    plan.load(SubscriptionPlan::features).await?;

    let Some(limit) = plan.limit(PlanFeature::MaxGroups) else {
        return Ok(());
    };

    let overflow = SubscriptionGroup::query()
        .filter(SubscriptionGroup::subscription_id.eq(subscription.id))
        .order_by(SubscriptionGroup::assigned_at.desc())
        .order_by(SubscriptionGroup::id.desc())
        .pluck(SubscriptionGroup::id)
        .await?;

    let keep = usize::try_from(limit).unwrap_or(usize::MAX);

    if overflow.len() > keep {
        let remove: Vec<i64> = overflow[..overflow.len() - keep].to_vec();

        SubscriptionGroup::query()
            .filter(SubscriptionGroup::id.is_in(remove))
            .delete()
            .await?;
    }

    Ok(())
}
