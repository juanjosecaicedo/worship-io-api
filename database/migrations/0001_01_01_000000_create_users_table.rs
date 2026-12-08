use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name").length(100);
            table.string("email").length(150).unique();
            table.string("username").length(100).unique();
            table.string("google_id").nullable().unique();
            table.text("avatar").nullable();
            table.string("phone").length(20).nullable();
            table.string("password");
            table.boolean("has_password").default(true);
            table.text("fcm_token").nullable();
            table.timestamp("email_verified_at").nullable();
            table.boolean("is_active").default(true);
            table.timestamp("last_login_at").nullable();
            table.remember_token();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("user_vocal_profiles", |table| {
            table.id();
            table.foreign_id("user_id").unique().constrained().cascade_on_delete();
            table.string("voice_type").length(20).nullable();
            table.string("comfortable_key").length(5).nullable();
            table.string("range_min").length(5).nullable();
            table.string("range_max").length(5).nullable();
            table.boolean("can_lead").default(false);
            table.boolean("can_harmony").default(false);
            table.text("notes").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("user_preferences", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("key").length(60);
            table.string("value");
            table.timestamps();

            table.unique(["user_id", "key"]);
        })
        .await?;

    tx.schema()
        .create("personal_access_tokens", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name").length(100);
            table.string("token").length(64).unique();
            table.timestamp("last_used_at").nullable();
            table.timestamp("expires_at").nullable().index();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("password_reset_codes", |table| {
            table.string("email").length(150).primary();
            table.string("code");
            table.small_integer("attempts").default(0);
            table.timestamp("created_at");
        })
        .await?;

    tx.schema()
        .create("sessions", |table| {
            table.string("id").primary();
            table.big_integer("user_id").nullable().index();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.timestamp("last_activity").index();
        })
        .await
}
