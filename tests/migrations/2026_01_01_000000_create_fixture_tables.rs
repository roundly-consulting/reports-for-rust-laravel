use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name").default("user");
            table.timestamps();
            table.soft_deletes();
        })
        .await?;
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.string("title").default("post");
            table.timestamps();
        })
        .await
}
