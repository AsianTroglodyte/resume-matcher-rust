use app::jobs::EvaluateJob;
use app::models::{Evaluation, EvaluationStatus, User, Workspace};
use laravel::http::client::Attachment;
use laravel::queue;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;

#[laravel::test]
async fn prunes_evaluations_beyond_five_and_deletes_their_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let _queue = queue::fake();

    let user = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&user).create().await?;
    let jd = std::fs::read_to_string("tests/fixtures/evaluations/sample-job-listing.txt")?;

    for idx in 0..6 {
        let existing = Evaluation::query()
            .filter(Evaluation::workspace_id.eq(workspace.id))
            .get()
            .await?;
        for mut eval in existing {
            laravel::model::update!(eval {
                status: EvaluationStatus::Completed
            })
            .await?;
        }

        app.post(format!("/dashboard/workspaces/{}", workspace.id))
            .acting_as(&user)
            .attach(
                "resume_file",
                Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
            )
            .form([("job_description", jd.as_str())])
            .await
            .assert_redirect();

        let _ = idx;
    }

    assert_eq!(
        Evaluation::query()
            .filter(Evaluation::workspace_id.eq(workspace.id))
            .count()
            .await?,
        5
    );
    let files: Vec<String> = disk.all_files("resumes/tmp").try_collect().await?;
    assert_eq!(files.len(), 5);
    Ok(())
}

#[laravel::test]
async fn rejects_a_new_run_while_one_is_processing(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _queue = queue::fake();

    let user = User::factory().create().await?;
    let workspace = Workspace::factory().for_user(&user).create().await?;
    Evaluation::factory().for_workspace(&workspace).create().await?;

    app.post(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&user)
        .attach(
            "resume_file",
            Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
        )
        .await
        .assert_invalid(&["evaluation"]);

    assert_eq!(Evaluation::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn authorizes_workspace_create_evaluation_properly(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let queue = queue::fake();

    let unauthorized = User::factory().create().await?;
    let authorized = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let workspace = Workspace::factory().for_user(&authorized).create().await?;

    for actor in [&unauthorized, &admin] {
        app.post(format!("/dashboard/workspaces/{}", workspace.id))
            .acting_as(actor)
            .attach(
                "resume_file",
                Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
            )
            .await
            .assert_forbidden();
    }

    queue.assert_nothing_pushed();
    let files: Vec<String> = disk.all_files("resumes/tmp").try_collect().await?;
    assert!(files.is_empty());

    app.post(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&authorized)
        .attach(
            "resume_file",
            Attachment::from_path("tests/fixtures/evaluations/sample-resume.pdf"),
        )
        .await
        .assert_redirect();

    queue.assert_pushed_times::<EvaluateJob>(1);
    let files: Vec<String> = disk.all_files("resumes/tmp").try_collect().await?;
    assert_eq!(files.len(), 1);
    Ok(())
}

#[laravel::test]
async fn authorizes_workspace_deletion_properly(app: Application) -> laravel::Result<()> {
    let unauthorized = User::factory().create().await?;
    let authorized = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let workspace = Workspace::factory().for_user(&authorized).create().await?;

    for actor in [&unauthorized, &admin] {
        app.delete(format!("/dashboard/workspaces/{}", workspace.id))
            .acting_as(actor)
            .await
            .assert_forbidden();
    }
    app.assert_model_exists(&workspace).await;

    app.delete(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&authorized)
        .await
        .assert_redirect();
    app.assert_model_missing(&workspace).await;
    Ok(())
}

#[laravel::test]
async fn authorizes_workspace_update_properly(app: Application) -> laravel::Result<()> {
    let unauthorized = User::factory().create().await?;
    let authorized = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let workspace = Workspace::factory().for_user(&authorized).create().await?;

    for actor in [&unauthorized, &admin] {
        app.patch(format!("/dashboard/workspaces/{}", workspace.id))
            .acting_as(actor)
            .form([("workspace_name", "new name")])
            .await
            .assert_forbidden();
    }

    app.patch(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&authorized)
        .form([("workspace_name", "new name")])
        .await
        .assert_redirect();

    assert_eq!(Workspace::find_or_fail(workspace.id).await?.name, "new name");
    Ok(())
}

#[laravel::test]
async fn authorizes_workspace_show_properly(app: Application) -> laravel::Result<()> {
    let unauthorized = User::factory().create().await?;
    let authorized = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let workspace = Workspace::factory().for_user(&authorized).create().await?;

    for actor in [&unauthorized, &admin] {
        app.get(format!("/dashboard/workspaces/{}", workspace.id))
            .acting_as(actor)
            .await
            .assert_forbidden();
    }

    app.get(format!("/dashboard/workspaces/{}", workspace.id))
        .acting_as(&authorized)
        .await
        .assert_ok();
    Ok(())
}
