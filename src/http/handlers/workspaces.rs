use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::view::View;

use crate::models::{Evaluation, User, Workspace, WorkspacePolicy};
use crate::support::practice_job_contexts;

#[laravel::input]
#[validate(authenticated)]
pub struct WorkspaceNameInput {
    #[validate(required, min_length(3), max_length(255))]
    pub workspace_name: String,
}

#[laravel::auth::page(home)]
pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    let workspaces = Workspace::query()
        .filter(Workspace::user_id.eq(user.id))
        .latest(Workspace::updated_at)
        .get()
        .await?;

    Ok(view("dashboard.workspaces.index", data! { workspaces }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<WorkspaceNameInput>,
) -> laravel::Result<Redirect> {
    create!(Workspace {
        name: form.workspace_name,
        user_id: user.id,
    })
    .await?;

    Ok(redirect!(index))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    workspace: Workspace,
) -> laravel::Result<View> {
    user.authorize(WorkspacePolicy::view, &workspace).await?;

    let evaluations = Evaluation::query()
        .filter(Evaluation::workspace_id.eq(workspace.id))
        .with(Evaluation::job_listing)
        .latest(Evaluation::id)
        .get()
        .await?;

    let contexts = practice_job_contexts(&user).await?;
    let has_processing = workspace.has_processing_evaluations().await?;

    Ok(view(
        "dashboard.workspaces.show",
        data! {
            workspace,
            evaluations,
            practice_job_contexts => contexts,
            has_processing,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut workspace: Workspace,
    Valid(form): Valid<WorkspaceNameInput>,
) -> laravel::Result<Redirect> {
    user.authorize(WorkspacePolicy::update, &workspace).await?;

    update!(workspace {
        name: form.workspace_name,
    })
    .await?;

    Ok(redirect!(show, &workspace))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    workspace: Workspace,
) -> laravel::Result<Redirect> {
    user.authorize(WorkspacePolicy::delete, &workspace).await?;

    let evaluations = Evaluation::query()
        .filter(Evaluation::workspace_id.eq(workspace.id))
        .get()
        .await?;

    let disk = storage::disk("local")?;
    for evaluation in evaluations {
        if !evaluation.resume_file_path.is_empty() {
            disk.delete(&evaluation.resume_file_path).await?;
        }
        evaluation.delete().await?;
    }

    workspace.delete().await?;

    Ok(redirect!(index))
}

pub async fn test_pending(
    Authenticated(user): Authenticated<User>,
    workspace: Workspace,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(WorkspacePolicy::view, &workspace).await?;

    let has_pending = workspace.has_processing_evaluations().await?;

    Ok(Json(serde_json::json!({ "hasPendingEvaluation": has_pending })))
}
