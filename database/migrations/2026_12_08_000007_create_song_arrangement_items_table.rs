use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("song_arrangement_items", |table| {
            table.id();
            table.foreign_id("group_song_id").constrained().cascade_on_delete();
            table.foreign_id("section_id").references("group_song_sections").cascade_on_delete();
            table.small_integer("position").default(0);
            table.small_integer("repeat").default(1);
            table.timestamps();

            table.index(["group_song_id", "position"]);
        })
        .await
}
