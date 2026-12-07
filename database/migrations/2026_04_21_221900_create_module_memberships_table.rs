use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("module_memberships", |table| {
            table.id();
            table.foreign_id("module_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained();
            table.string("role_in_module");
            table
                .foreign_id("module_group_id")
                .nullable()
                .references("module_groups")
                .null_on_delete();
            table.string("status");
            table.foreign_id("added_by_user_id").references("users");
            table
                .foreign_id("removed_by_user_id")
                .nullable()
                .references("users");
            table.timestamp("updated_at").nullable();
            table.timestamp("joined_at").use_current();
            table.timestamp("removed_at").nullable();

            table.unique(["module_id", "user_id"]);
        })
        .await
}
