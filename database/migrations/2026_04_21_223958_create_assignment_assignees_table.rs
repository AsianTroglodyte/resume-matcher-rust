use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assignment_assignees", |table| {
            table.id();
            table
                .foreign_id("assignment_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("user_id").constrained();
            table.timestamps();

            table.unique(["assignment_id", "user_id"]);
        })
        .await
}
