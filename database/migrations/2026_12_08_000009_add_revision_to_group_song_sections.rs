use laravel::db::AnyTransaction;

/// Each save of a section bumps its revision, so a stale save from someone else's screen is refused.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("group_song_sections", |table| {
            table.integer("revision").default(0);
        })
        .await
}
