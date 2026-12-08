use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("groups", |table| {
            table.id();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.string("name").length(100);
            table.text("description").nullable();
            table.string("color").length(7).default("#6366F1");
            table.text("avatar").nullable();
            table.string("timezone").length(64).default("UTC");
            table.boolean("is_active").default(true);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("group_members", |table| {
            table.id();
            table.foreign_id("group_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("role").length(20).default("vocalist");
            table.string("instrument").length(50).nullable();
            table.date("joined_at").nullable();
            table.boolean("is_active").default(true);
            table.timestamps();

            table.unique(["group_id", "user_id"]);
            table.index(["user_id", "is_active"]);
        })
        .await
}
