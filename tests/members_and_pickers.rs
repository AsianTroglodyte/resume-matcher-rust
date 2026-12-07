use app::models::{
    Module, ModuleGroup, ModuleMembership, ModuleMembershipStatus, RoleInModule, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn add_member(
    module: &Module,
    user: &User,
    role: RoleInModule,
    group: Option<&ModuleGroup>,
) -> laravel::Result<()> {
    create!(ModuleMembership {
        module_id: module.id,
        user_id: user.id,
        role_in_module: role,
        module_group_id: group.map(|g| g.id),
        status: ModuleMembershipStatus::Active,
        added_by_user_id: module.created_by_user_id,
    })
    .await?;
    Ok(())
}

#[laravel::test]
async fn adds_selected_students_to_a_group_and_moves_from_another_group(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    let from_group = create!(ModuleGroup::factory().for_module(&module) { name: "IT" }).await?;
    let to_group = create!(ModuleGroup::factory().for_module(&module) { name: "CS" }).await?;
    add_member(&module, &student, RoleInModule::Student, Some(&from_group)).await?;

    app.get(format!(
        "/dashboard/modules/{}/groups/{}/candidates?q=@",
        module.id, to_group.id
    ))
    .acting_as(&instructor)
    .await
    .assert_ok()
    .assert_json(json!({
        "users": [{ "id": student.id, "picker_note": "IT" }]
    }));

    app.post(format!(
        "/dashboard/modules/{}/groups/{}/members",
        module.id, to_group.id
    ))
    .acting_as(&instructor)
    .json(json!({ "emails": [student.email] }))
    .await
    .assert_redirect_to(format!("/dashboard/modules/{}/groups/{}", module.id, to_group.id));

    let membership = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id) & ModuleMembership::user_id.eq(student.id),
        )
        .first_or_fail()
        .await?;
    assert_eq!(membership.module_group_id, Some(to_group.id));
    Ok(())
}

#[laravel::test]
async fn group_member_import_rejects_outsiders_and_forbids_students(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    add_member(&module, &student, RoleInModule::Student, None).await?;
    let group = ModuleGroup::factory().for_module(&module).create().await?;

    app.post(format!(
        "/dashboard/modules/{}/groups/{}/members",
        module.id, group.id
    ))
    .acting_as(&instructor)
    .json(json!({
        "csv_string": format!("{}\n{}", student.email, outsider.email),
    }))
    .await
    .assert_invalid(&["emails"]);

    app.post(format!(
        "/dashboard/modules/{}/groups/{}/members",
        module.id, group.id
    ))
    .acting_as(&student)
    .json(json!({ "emails": [student.email] }))
    .await
    .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn bulk_add_members_adds_or_reactivates_and_rejects_duplicates(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student_a = User::factory().create().await?;
    let student_b = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;

    app.post(format!("/dashboard/modules/{}/members/bulk", module.id))
        .acting_as(&instructor)
        .json(json!({
            "role_in_module": "student",
            "csv_string": format!("{}\n{}", student_a.email, student_b.email),
        }))
        .await
        .assert_redirect_to(format!("/dashboard/modules/{}/members/index", module.id));

    assert_eq!(
        ModuleMembership::query()
            .filter(
                ModuleMembership::module_id.eq(module.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
            )
            .count()
            .await?,
        3
    );

    app.post(format!("/dashboard/modules/{}/members/bulk", module.id))
        .acting_as(&instructor)
        .json(json!({
            "role_in_module": "student",
            "emails": [student_a.email],
        }))
        .await
        .assert_invalid(&["emails"]);

    Ok(())
}

#[laravel::test]
async fn user_picker_parse_csv_validates_candidate_pool(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let student = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let module = Module::factory().created_by(&admin).create().await?;
    add_member(&module, &student, RoleInModule::Student, None).await?;

    app.post("/dashboard/users/parse-csv")
        .acting_as(&admin)
        .json(json!({
            "module_id": module.id,
            "csv_string": student.email,
        }))
        .await
        .assert_ok()
        .assert_json(json!({
            "users": [{ "id": student.id, "email": student.email }]
        }));

    app.post("/dashboard/users/parse-csv")
        .acting_as(&admin)
        .json(json!({
            "module_id": module.id,
            "csv_string": format!("{}\n{}", student.email, outsider.email),
        }))
        .await
        .assert_invalid(&["emails"]);

    Ok(())
}
