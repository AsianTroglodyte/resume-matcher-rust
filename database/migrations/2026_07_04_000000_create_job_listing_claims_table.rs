use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("job_listing_claims", |table| {
            table.id();
            table
                .foreign_id("assignment_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("job_listing_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.timestamps();

            table.unique(["assignment_id", "user_id"]);
            table.index(["assignment_id", "job_listing_id"]);
        })
        .await
}
