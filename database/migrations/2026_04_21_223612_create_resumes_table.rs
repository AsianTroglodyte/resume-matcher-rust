use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("resumes", |table| {
            table.id();
            table.foreign_id("user_id").constrained();
            table.string("storage_path");
            table.string("original_name");
            table.timestamp("uploaded_at").use_current();
        })
        .await
}
