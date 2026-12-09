use laravel::db::seeder;
use laravel::model::create;
use laravel::numeric::Decimal;

use crate::models::{PlanFeature, SubscriptionPlan, SubscriptionPlanFeature, User};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    plans().await?;

    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
        username: "test",
    })
    .await?;

    Ok(())
}

/// A plan's name, slug, monthly price, trial days, and what it includes...
type PlanSpec = (
    &'static str,
    &'static str,
    &'static str,
    i32,
    &'static [(PlanFeature, &'static str)],
);

/// The plans the app offers, with what each one includes...
#[seeder(without_events)]
pub async fn plans() -> laravel::Result<()> {
    use PlanFeature::*;

    let catalog: [PlanSpec; 3] = [
        (
            "Gratis",
            "free",
            "0",
            0,
            &[
                (MaxGroups, "1"),
                (MaxMembers, "10"),
                (MaxSongs, "50"),
                (PushNotifications, "true"),
                (ChatHistoryMonths, "12"),
            ],
        ),
        (
            "Ministerio",
            "ministry",
            "9.99",
            14,
            &[
                (MaxGroups, "3"),
                (MaxMembers, "50"),
                (MaxSongs, "unlimited"),
                (PushNotifications, "true"),
                (GoogleCalendar, "true"),
                (RealTimeSync, "true"),
                (ChatHistoryMonths, "unlimited"),
            ],
        ),
        (
            "Iglesia",
            "church",
            "24.99",
            14,
            &[
                (MaxGroups, "unlimited"),
                (MaxMembers, "unlimited"),
                (MaxSongs, "unlimited"),
                (PushNotifications, "true"),
                (GoogleCalendar, "true"),
                (RealTimeSync, "true"),
                (PrioritySupport, "true"),
                (CustomBranding, "true"),
                (Analytics, "true"),
                (ChatHistoryMonths, "unlimited"),
            ],
        ),
    ];

    for (name, slug, price, trial_days, features) in catalog {
        let price: Decimal = price.parse()?;

        let plan = SubscriptionPlan::update_or_create(
            SubscriptionPlan::slug.eq(slug),
            create!(SubscriptionPlan {
                name,
                price,
                currency: "USD",
                trial_days,
                is_featured: slug == "ministry",
                ..
            }),
        )
        .await?;

        for (feature, value) in features {
            SubscriptionPlanFeature::update_or_create(
                SubscriptionPlanFeature::subscription_plan_id.eq(plan.id)
                    & SubscriptionPlanFeature::feature.eq(*feature),
                create!(SubscriptionPlanFeature { value: *value, .. }),
            )
            .await?;
        }
    }

    Ok(())
}
