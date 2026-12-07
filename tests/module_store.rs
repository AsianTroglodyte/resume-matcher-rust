use app::models::{Module, ModuleMembership, RoleInModule, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn provisions_a_module_without_adding_creator_membership(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.post("/dashboard/modules")
        .acting_as(&admin)
        .form([("name", "Resume Workshop 2026")])
        .await
        .assert_redirect();

    let module = Module::query()
        .filter(Module::name.eq("Resume Workshop 2026"))
        .first_or_fail()
        .await?;

    assert_eq!(module.created_by_user_id, admin.id);
    assert!(
        !ModuleMembership::query()
            .filter(ModuleMembership::module_id.eq(module.id) & ModuleMembership::user_id.eq(admin.id))
            .exists()
            .await?
    );
    Ok(())
}

#[laravel::test]
async fn redirects_to_the_new_module_show_page_after_provisioning(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    let response = app
        .post("/dashboard/modules")
        .acting_as(&admin)
        .form([("name", "New Module")])
        .await;

    let module = Module::query()
        .filter(Module::name.eq("New Module"))
        .first_or_fail()
        .await?;

    response.assert_redirect_to(format!("/dashboard/modules/{}", module.id));
    Ok(())
}

#[laravel::test]
async fn adds_the_chosen_instructors_and_students_when_provisioning(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let instructor = User::factory().create().await?;
    let students = User::factory().count(2).create().await?;

    app.post("/dashboard/modules")
        .acting_as(&admin)
        .json(json!({
            "name": "Senior Seminar",
            "instructor_ids": [instructor.id],
            "student_ids": [students[0].id, students[1].id],
        }))
        .await
        .assert_redirect();

    let module = Module::query()
        .filter(Module::name.eq("Senior Seminar"))
        .first_or_fail()
        .await?;

    let inst_ids = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::role_in_module.eq(RoleInModule::Instructor),
        )
        .pluck(ModuleMembership::user_id)
        .await?;
    assert_eq!(inst_ids, vec![instructor.id]);

    let mut stu_ids = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::role_in_module.eq(RoleInModule::Student),
        )
        .pluck(ModuleMembership::user_id)
        .await?;
    stu_ids.sort();
    let mut expected = vec![students[0].id, students[1].id];
    expected.sort();
    assert_eq!(stu_ids, expected);

    let added_count = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::added_by_user_id.eq(admin.id),
        )
        .count()
        .await?;
    assert_eq!(added_count, 3);
    Ok(())
}

#[laravel::test]
async fn rejects_a_user_chosen_as_both_instructor_and_student(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let user = User::factory().create().await?;

    app.post("/dashboard/modules")
        .acting_as(&admin)
        .json(json!({
            "name": "Overlap Module",
            "instructor_ids": [user.id],
            "student_ids": [user.id],
        }))
        .await
        .assert_invalid(&["student_ids.0"]);

    assert!(
        !Module::query()
            .filter(Module::name.eq("Overlap Module"))
            .exists()
            .await?
    );
    Ok(())
}

#[laravel::test]
async fn rejects_unknown_user_ids_and_creates_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.post("/dashboard/modules")
        .acting_as(&admin)
        .json(json!({
            "name": "Ghost Module",
            "student_ids": [999999],
        }))
        .await
        .assert_invalid(&["student_ids.0"]);

    assert!(
        !Module::query()
            .filter(Module::name.eq("Ghost Module"))
            .exists()
            .await?
    );
    assert_eq!(
        ModuleMembership::query()
            .filter(ModuleMembership::role_in_module.eq(RoleInModule::Student))
            .count()
            .await?,
        0
    );
    Ok(())
}

#[laravel::test]
async fn lists_all_modules_for_global_admins_on_the_index(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let module = create!(Module::factory().created_by(&admin) {
        name: "Provisioned Module",
    })
    .await?;

    app.get("/dashboard/modules")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Provisioned Module");

    assert_eq!(
        ModuleMembership::query()
            .filter(ModuleMembership::module_id.eq(module.id))
            .count()
            .await?,
        0
    );
    Ok(())
}
