use app::models::{
    Assignment, Module, ModuleGroup, ModuleMembership, ModuleMembershipStatus, RoleInModule, User,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

async fn add_member(
    module: &Module,
    user: &User,
    role: RoleInModule,
    group: Option<&ModuleGroup>,
) -> laravel::Result<ModuleMembership> {
    create!(ModuleMembership {
        module_id: module.id,
        user_id: user.id,
        role_in_module: role,
        module_group_id: group.map(|g| g.id),
        status: ModuleMembershipStatus::Active,
        added_by_user_id: module.created_by_user_id,
    })
    .await
}

#[laravel::test]
async fn instructors_and_global_admins_can_view_the_groups_page(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let module = Module::factory().created_by(&admin).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    create!(ModuleGroup::factory().for_module(&module) {
        name: "Computer Science",
    })
    .await?;

    app.get(format!("/dashboard/modules/{}/groups", module.id))
        .acting_as(&instructor)
        .await
        .assert_ok()
        .assert_see("Computer Science");

    app.get(format!("/dashboard/modules/{}/groups", module.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Computer Science");
    Ok(())
}

#[laravel::test]
async fn instructors_can_create_rename_and_delete_groups(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;

    app.post(format!("/dashboard/modules/{}/groups", module.id))
        .acting_as(&instructor)
        .form([("name", "IT")])
        .await
        .assert_redirect_to(format!("/dashboard/modules/{}/groups", module.id));

    let group = ModuleGroup::query()
        .filter(ModuleGroup::module_id.eq(module.id))
        .first_or_fail()
        .await?;
    assert_eq!(group.name, "IT");

    app.patch(format!("/dashboard/modules/{}/groups/{}", module.id, group.id))
        .acting_as(&instructor)
        .form([("name", "Information Technology")])
        .await
        .assert_redirect_to(format!("/dashboard/modules/{}/groups", module.id));

    assert_eq!(
        ModuleGroup::find_or_fail(group.id).await?.name,
        "Information Technology"
    );

    app.delete(format!("/dashboard/modules/{}/groups/{}", module.id, group.id))
        .acting_as(&instructor)
        .await
        .assert_redirect_to(format!("/dashboard/modules/{}/groups", module.id));

    app.assert_model_missing(&group).await;
    Ok(())
}

#[laravel::test]
async fn creating_a_group_can_place_students_in_it_moving_them_from_another_group(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let students = User::factory().count(2).create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    let old_group = create!(ModuleGroup::factory().for_module(&module) { name: "IT" }).await?;
    add_member(&module, &students[0], RoleInModule::Student, Some(&old_group)).await?;
    add_member(&module, &students[1], RoleInModule::Student, None).await?;

    app.post(format!("/dashboard/modules/{}/groups", module.id))
        .acting_as(&instructor)
        .json(json!({
            "name": "CS",
            "student_ids": [students[0].id, students[1].id],
        }))
        .await
        .assert_redirect();

    let cs = ModuleGroup::query()
        .filter(ModuleGroup::module_id.eq(module.id) & ModuleGroup::name.eq("CS"))
        .first_or_fail()
        .await?;

    assert_eq!(
        ModuleMembership::query()
            .filter(ModuleMembership::module_group_id.eq(cs.id))
            .count()
            .await?,
        2
    );
    assert_eq!(
        ModuleMembership::query()
            .filter(ModuleMembership::module_group_id.eq(old_group.id))
            .count()
            .await?,
        0
    );
    Ok(())
}

#[laravel::test]
async fn creating_a_group_rejects_non_students_and_creates_nothing(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;

    app.post(format!("/dashboard/modules/{}/groups", module.id))
        .acting_as(&instructor)
        .json(json!({
            "name": "CS",
            "student_ids": [outsider.id, instructor.id],
        }))
        .await
        .assert_invalid(&["student_ids.0", "student_ids.1"]);

    assert_eq!(
        ModuleGroup::query()
            .filter(ModuleGroup::module_id.eq(module.id))
            .count()
            .await?,
        0
    );
    Ok(())
}

#[laravel::test]
async fn students_and_outsiders_cannot_view_or_manage_groups(
    app: Application,
) -> laravel::Result<()> {
    let student = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let module = Module::factory().create().await?;
    add_member(&module, &student, RoleInModule::Student, None).await?;
    let group = ModuleGroup::factory().for_module(&module).create().await?;

    for user in [&student, &outsider] {
        app.get(format!("/dashboard/modules/{}/groups", module.id))
            .acting_as(user)
            .await
            .assert_forbidden();
        app.post(format!("/dashboard/modules/{}/groups", module.id))
            .acting_as(user)
            .form([("name", "Sneaky")])
            .await
            .assert_forbidden();
        app.patch(format!("/dashboard/modules/{}/groups/{}", module.id, group.id))
            .acting_as(user)
            .form([("name", "Sneaky")])
            .await
            .assert_forbidden();
        app.delete(format!("/dashboard/modules/{}/groups/{}", module.id, group.id))
            .acting_as(user)
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn cannot_delete_a_group_that_has_assignments(app: Application) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    let group = ModuleGroup::factory().for_module(&module).create().await?;
    create!(Assignment::factory().for_module(&module) {
        assignee_scope: app::models::AssigneeScope::Group,
        module_group_id: Some(group.id),
    })
    .await?;

    app.delete(format!("/dashboard/modules/{}/groups/{}", module.id, group.id))
        .acting_as(&instructor)
        .await
        .assert_invalid(&["group"]);

    app.assert_model_exists(&group).await;
    Ok(())
}

#[laravel::test]
async fn removing_a_student_from_a_group_ungroups_them_without_removing_membership(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    let group = ModuleGroup::factory().for_module(&module).create().await?;
    let membership = add_member(&module, &student, RoleInModule::Student, Some(&group)).await?;

    app.delete(format!(
        "/dashboard/modules/{}/groups/{}/members",
        module.id, group.id
    ))
    .acting_as(&instructor)
    .form([("user_id", student.id.to_string())])
    .await
    .assert_redirect_to(format!("/dashboard/modules/{}/groups/{}", module.id, group.id));

    let mut refreshed = ModuleMembership::find_or_fail(membership.id).await?;
    assert!(refreshed.module_group_id.is_none());
    assert_eq!(refreshed.status, ModuleMembershipStatus::Active);

    update!(refreshed { module_group_id: None::<i64> }).await?;
    Ok(())
}
