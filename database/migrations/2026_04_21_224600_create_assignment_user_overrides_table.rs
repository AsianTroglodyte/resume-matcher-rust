use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assignment_user_overrides", |table| {
            table.id();
            table
                .foreign_id("assignment_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("user_id").constrained();
            table.string("due_at_override").nullable();
            table.boolean("is_exempt").default(true);
            table.boolean("allow_resubmission_override").nullable();
            table.foreign_id("created_by_user_id").references("users");
            table.timestamp("created_at").use_current();
        })
        .await
}
