use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("global_songs", |table| {
            table.id();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.string("title").length(200);
            table.string("author").length(150).nullable();
            table.string("original_key").length(5).nullable();
            table.integer("tempo").nullable();
            table.string("time_signature").length(5).nullable();
            table.integer("duration_seconds").nullable();
            table.string("genre").length(50).nullable();
            table.jsonb("tags").default("[]");
            table.string("youtube_url").length(500).nullable();
            table.string("spotify_url").length(500).nullable();
            table.boolean("is_active").default(true);
            table.timestamps();

            table.index(["is_active", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("global_song_sections", |table| {
            table.id();
            table.foreign_id("global_song_id").constrained().cascade_on_delete();
            table.string("type").length(20);
            table.string("label").length(50);
            table.text("lyrics").nullable();
            table.jsonb("chords").default("[]");
            table.small_integer("order").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("group_songs", |table| {
            table.id();
            table.foreign_id("group_id").constrained().cascade_on_delete();
            table.foreign_id("global_song_id").nullable().references("global_songs").null_on_delete();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.string("title").length(200);
            table.string("author").length(150).nullable();
            table.string("custom_key").length(5).nullable();
            table.integer("custom_tempo").nullable();
            table.string("custom_time_signature").length(5).nullable();
            table.integer("duration_seconds").nullable();
            table.string("genre").length(50).nullable();
            table.jsonb("tags").default("[]");
            table.string("youtube_url").length(500).nullable();
            table.boolean("is_public").default(false);
            table.jsonb("sections_order").nullable();
            table.timestamps();

            table.unique(["group_id", "global_song_id"]);
        })
        .await?;

    tx.schema()
        .create("group_song_sections", |table| {
            table.id();
            table.foreign_id("group_song_id").constrained().cascade_on_delete();
            table.foreign_id("global_section_id").nullable().references("global_song_sections").null_on_delete();
            table.string("type").length(20);
            table.string("label").length(50);
            table.text("lyrics").nullable();
            table.jsonb("chords").default("[]");
            table.small_integer("order").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("song_notes", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("group_song_id").constrained().cascade_on_delete();
            table.foreign_id("section_id").nullable().references("group_song_sections").null_on_delete();
            table.string("type").length(20);
            table.text("content");
            table.timestamps();

            table.index(["group_song_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("user_song_keys", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("group_song_id").constrained().cascade_on_delete();
            table.string("preferred_key").length(5);
            table.small_integer("capo").default(0);
            table.string("notes").nullable();
            table.timestamps();

            table.unique(["user_id", "group_song_id"]);
        })
        .await
}
