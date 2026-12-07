use app::models::{
    Assignment, Evaluation, EvaluationStatus, Module, ModuleMembership, ModuleMembershipStatus,
    RoleInModule, Submission, User,
};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;

async fn setup_submission()
-> laravel::Result<(Module, Assignment, Submission, User, User)> {
    let instructor = User::factory().create().await?;
    let student = User::factory().create().await?;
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

    let assignment = Assignment::factory().for_module(&module).create().await?;
    let submission = Submission::factory()
        .for_assignment(&assignment)
        .for_user(&student)
        .create()
        .await?;

    Ok((module, assignment, submission, instructor, student))
}

#[laravel::test]
async fn instructors_and_global_admins_can_view_a_submission(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, instructor, student) = setup_submission().await?;
    Evaluation::factory()
        .for_submission(&submission)
        .create()
        .await?;
    let admin = User::factory().admin().create().await?;

    let url = format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}",
        module.id, assignment.id, submission.id
    );

    app.get(&url)
        .acting_as(&instructor)
        .await
        .assert_ok()
        .assert_see(&student.email);
    app.get(&url)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(&student.email);
    Ok(())
}

#[laravel::test]
async fn submitting_student_can_view_their_own_submission(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, _, student) = setup_submission().await?;
    Evaluation::factory()
        .for_submission(&submission)
        .create()
        .await?;

    app.get(format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}",
        module.id, assignment.id, submission.id
    ))
    .acting_as(&student)
    .await
    .assert_ok()
    .assert_see(&student.first_name);
    Ok(())
}

#[laravel::test]
async fn other_students_and_outsiders_cannot_view_a_submission(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, instructor, _) = setup_submission().await?;
    let classmate = User::factory().create().await?;
    create!(ModuleMembership {
        module_id: module.id,
        user_id: classmate.id,
        role_in_module: RoleInModule::Student,
        status: ModuleMembershipStatus::Active,
        added_by_user_id: instructor.id,
    })
    .await?;
    let outsider = User::factory().create().await?;

    let url = format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}",
        module.id, assignment.id, submission.id
    );

    app.get(&url).acting_as(&classmate).await.assert_forbidden();
    app.get(&url).acting_as(&outsider).await.assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn assignment_page_links_students_to_their_submission(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, _, student) = setup_submission().await?;
    Evaluation::factory()
        .for_submission(&submission)
        .create()
        .await?;

    app.get(format!(
        "/dashboard/modules/{}/assignment/{}",
        module.id, assignment.id
    ))
    .acting_as(&student)
    .await
    .assert_ok()
    .assert_see(&format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}",
        module.id, assignment.id, submission.id
    ));
    Ok(())
}

#[laravel::test]
async fn status_endpoint_reports_evaluation_progress_until_completed(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, _, student) = setup_submission().await?;
    let mut evaluation = Evaluation::factory()
        .for_submission(&submission)
        .create()
        .await?;

    let status_url = format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}/status",
        module.id, assignment.id, submission.id
    );

    app.get(&status_url)
        .acting_as(&student)
        .await
        .assert_ok()
        .assert_json(json!({ "status": "processing" }));

    update!(evaluation { status: EvaluationStatus::Completed }).await?;

    app.get(&status_url)
        .acting_as(&student)
        .await
        .assert_ok()
        .assert_json(json!({ "status": "completed" }));
    Ok(())
}

#[laravel::test]
async fn only_submitting_student_can_retry_a_failed_evaluation(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, instructor, student) = setup_submission().await?;
    let evaluation = create!(Evaluation::factory().for_submission(&submission) {
        status: EvaluationStatus::Failed,
    })
    .await?;

    let retry_url = format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}/retry",
        module.id, assignment.id, submission.id
    );

    app.post(&retry_url)
        .acting_as(&instructor)
        .await
        .assert_forbidden();

    app.post(&retry_url)
        .acting_as(&student)
        .await
        .assert_redirect();

    assert_eq!(
        Evaluation::find_or_fail(evaluation.id).await?.status,
        EvaluationStatus::Processing
    );
    Ok(())
}

#[laravel::test]
async fn submission_from_different_assignment_is_not_found(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, _, submission, instructor, _) = setup_submission().await?;
    let other_assignment = Assignment::factory().for_module(&module).create().await?;

    app.get(format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}",
        module.id, other_assignment.id, submission.id
    ))
    .acting_as(&instructor)
    .await
    .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn shows_failure_reason_for_failed_evaluation(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, instructor, _) = setup_submission().await?;
    create!(Evaluation::factory().for_submission(&submission) {
        status: EvaluationStatus::Failed,
        failure_reason: Some("Resume could not be parsed.".to_string()),
    })
    .await?;

    app.get(format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}",
        module.id, assignment.id, submission.id
    ))
    .acting_as(&instructor)
    .await
    .assert_ok()
    .assert_see("Evaluation failed")
    .assert_see("Resume could not be parsed.");
    Ok(())
}

#[laravel::test]
async fn shows_in_progress_message_for_processing_evaluation(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (module, assignment, submission, instructor, _) = setup_submission().await?;
    Evaluation::factory()
        .for_submission(&submission)
        .create()
        .await?;

    app.get(format!(
        "/dashboard/modules/{}/assignments/{}/submission/{}",
        module.id, assignment.id, submission.id
    ))
    .acting_as(&instructor)
    .await
    .assert_ok()
    .assert_see("Evaluation in progress");
    Ok(())
}
