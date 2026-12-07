use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assignments", |table| {
            table.id();
            table.foreign_id("module_id").constrained().cascade_on_delete();
            table.foreign_id("created_by_user_id").references("users");
            table.string("title");
            table.text("description").nullable();
            table.timestamp("due_date").nullable();
            table.string("assignee_scope");
            table
                .foreign_id("module_group_id")
                .nullable()
                .references("module_groups")
                .restrict_on_delete();
            table.string("job_listing_source");
            table.string("module_job_listing_scope").nullable();
            table.boolean("allow_resubmission").default(false);
            table.timestamps();
        })
        .await
}
