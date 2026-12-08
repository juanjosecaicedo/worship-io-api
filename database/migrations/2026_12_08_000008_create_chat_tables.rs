use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("conversations", |table| {
            table.id();
            table.foreign_id("group_id").constrained().cascade_on_delete();
            table.foreign_id("event_id").nullable().unique().constrained().cascade_on_delete();
            table.string("kind").length(10);
            table.string("title").length(200).nullable();
            table.timestamp("last_message_at").nullable();
            table.timestamps();

            table.index(["group_id", "kind"]);
        })
        .await?;

    tx.schema()
        .create("conversation_members", |table| {
            table.id();
            table.foreign_id("conversation_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.big_integer("last_read_message_id").nullable();
            table.timestamp("muted_until").nullable();
            table.timestamps();

            table.unique(["conversation_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("messages", |table| {
            table.id();
            table.foreign_id("conversation_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.text("body").nullable();
            table.foreign_id("reply_to_id").nullable().references("messages").null_on_delete();
            table.string("attachment_type").length(10).nullable();
            table.big_integer("attachment_id").nullable();
            table.string("client_id").length(64).nullable();
            table.timestamp("edited_at").nullable();
            table.timestamp("deleted_at").nullable();
            table.timestamps();

            table.index(["conversation_id", "id"]);
            table.unique(["user_id", "client_id"]);
        })
        .await?;

    tx.schema()
        .create("message_reactions", |table| {
            table.id();
            table.foreign_id("message_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("emoji").length(16);
            table.timestamps();

            table.unique(["message_id", "user_id", "emoji"]);
        })
        .await
}
