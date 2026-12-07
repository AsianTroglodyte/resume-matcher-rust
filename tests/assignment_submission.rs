use app::jobs::EvaluateJob;
use app::models::{
    AssigneeScope, Assignment, AssignmentAssignee, Evaluation, EvaluationStatus, JobListing,
    JobListingClaim, JobListingSource, Module, ModuleMembership, ModuleMembershipStatus,
    RoleInModule, Submission, User,
};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;

async fn add_member(module: &Module, user: &User, role: RoleInModule) -> laravel::Result<()> {
    create!(ModuleMembership {
        module_id: module.id,
        user_id: user.id,
        role_in_module: role,
        status: ModuleMembershipStatus::Active,
        added_by_user_id: module.created_by_user_id,
    })
    .await?;
    Ok(())
}

#[laravel::test]
async fn submission_supports_multiple_resume_formats(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let queue = queue::fake();

    let job_description_text =
        std::fs::read_to_string("tests/fixtures/evaluations/sample-job-listing.txt")?;

    for ext in ["pdf", "doc", "docx", "txt"] {
        let user = User::factory().create().await?;
        let module = Module::factory().created_by(&user).create().await?;
        add_member(&module, &user, RoleInModule::Student).await?;
        let assignment = Assignment::factory().for_module(&module).create().await?;

        let response = app
            .post(format!(
                "/dashboard/modules/{}/assignments/{}",
                module.id, assignment.id
            ))
            .acting_as(&user)
            .attach(
                "resume_file",
                Attachment::from_path(format!("tests/fixtures/evaluations/sample-resume.{ext}")),
            )
            .form([("job_description", job_description_text.as_str())])
            .await;

        let submission = assignment.submission_for(&user).await?.unwrap();
        response.assert_redirect_to(format!(
            "/dashboard/modules/{}/assignments/{}/submission/{}",
            module.id, assignment.id, submission.id
        ));

        let evaluation = Evaluation::query()
            .filter(Evaluation::submission_id.eq(submission.id))
            .first_or_fail()
            .await?;

        assert_eq!(evaluation.status, EvaluationStatus::Processing);
        assert_eq!(
            evaluation.job_description_text.as_deref().map(str::trim),
            Some(job_description_text.trim())
        );

        queue.assert_pushed_where::<EvaluateJob>(|job| job.evaluation_id == evaluation.id);
    }

    Ok(())
}

#[laravel::test]
async fn remove_submission_deletes_file_evaluation_and_submission(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let _queue = queue::fake();

    let admin = User::factory().admin().create().await?;
    let user = User::factory().create().await?;
    let module = Module::factory().created_by(&admin).create().await?;
    add_member(&module, &user, RoleInModule::Student).await?;
    let assignment = Assignment::factory().for_module(&module).create().await?;
    let submission = Submission::factory()
        .for_assignment(&assignment)
        .for_user(&user)
        .create()
        .await?;
    let evaluation = Evaluation::factory()
        .for_submission(&submission)
        .create()
        .await?;

    storage::disk("local")?
        .put(&evaluation.resume_file_path, "Contents")
        .await?;
    disk.assert_exists(&evaluation.resume_file_path).await;

    app.delete(format!(
        "/dashboard/modules/{}/assignments/{}",
        module.id, assignment.id
    ))
    .acting_as(&user)
    .await
    .assert_redirect_to(format!(
        "/dashboard/modules/{}/assignment/{}",
        module.id, assignment.id
    ));

    app.assert_model_missing(&submission).await;
    app.assert_model_missing(&evaluation).await;
    disk.assert_missing(&evaluation.resume_file_path).await;
    Ok(())
}

#[laravel::test]
async fn rejects_submissions_past_due_date(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _queue = queue::fake();

    let user = User::factory().create().await?;
    let module = Module::factory().created_by(&user).create().await?;
    add_member(&module, &user, RoleInModule::Student).await?;
    let assignment = create!(Assignment::factory().for_module(&module) {
        due_date: Some(laravel::now().minus(1.minute())),
    })
    .await?;

    let jd = std::fs::read_to_string("tests/fixtures/evaluations/sample-job-listing.txt")?;

    app.post(format!(
        "/dashboard/modules/{}/assignments/{}",
        module.id, assignment.id
    ))
    .acting_as(&user)
    .attach(
        "resume_file",
        Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
    )
    .form([("job_description", jd.as_str())])
    .await
    .assert_invalid(&["submission"]);

    assert_eq!(Submission::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn denies_submission_to_an_unassigned_student(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _queue = queue::fake();

    let admin = User::factory().admin().create().await?;
    let unassigned = User::factory().create().await?;
    let module = Module::factory().created_by(&admin).create().await?;
    add_member(&module, &unassigned, RoleInModule::Student).await?;
    let assignment = create!(Assignment::factory().for_module(&module) {
        assignee_scope: AssigneeScope::Selected,
    })
    .await?;

    app.post(format!(
        "/dashboard/modules/{}/assignments/{}",
        module.id, assignment.id
    ))
    .acting_as(&unassigned)
    .attach(
        "resume_file",
        Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
    )
    .await
    .assert_forbidden();

    assert_eq!(Submission::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn requires_claimed_listing_when_job_listing_source_is_module(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _queue = queue::fake();

    let student = User::factory().create().await?;
    let module = Module::factory().created_by(&student).create().await?;
    add_member(&module, &student, RoleInModule::Student).await?;
    let listing = JobListing::factory().for_module(&module).create().await?;
    let assignment = create!(Assignment::factory().for_module(&module) {
        assignee_scope: AssigneeScope::Selected,
        job_listing_source: JobListingSource::Module,
    })
    .await?;
    create!(AssignmentAssignee {
        assignment_id: assignment.id,
        user_id: student.id,
    })
    .await?;

    app.post(format!(
        "/dashboard/modules/{}/assignments/{}",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .attach(
        "resume_file",
        Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
    )
    .await
    .assert_invalid(&["submission"]);

    JobListingClaim::factory()
        .on(&assignment, &listing)
        .by(&student)
        .create()
        .await?;

    app.post(format!(
        "/dashboard/modules/{}/assignments/{}",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .attach(
        "resume_file",
        Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
    )
    .await
    .assert_redirect();

    let submission = assignment.submission_for(&student).await?.unwrap();
    let evaluation = Evaluation::query()
        .filter(Evaluation::submission_id.eq(submission.id))
        .first_or_fail()
        .await?;
    assert_eq!(evaluation.job_listing_id, Some(listing.id));
    assert_eq!(
        evaluation.job_description_text.as_deref(),
        Some(listing.description.as_str())
    );
    Ok(())
}
