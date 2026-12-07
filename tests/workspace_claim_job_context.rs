use app::models::{
    Assignment, AssignmentAllowedJobListing, JobListing, JobListingClaim, JobListingSource,
    Module, ModuleJobListingScope, ModuleMembership, ModuleMembershipStatus, RoleInModule,
    Submission, User, Workspace,
};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;

async fn practice_claim_setup()
-> laravel::Result<(User, Workspace, Module, JobListing, JobListing, Assignment)> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&student).create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    create!(ModuleMembership {
        module_id: module.id,
        user_id: instructor.id,
        role_in_module: RoleInModule::Instructor,
        status: ModuleMembershipStatus::Active,
        added_by_user_id: instructor.id,
    })
    .await?;
    create!(ModuleMembership {
        module_id: module.id,
        user_id: student.id,
        role_in_module: RoleInModule::Student,
        status: ModuleMembershipStatus::Active,
        added_by_user_id: instructor.id,
    })
    .await?;

    let listing = create!(JobListing::factory().for_module(&module) {
        name: "Backend Intern",
        description: "Build APIs and services.",
    })
    .await?;
    let other = create!(JobListing::factory().for_module(&module) {
        name: "Frontend Intern",
        description: "Build accessible UI.",
    })
    .await?;

    let assignment = create!(Assignment::factory().for_module(&module) {
        title: "Portfolio Prep",
        job_listing_source: JobListingSource::Module,
        module_job_listing_scope: Some(ModuleJobListingScope::Selected),
    })
    .await?;
    for jl_id in [listing.id, other.id] {
        create!(AssignmentAllowedJobListing {
            assignment_id: assignment.id,
            job_listing_id: jl_id,
        })
        .await?;
    }

    JobListingClaim::factory()
        .on(&assignment, &listing)
        .by(&student)
        .create()
        .await?;

    Ok((student, workspace, module, listing, other, assignment))
}

#[laravel::test]
async fn students_can_claim_switch_and_release_from_workspace_browse_modal(
    app: Application,
) -> laravel::Result<()> {
    let (student, workspace, module, _listing, other, assignment) = practice_claim_setup().await?;

    app.put(format!(
        "/dashboard/modules/{}/assignments/{}/claim",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .form([
        ("job_listing_id", other.id.to_string()),
        ("workspace_id", workspace.id.to_string()),
    ])
    .await
    .assert_redirect_to(format!("/dashboard/workspaces/{}", workspace.id))
    .assert_session_has("job_listing_id", other.id);

    assert_eq!(
        assignment.claim_for(&student).await?.unwrap().job_listing_id,
        other.id
    );

    app.delete(format!(
        "/dashboard/modules/{}/assignments/{}/claim",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .form([("workspace_id", workspace.id.to_string())])
    .await
    .assert_redirect_to(format!("/dashboard/workspaces/{}", workspace.id));

    assert!(assignment.claim_for(&student).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn claim_redirects_only_return_to_the_students_own_workspace(
    app: Application,
) -> laravel::Result<()> {
    let (student, _workspace, module, listing, _other, assignment) = practice_claim_setup().await?;
    let someone_elses_ws = Workspace::factory().create().await?;
    JobListingClaim::query()
        .filter(
            JobListingClaim::assignment_id.eq(assignment.id)
                & JobListingClaim::user_id.eq(student.id),
        )
        .delete()
        .await?;

    app.put(format!(
        "/dashboard/modules/{}/assignments/{}/claim",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .form([
        ("job_listing_id", listing.id.to_string()),
        ("workspace_id", someone_elses_ws.id.to_string()),
    ])
    .await
    .assert_redirect_to(format!(
        "/dashboard/modules/{}/assignment/{}",
        module.id, assignment.id
    ));
    Ok(())
}

#[laravel::test]
async fn instructors_browsing_listings_in_a_workspace_get_no_claim_controls(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let instructor = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&instructor).create().await?;
    let module = Module::factory().created_by(&instructor).create().await?;
    create!(ModuleMembership {
        module_id: module.id,
        user_id: instructor.id,
        role_in_module: RoleInModule::Instructor,
        status: ModuleMembershipStatus::Active,
        added_by_user_id: instructor.id,
    })
    .await?;
    let listing = JobListing::factory().for_module(&module).create().await?;
    let assignment = create!(Assignment::factory().for_module(&module) {
        job_listing_source: JobListingSource::Module,
        module_job_listing_scope: Some(ModuleJobListingScope::Selected),
    })
    .await?;
    create!(AssignmentAllowedJobListing {
        assignment_id: assignment.id,
        job_listing_id: listing.id,
    })
    .await?;

    app.get(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&instructor)
        .await
        .assert_ok()
        .assert_see("Browse all listings")
        .assert_dont_see(&format!(
            "/dashboard/modules/{}/assignments/{}/claim",
            module.id, assignment.id
        ));
    Ok(())
}

#[laravel::test]
async fn browse_modal_collapses_submitted_and_past_due_assignments_below_active_ones(
    app: Application,
) -> laravel::Result<()> {
    let (student, workspace, module, listing, _other, mut submitted) =
        practice_claim_setup().await?;
    update!(submitted { title: "A submitted assignment" }).await?;
    Submission::factory()
        .for_assignment(&submitted)
        .for_user(&student)
        .create()
        .await?;

    let past_due = create!(Assignment::factory().for_module(&module) {
        title: "B past due assignment",
        due_date: Some(laravel::now().minus(1.day())),
        job_listing_source: JobListingSource::Module,
        module_job_listing_scope: Some(ModuleJobListingScope::Selected),
    })
    .await?;
    create!(AssignmentAllowedJobListing {
        assignment_id: past_due.id,
        job_listing_id: listing.id,
    })
    .await?;

    let active = create!(Assignment::factory().for_module(&module) {
        title: "C active assignment",
        due_date: Some(laravel::now().plus(1.week())),
        job_listing_source: JobListingSource::Module,
        module_job_listing_scope: Some(ModuleJobListingScope::Selected),
    })
    .await?;
    create!(AssignmentAllowedJobListing {
        assignment_id: active.id,
        job_listing_id: listing.id,
    })
    .await?;

    let resp = app
        .get(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&student)
        .await;
    resp.assert_ok()
        .assert_see_in_order(&["Practice job listings", "C active assignment", "A submitted assignment"]);

    let html = resp.text();
    assert!(html.contains(&format!("data-practice-assignment=\"{}\" open", active.id)));
    assert!(!html.contains(&format!("data-practice-assignment=\"{}\" open", submitted.id)));
    assert!(!html.contains(&format!("data-practice-assignment=\"{}\" open", past_due.id)));
    Ok(())
}

#[laravel::test]
async fn claimed_listing_options_carry_their_description_for_the_job_description_field(
    app: Application,
) -> laravel::Result<()> {
    let (student, workspace, _module, listing, _other, _assignment) =
        practice_claim_setup().await?;

    app.get(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&student)
        .await
        .assert_ok()
        .assert_see_html(&format!("data-description=\"{}\"", listing.description))
        .assert_see_html("id=\"practice_job_description\"");
    Ok(())
}
