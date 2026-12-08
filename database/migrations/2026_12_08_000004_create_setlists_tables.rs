use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("setlists", |table| {
            table.id();
            table.foreign_id("event_id").constrained().cascade_on_delete();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.string("name").length(150);
            table.text("notes").nullable();
            table.boolean("is_active").default(true);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("setlist_songs", |table| {
            table.id();
            table.foreign_id("setlist_id").constrained().cascade_on_delete();
            table.foreign_id("group_song_id").constrained().cascade_on_delete();
            table.small_integer("order").default(0);
            table.string("key_override").length(5).nullable();
            table.integer("duration_override").nullable();
            table.string("notes").nullable();
            table.timestamps();

            table.unique(["setlist_id", "group_song_id"]);
        })
        .await?;

    tx.schema()
        .create("setlist_song_vocalists", |table| {
            table.id();
            table.foreign_id("setlist_song_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("vocal_role").length(10).default("lead");
            table.string("key_override").length(5).nullable();
            table.string("notes").nullable();
            table.timestamps();

            table.unique(["setlist_song_id", "user_id", "vocal_role"]).name("setlist_vocalists_role_unique");
        })
        .await
}
