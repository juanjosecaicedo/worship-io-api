use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("events", |table| {
            table.id();
            table.foreign_id("group_id").constrained().cascade_on_delete();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.string("title").length(150);
            table.string("type").length(20).default("service");
            table.text("description").nullable();
            table.string("location").length(200).nullable();
            table.date_time("start_datetime");
            table.date_time("end_datetime");
            table.string("status").length(20).default("scheduled");
            table.string("color").length(7).default("#459315");
            table.text("gcal_event_id").nullable();
            table.boolean("is_template").default(false);
            table.big_integer("recurrence_id").nullable();
            table.date("original_date").nullable();
            table.timestamps();

            table.index(["group_id", "is_template", "start_datetime"]);
            table.unique(["recurrence_id", "original_date"]);
        })
        .await?;

    tx.schema()
        .create("event_recurrences", |table| {
            table.id();
            table.foreign_id("event_id").unique().constrained().cascade_on_delete();
            table.string("frequency").length(10);
            table.small_integer("interval").default(1);
            table.jsonb("days_of_week").default("[]");
            table.small_integer("day_of_month").nullable();
            table.date("starts_at");
            table.date("ends_at").nullable();
            table.small_integer("occurrences_limit").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .alter("events", |table| {
            table.foreign(["recurrence_id"]).references("event_recurrences", ["id"]).null_on_delete();
        })
        .await?;

    tx.schema()
        .create("event_recurrence_exceptions", |table| {
            table.id();
            table.foreign_id("event_recurrence_id").constrained().cascade_on_delete();
            table.date("original_date");
            table.string("type").length(10);
            table.foreign_id("event_id").nullable().constrained().null_on_delete();
            table.timestamps();

            table.unique(["event_recurrence_id", "original_date"]).name("recurrence_exceptions_date_unique");
        })
        .await?;

    tx.schema()
        .create("event_roles", |table| {
            table.id();
            table.foreign_id("event_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("role").length(20).default("vocalist");
            table.string("notes").nullable();
            table.timestamps();

            table.unique(["event_id", "user_id", "role"]);
        })
        .await?;

    tx.schema()
        .create("event_attendees", |table| {
            table.id();
            table.foreign_id("event_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("status").length(20).default("pending");
            table.string("notes").nullable();
            table.timestamp("responded_at").nullable();
            table.timestamps();

            table.unique(["event_id", "user_id"]);
        })
        .await
}
