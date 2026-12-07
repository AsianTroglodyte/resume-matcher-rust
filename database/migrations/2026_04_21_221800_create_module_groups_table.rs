use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("module_groups", |table| {
            table.id();
            table.foreign_id("module_id").constrained().cascade_on_delete();
            table.string("name");
            table.timestamps();

            table.unique(["module_id", "name"]);
        })
        .await
}
