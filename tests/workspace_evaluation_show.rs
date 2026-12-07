use app::models::{Evaluation, EvaluationStatus, User, Workspace};
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_workspace_lists_evaluations_as_links_to_their_own_page(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let user = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&user).create().await?;
    let evaluation = create!(Evaluation::factory().for_workspace(&workspace) {
        job_description_text: Some("A posting".to_string()),
    })
    .await?;

    app.get(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see(&format!(
            "/dashboard/workspaces/{}/evaluations/{}",
            workspace.id, evaluation.id
        ));
    Ok(())
}

#[laravel::test]
async fn the_owner_sees_resume_job_description_and_results_on_evaluation_page(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let user = User::factory().create().await?;
    let workspace = create!(Workspace::factory().for_user(&user) {
        name: "Fall applications",
    })
    .await?;
    let evaluation = create!(Evaluation::factory().for_workspace(&workspace) {
        resume_text: Some("Resume body text".to_string()),
        job_description_text: Some("Posting body text".to_string()),
    })
    .await?;

    app.get(format!(
        "/dashboard/workspaces/{}/evaluations/{}",
        workspace.id, evaluation.id
    ))
    .acting_as(&user)
    .await
    .assert_ok()
    .assert_see("Practice evaluation")
    .assert_see("Back to Fall applications")
    .assert_see("Resume body text")
    .assert_see("Posting body text");
    Ok(())
}

#[laravel::test]
async fn other_users_cannot_view_a_workspace_evaluation(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&owner).create().await?;
    let evaluation = Evaluation::factory().for_workspace(&workspace).create().await?;

    app.get(format!(
        "/dashboard/workspaces/{}/evaluations/{}",
        workspace.id, evaluation.id
    ))
    .acting_as(&other)
    .await
    .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn an_evaluation_from_another_workspace_is_not_found(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let user = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&user).create().await?;
    let other_workspace = Workspace::factory().for_user(&user).create().await?;
    let evaluation = Evaluation::factory()
        .for_workspace(&other_workspace)
        .create()
        .await?;

    app.get(format!(
        "/dashboard/workspaces/{}/evaluations/{}",
        workspace.id, evaluation.id
    ))
    .acting_as(&user)
    .await
    .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn workspace_owner_can_retry_a_failed_practice_evaluation(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&owner).create().await?;
    let evaluation = create!(Evaluation::factory().for_workspace(&workspace) {
        status: EvaluationStatus::Failed,
    })
    .await?;

    app.get(format!(
        "/dashboard/workspaces/{}/evaluations/{}",
        workspace.id, evaluation.id
    ))
    .acting_as(&owner)
    .await
    .assert_see("Retry evaluation");

    let retry_url = format!(
        "/dashboard/workspaces/{}/evaluations/{}/retry",
        workspace.id, evaluation.id
    );

    app.post(&retry_url)
        .acting_as(&other)
        .await
        .assert_forbidden();

    app.post(&retry_url)
        .acting_as(&owner)
        .await
        .assert_redirect();

    assert_eq!(
        Evaluation::find_or_fail(evaluation.id).await?.status,
        EvaluationStatus::Processing
    );
    Ok(())
}
