use app::models::{
    AssigneeScope, Assignment, AssignmentPolicy, JobListing, JobListingPolicy, Module, ModuleGroup, ModuleMembership,
    ModuleMembershipStatus, RoleInModule, User,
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
async fn group_scoped_assignments_are_only_given_to_students_in_that_group(_app: Application) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let students = User::factory().count(3).create().await?;
    let (it_student, cs_student, ungrouped) = (&students[0], &students[1], &students[2]);
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;

    let it = create!(ModuleGroup::factory().for_module(&module) { name: "IT" }).await?;
    let cs = create!(ModuleGroup::factory().for_module(&module) { name: "CS" }).await?;
    let mut it_membership = add_member(&module, it_student, RoleInModule::Student, Some(&it)).await?;
    add_member(&module, cs_student, RoleInModule::Student, Some(&cs)).await?;
    add_member(&module, ungrouped, RoleInModule::Student, None).await?;

    let it_assignment = create!(Assignment::factory().for_module(&module) {
        assignee_scope: AssigneeScope::Group,
        module_group_id: Some(it.id),
    })
    .await?;
    let module_wide = Assignment::factory().for_module(&module).create().await?;

    assert!(it_student.can(AssignmentPolicy::view, &it_assignment).await?);
    assert!(it_student.can(AssignmentPolicy::submit, &it_assignment).await?);
    assert!(!cs_student.can(AssignmentPolicy::view, &it_assignment).await?);
    assert!(!ungrouped.can(AssignmentPolicy::view, &it_assignment).await?);
    assert!(instructor.can(AssignmentPolicy::view, &it_assignment).await?);
    assert!(ungrouped.can(AssignmentPolicy::view, &module_wide).await?);
    assert!(cs_student.can(AssignmentPolicy::view, &module_wide).await?);

    update!(it_membership {
        module_group_id: Some(cs.id)
    })
    .await?;
    assert!(!it_student.can(AssignmentPolicy::view, &it_assignment).await?);
    Ok(())
}

#[laravel::test]
async fn job_listings_are_visible_only_through_assignments_the_student_is_given(
    _app: Application,
) -> laravel::Result<()> {
    let it_student = User::factory().create().await?;
    let cs_student = User::factory().create().await?;
    let module = Module::factory().create().await?;
    let it = create!(ModuleGroup::factory().for_module(&module) { name: "IT" }).await?;
    add_member(&module, &it_student, RoleInModule::Student, Some(&it)).await?;
    add_member(&module, &cs_student, RoleInModule::Student, None).await?;

    let listing = JobListing::factory().for_module(&module).create().await?;
    create!(Assignment::factory().for_module(&module) {
        assignee_scope: AssigneeScope::Group,
        module_group_id: Some(it.id),
        job_listing_source: app::models::JobListingSource::Module,
        module_job_listing_scope: Some(app::models::ModuleJobListingScope::All),
    })
    .await?;

    assert!(it_student.can(JobListingPolicy::view, &listing).await?);
    assert!(!cs_student.can(JobListingPolicy::view, &listing).await?);
    Ok(())
}

#[laravel::test]
async fn instructors_can_create_a_group_scoped_assignment_ignoring_selected_assignees(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    add_member(&module, &student, RoleInModule::Student, None).await?;
    let group = ModuleGroup::factory().for_module(&module).create().await?;

    app.post(format!("/dashboard/modules/{}/assignment/create", module.id))
        .acting_as(&instructor)
        .json(json!({
            "title": "Mock interview",
            "description": "",
            "due_date_enabled": false,
            "job_listing_source": "external",
            "module_job_listing_scope": "all",
            "assignee_scope": "group",
            "module_group_id": group.id,
            "assignee_ids": [student.id],
        }))
        .await
        .assert_redirect_to(format!("/dashboard/modules/{}", module.id));

    let assignment = Assignment::query()
        .filter(Assignment::module_id.eq(module.id))
        .first_or_fail()
        .await?;
    assert_eq!(assignment.assignee_scope, AssigneeScope::Group);
    assert_eq!(assignment.module_group_id, Some(group.id));
    assert_eq!(assignment.roster().await?.len(), 0);
    Ok(())
}

#[laravel::test]
async fn group_scope_requires_a_group_from_the_same_module(app: Application) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    let other_group = ModuleGroup::factory().create().await?;

    app.post(format!("/dashboard/modules/{}/assignment/create", module.id))
        .acting_as(&instructor)
        .json(json!({
            "title": "Mock interview",
            "due_date_enabled": false,
            "job_listing_source": "external",
            "module_job_listing_scope": "all",
            "assignee_scope": "group",
        }))
        .await
        .assert_invalid(&["module_group_id"]);

    app.post(format!("/dashboard/modules/{}/assignment/create", module.id))
        .acting_as(&instructor)
        .json(json!({
            "title": "Mock interview",
            "due_date_enabled": false,
            "job_listing_source": "external",
            "module_job_listing_scope": "all",
            "assignee_scope": "group",
            "module_group_id": other_group.id,
        }))
        .await
        .assert_invalid(&["module_group_id"]);

    assert_eq!(
        Assignment::query()
            .filter(Assignment::module_id.eq(module.id))
            .count()
            .await?,
        0
    );
    Ok(())
}

#[laravel::test]
async fn retargeting_an_assignment_to_everyone_clears_its_group(app: Application) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    let group = ModuleGroup::factory().for_module(&module).create().await?;
    let assignment = create!(Assignment::factory().for_module(&module) {
        assignee_scope: AssigneeScope::Group,
        module_group_id: Some(group.id),
    })
    .await?;

    app.patch(format!("/dashboard/modules/{}/assignment/{}", module.id, assignment.id))
        .acting_as(&instructor)
        .json(json!({
            "title": "Mock interview",
            "due_date_enabled": false,
            "job_listing_source": "external",
            "module_job_listing_scope": "all",
            "assignee_scope": "everyone",
            "module_group_id": group.id,
            "allow_resubmission": false,
        }))
        .await
        .assert_redirect();

    let updated = Assignment::find_or_fail(assignment.id).await?;
    assert_eq!(updated.assignee_scope, AssigneeScope::Everyone);
    assert!(updated.module_group_id.is_none());
    Ok(())
}
