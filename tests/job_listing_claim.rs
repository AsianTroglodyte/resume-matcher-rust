use app::models::{
    AssigneeScope, Assignment, AssignmentAllowedJobListing, JobListing, JobListingClaim,
    JobListingSource, Module, ModuleGroup, ModuleJobListingScope, ModuleMembership,
    ModuleMembershipStatus, RoleInModule, Submission, User,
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

async fn claimable_assignment(
    module: &Module,
    listings_with_caps: &[(i64, Option<i64>)],
    group: Option<&ModuleGroup>,
) -> laravel::Result<Assignment> {
    let assignment = create!(Assignment::factory().for_module(module) {
        assignee_scope: if group.is_some() { AssigneeScope::Group } else { AssigneeScope::Everyone },
        module_group_id: group.map(|g| g.id),
        job_listing_source: JobListingSource::Module,
        module_job_listing_scope: Some(ModuleJobListingScope::Selected),
    })
    .await?;

    for &(job_listing_id, capacity) in listings_with_caps {
        create!(AssignmentAllowedJobListing {
            assignment_id: assignment.id,
            job_listing_id,
            capacity,
        })
        .await?;
    }

    Ok(assignment)
}

#[laravel::test]
async fn students_can_claim_switch_and_release_a_listing(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    add_member(&module, &student, RoleInModule::Student, None).await?;

    let first = JobListing::factory().for_module(&module).create().await?;
    let second = JobListing::factory().for_module(&module).create().await?;
    let assignment =
        claimable_assignment(&module, &[(first.id, Some(2)), (second.id, None)], None).await?;

    app.put(format!(
        "/dashboard/modules/{}/assignments/{}/claim",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .form([("job_listing_id", first.id.to_string())])
    .await
    .assert_redirect();

    assert_eq!(
        assignment.claim_for(&student).await?.unwrap().job_listing_id,
        first.id
    );

    app.put(format!(
        "/dashboard/modules/{}/assignments/{}/claim",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .form([("job_listing_id", second.id.to_string())])
    .await
    .assert_redirect();

    assert_eq!(
        assignment.claim_for(&student).await?.unwrap().job_listing_id,
        second.id
    );

    app.delete(format!(
        "/dashboard/modules/{}/assignments/{}/claim",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .await
    .assert_redirect();

    assert!(assignment.claim_for(&student).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn moving_to_a_group_releases_unsubmitted_claims_but_keeps_submitted_ones(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let unsubmitted = User::factory().create().await?;
    let submitted = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    let it = create!(ModuleGroup::factory().for_module(&module) { name: "IT" }).await?;
    add_member(&module, &unsubmitted, RoleInModule::Student, Some(&it)).await?;
    add_member(&module, &submitted, RoleInModule::Student, Some(&it)).await?;

    let listing = JobListing::factory().for_module(&module).create().await?;
    let assignment = claimable_assignment(&module, &[(listing.id, Some(5))], Some(&it)).await?;
    JobListingClaim::factory()
        .on(&assignment, &listing)
        .by(&unsubmitted)
        .create()
        .await?;
    JobListingClaim::factory()
        .on(&assignment, &listing)
        .by(&submitted)
        .create()
        .await?;
    Submission::factory()
        .for_assignment(&assignment)
        .for_user(&submitted)
        .create()
        .await?;

    app.post(format!("/dashboard/modules/{}/groups", module.id))
        .acting_as(&instructor)
        .json(json!({
            "name": "Moved",
            "student_ids": [unsubmitted.id, submitted.id],
        }))
        .await
        .assert_redirect();

    assert!(assignment.claim_for(&unsubmitted).await?.is_none());
    assert!(assignment.claim_for(&submitted).await?.is_some());
    Ok(())
}

#[laravel::test]
async fn removing_a_student_from_module_or_group_releases_their_claims(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let removed = User::factory().create().await?;
    let ungrouped = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    add_member(&module, &removed, RoleInModule::Student, None).await?;
    let group = ModuleGroup::factory().for_module(&module).create().await?;
    add_member(&module, &ungrouped, RoleInModule::Student, Some(&group)).await?;

    let listing = JobListing::factory().for_module(&module).create().await?;
    let module_wide = claimable_assignment(&module, &[(listing.id, Some(5))], None).await?;
    let grouped = claimable_assignment(&module, &[(listing.id, Some(5))], Some(&group)).await?;

    JobListingClaim::factory()
        .on(&module_wide, &listing)
        .by(&removed)
        .create()
        .await?;
    JobListingClaim::factory()
        .on(&grouped, &listing)
        .by(&ungrouped)
        .create()
        .await?;
    JobListingClaim::factory()
        .on(&module_wide, &listing)
        .by(&ungrouped)
        .create()
        .await?;

    app.delete(format!("/dashboard/modules/{}/members/index", module.id))
        .acting_as(&instructor)
        .form([("user_id", removed.id.to_string())])
        .await
        .assert_redirect();

    app.delete(format!(
        "/dashboard/modules/{}/groups/{}/members",
        module.id, group.id
    ))
    .acting_as(&instructor)
    .form([("user_id", ungrouped.id.to_string())])
    .await
    .assert_redirect();

    assert!(module_wide.claim_for(&removed).await?.is_none());
    assert!(grouped.claim_for(&ungrouped).await?.is_none());
    assert!(module_wide.claim_for(&ungrouped).await?.is_some());
    Ok(())
}

#[laravel::test]
async fn instructors_set_per_listing_capacity_and_detaching_a_listing_releases_claims(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    add_member(&module, &student, RoleInModule::Student, None).await?;

    let kept = JobListing::factory().for_module(&module).create().await?;
    let dropped = JobListing::factory().for_module(&module).create().await?;

    app.post(format!("/dashboard/modules/{}/assignment/create", module.id))
        .acting_as(&instructor)
        .json(json!({
            "title": "Mock interview",
            "description": "",
            "due_date_enabled": false,
            "job_listing_source": "module",
            "module_job_listing_scope": "selected",
            "assignee_scope": "everyone",
            "allow_resubmission": false,
            "job_listing_ids": [kept.id, dropped.id],
            "job_listing_capacities": {
                kept.id.to_string(): 3,
                dropped.id.to_string(): null,
            }
        }))
        .await
        .assert_redirect();

    let assignment = Assignment::query()
        .filter(Assignment::module_id.eq(module.id))
        .first_or_fail()
        .await?;

    let kept_allowed = AssignmentAllowedJobListing::query()
        .filter(
            AssignmentAllowedJobListing::assignment_id.eq(assignment.id)
                & AssignmentAllowedJobListing::job_listing_id.eq(kept.id),
        )
        .first_or_fail()
        .await?;
    assert_eq!(kept_allowed.capacity, Some(3));

    JobListingClaim::factory()
        .on(&assignment, &dropped)
        .by(&student)
        .create()
        .await?;

    app.patch(format!(
        "/dashboard/modules/{}/assignment/{}",
        module.id, assignment.id
    ))
    .acting_as(&instructor)
    .json(json!({
        "title": "Mock interview",
        "description": "",
        "due_date_enabled": false,
        "job_listing_source": "module",
        "module_job_listing_scope": "selected",
        "assignee_scope": "everyone",
        "allow_resubmission": false,
        "job_listing_ids": [kept.id],
        "job_listing_capacities": {
            kept.id.to_string(): 3,
        }
    }))
    .await
    .assert_redirect();

    assert_eq!(
        JobListingClaim::query()
            .filter(JobListingClaim::assignment_id.eq(assignment.id))
            .count()
            .await?,
        0
    );
    Ok(())
}

#[laravel::test]
async fn assignment_page_shows_claim_controls_to_students_and_claims_to_instructors(
    app: Application,
) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let student = create!(User::factory() { last_name: "Claimer" }).await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    add_member(&module, &student, RoleInModule::Student, None).await?;

    let claimed = create!(JobListing::factory().for_module(&module) { name: "Backend Intern" }).await?;
    let open = create!(JobListing::factory().for_module(&module) { name: "Frontend Intern" }).await?;
    let assignment =
        claimable_assignment(&module, &[(claimed.id, Some(2)), (open.id, None)], None).await?;
    JobListingClaim::factory()
        .on(&assignment, &claimed)
        .by(&student)
        .create()
        .await?;

    app.get(format!(
        "/dashboard/modules/{}/assignment/{}",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .await
    .assert_ok()
    .assert_see("Your claim")
    .assert_see_html(&format!("listing_details_{}.showModal()", claimed.id))
    .assert_see("1 / 2 slots taken")
    .assert_see("Switch to this")
    .assert_see("Your resume will be evaluated against your claimed listing");

    app.get(format!(
        "/dashboard/modules/{}/assignment/{}",
        module.id, assignment.id
    ))
    .acting_as(&instructor)
    .await
    .assert_ok()
    .assert_see("Claimed listing")
    .assert_see("Backend Intern")
    .assert_dont_see("Switch to this");

    Ok(())
}

#[laravel::test]
async fn rejects_claiming_a_full_listing(app: Application) -> laravel::Result<()> {
    let instructor = User::factory().create().await?;
    let first_student = User::factory().create().await?;
    let second_student = User::factory().create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    add_member(&module, &instructor, RoleInModule::Instructor, None).await?;
    add_member(&module, &first_student, RoleInModule::Student, None).await?;
    add_member(&module, &second_student, RoleInModule::Student, None).await?;

    let listing = create!(JobListing::factory().for_module(&module) { name: "Capped Intern" }).await?;
    let assignment = claimable_assignment(&module, &[(listing.id, Some(1))], None).await?;
    JobListingClaim::factory()
        .on(&assignment, &listing)
        .by(&first_student)
        .create()
        .await?;

    app.put(format!(
        "/dashboard/modules/{}/assignments/{}/claim",
        module.id, assignment.id
    ))
    .acting_as(&second_student)
    .form([("job_listing_id", listing.id.to_string())])
    .await
    .assert_invalid(&["job_listing_id"]);

    assert!(assignment.claim_for(&second_student).await?.is_none());
    Ok(())
}
