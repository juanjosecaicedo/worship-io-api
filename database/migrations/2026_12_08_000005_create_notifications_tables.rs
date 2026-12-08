use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notifications", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("type").length(60);
            table.string("title").length(150);
            table.text("body");
            table.jsonb("data").default("{}");
            table.string("channel").length(20);
            table.timestamp("read_at").nullable();
            table.timestamps();

            table.index(["user_id", "read_at"]);
            table.index(["user_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("reminders", |table| {
            table.id();
            table.foreign_id("event_id").constrained().cascade_on_delete();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.integer("minutes_before");
            table.string("channel").length(20);
            table.boolean("is_sent").default(false);
            table.timestamp("sent_at").nullable();
            table.timestamps();

            table.unique(["event_id", "minutes_before", "channel"]);
            table.index(["is_sent", "event_id"]);
        })
        .await
}
