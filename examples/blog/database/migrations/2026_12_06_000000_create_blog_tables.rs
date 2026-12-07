use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name");
            table.string("email").unique();
            table.string("password");
            table.string("api_token").nullable().unique();
            table.remember_token();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("posts", |table| {
            table.id();
            table.big_integer("user_id").index();
            table.string("title");
            table.text("body");
            table.string("status");
            table.timestamp("published_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("comments", |table| {
            table.id();
            table.big_integer("post_id").index();
            table.big_integer("user_id").index();
            table.text("body");
            table.timestamps();
        })
        .await
}
