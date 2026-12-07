use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("modules", |table| {
            table.id();
            table.string("name");
            table.string("status").default("active");
            table.foreign_id("created_by_user_id").references("users");
            table.timestamps();
        })
        .await
}
