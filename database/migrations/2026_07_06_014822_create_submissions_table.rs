use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("submissions", |table| {
            table.id();
            table.foreign_id("user_id").constrained();
            table
                .foreign_id("assignment_id")
                .constrained()
                .cascade_on_delete();
            table.integer("assignment_version");
            table.timestamp("due_date_snapshot").nullable();
            table.timestamps();

            table.unique(["user_id", "assignment_id"]);
        })
        .await
}
