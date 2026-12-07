use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("job_listings", |table| {
            table.id();
            table.foreign_id("module_id").constrained().cascade_on_delete();
            table.string("name");
            table.text("description");
            table.timestamp("created_at").use_current();
        })
        .await
}
