use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assignment_allowed_job_listings", |table| {
            table.id();
            table
                .foreign_id("assignment_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("job_listing_id")
                .constrained()
                .cascade_on_delete();
            table.integer("capacity").nullable();

            table.unique(["assignment_id", "job_listing_id"]);
        })
        .await
}
