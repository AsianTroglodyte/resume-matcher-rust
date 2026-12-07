use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("evaluations", |table| {
            table.id();
            table
                .foreign_id("workspace_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("submission_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table.string("resume_file_path");
            table.text("resume_text").nullable();
            table
                .foreign_id("job_listing_id")
                .nullable()
                .references("job_listings")
                .null_on_delete();
            table.text("job_description_text").nullable();
            table.string("status").default("processing");
            table.text("failure_reason").nullable();
            table.json("evaluation_data").nullable();
            table.string("evaluator_version").nullable();
            table.timestamps();

            table.unique("submission_id");
        })
        .await
}
