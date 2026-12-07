use app::actions::{ensure_can_retry, retry_evaluation};
use app::jobs::EvaluateJob;
use app::models::{
    Assignment, Evaluation, EvaluationStatus, Module, ModuleMembership, ModuleMembershipStatus,
    RoleInModule, Submission, User, Workspace,
};
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

#[laravel::test]
async fn blocks_workspace_retry_when_another_evaluation_is_processing(
    _app: Application,
) -> laravel::Result<()> {
    let workspace = Workspace::factory().create().await?;
    Evaluation::factory().for_workspace(&workspace).create().await?;
    let failed = create!(Evaluation::factory().for_workspace(&workspace) {
        status: EvaluationStatus::Failed,
    })
    .await?;

    let err = ensure_can_retry(&failed).await.unwrap_err();
    assert!(err.to_string().contains("already processing") || format!("{err:?}").contains("already processing"));
    Ok(())
}

#[laravel::test]
async fn allows_workspace_retry_when_none_are_processing(
    _app: Application,
) -> laravel::Result<()> {
    let workspace = Workspace::factory().create().await?;
    let failed = create!(Evaluation::factory().for_workspace(&workspace) {
        status: EvaluationStatus::Failed,
    })
    .await?;

    ensure_can_retry(&failed).await?;
    Ok(())
}

#[laravel::test]
async fn blocks_submission_retry_while_processing(_app: Application) -> laravel::Result<()> {
    let submission = Submission::factory().create().await?;
    let processing = Evaluation::factory()
        .for_submission(&submission)
        .create()
        .await?;

    assert!(ensure_can_retry(&processing).await.is_err());
    Ok(())
}

#[laravel::test]
async fn rejects_retry_when_evaluation_has_no_context(_app: Application) -> laravel::Result<()> {
    let evaluation = create!(Evaluation::factory() {
        status: EvaluationStatus::Failed,
    })
    .await?;

    assert!(ensure_can_retry(&evaluation).await.is_err());
    Ok(())
}

#[laravel::test]
async fn retries_a_failed_workspace_evaluation(_app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let workspace = Workspace::factory().create().await?;
    let failed = create!(Evaluation::factory().for_workspace(&workspace) {
        status: EvaluationStatus::Failed,
    })
    .await?;

    let eval_id = failed.id;
    retry_evaluation(failed).await?;

    assert_eq!(
        Evaluation::find_or_fail(eval_id).await?.status,
        EvaluationStatus::Processing
    );
    queue.assert_pushed_where::<EvaluateJob>(|job| job.evaluation_id == eval_id);
    Ok(())
}

#[laravel::test]
async fn retries_a_failed_submission_evaluation(_app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let user = User::factory().create().await?;
    let module = Module::factory().created_by(&user).create().await?;
    create!(ModuleMembership {
        module_id: module.id,
        user_id: user.id,
        role_in_module: RoleInModule::Student,
        status: ModuleMembershipStatus::Active,
        added_by_user_id: user.id,
    })
    .await?;
    let assignment = Assignment::factory().for_module(&module).create().await?;
    let submission = Submission::factory()
        .for_assignment(&assignment)
        .for_user(&user)
        .create()
        .await?;
    let failed = create!(Evaluation::factory().for_submission(&submission) {
        status: EvaluationStatus::Failed,
    })
    .await?;

    let eval_id = failed.id;
    retry_evaluation(failed).await?;

    assert_eq!(
        Evaluation::find_or_fail(eval_id).await?.status,
        EvaluationStatus::Processing
    );
    queue.assert_pushed_where::<EvaluateJob>(|job| job.evaluation_id == eval_id);
    Ok(())
}
