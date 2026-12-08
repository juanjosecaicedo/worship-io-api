use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("subscription_plans", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.text("description").nullable();
            table.decimal("price", 10, 2);
            table.string("currency").length(3);
            table.string("interval").length(10).default("month");
            table.integer("trial_days").default(0);
            table.boolean("is_active").default(true);
            table.boolean("is_featured").default(false);
            table.string("stripe_price_id").nullable();
            table.string("mercadopago_plan_id").nullable();
            table.string("paypal_plan_id").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("subscription_plan_features", |table| {
            table.id();
            table.foreign_id("subscription_plan_id").constrained().cascade_on_delete();
            table.string("feature").length(30);
            table.string("value");
            table.timestamps();

            table.unique(["subscription_plan_id", "feature"]);
        })
        .await?;

    tx.schema()
        .create("subscriptions", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("subscription_plan_id").constrained().restrict_on_delete();
            table.string("status").length(20);
            table.timestamp("trial_ends_at").nullable();
            table.timestamp("current_period_start");
            table.timestamp("current_period_end");
            table.timestamp("cancelled_at").nullable();
            table.timestamp("ends_at").nullable();
            table.string("payment_gateway").length(20).default("manual");
            table.string("stripe_subscription_id").nullable().unique();
            table.string("stripe_customer_id").nullable();
            table.string("mercadopago_sub_id").nullable();
            table.string("paypal_sub_id").nullable();
            table.timestamps();

            table.index(["user_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("subscription_invoices", |table| {
            table.id();
            table.foreign_id("subscription_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.decimal("amount", 10, 2);
            table.string("currency").length(3);
            table.string("status").length(10);
            table.string("gateway_invoice_id").nullable().unique();
            table.text("gateway_payment_url").nullable();
            table.timestamp("paid_at").nullable();
            table.timestamp("due_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("subscription_groups", |table| {
            table.id();
            table.foreign_id("subscription_id").constrained().cascade_on_delete();
            table.foreign_id("group_id").constrained().cascade_on_delete();
            table.timestamp("assigned_at");
            table.timestamps();

            table.unique(["subscription_id", "group_id"]);
        })
        .await
}
