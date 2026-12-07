use laravel::http::UploadedFile;
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::invalid;
use laravel::view::View;

use crate::actions::retry_evaluation;
use crate::jobs::EvaluateJob;
use crate::models::{Evaluation, EvaluationStatus, User, Workspace, WorkspacePolicy};
use crate::support::practice_allows_job_listing;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWorkspaceEvaluationInput {
    #[validate(required, file, extensions("pdf", "doc", "docx", "txt"), max_kilobytes(10240))]
    pub resume_file: UploadedFile,
    pub job_listing_id: Option<i64>,
    pub job_description: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    workspace: Workspace,
    mut evaluation: Evaluation,
) -> laravel::Result<View> {
    user.authorize(WorkspacePolicy::view, &workspace).await?;

    evaluation.load(Evaluation::job_listing).await?;

    let evaluations = Evaluation::query()
        .filter(Evaluation::workspace_id.eq(workspace.id))
        .with(Evaluation::job_listing)
        .latest(Evaluation::id)
        .get()
        .await?;

    Ok(view(
        "dashboard.workspaces.evaluations.show",
        data! {
            workspace,
            evaluation,
            evaluations,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    workspace: Workspace,
    Valid(form): Valid<StoreWorkspaceEvaluationInput>,
) -> laravel::Result<Redirect> {
    user.authorize(WorkspacePolicy::update, &workspace).await?;

    if workspace.has_processing_evaluations().await? {
        invalid!(evaluation => "An evaluation is already processing. Wait for it to complete.");
    }

    let practice_job_listing = match form.job_listing_id {
        Some(listing_id) => {
            let Some(found) = practice_allows_job_listing(&user, listing_id).await? else {
                invalid!(job_listing_id => "That job listing is no longer available. Choose another job context.");
            };
            Some(found)
        }
        None => None,
    };

    let job_description = practice_job_listing
        .as_ref()
        .map(|jl| jl.description.clone())
        .or(form.job_description.clone());

    let resume_file_path = form.resume_file.store("resumes/tmp").await?;

    let evaluation = create!(Evaluation {
        workspace_id: Some(workspace.id),
        submission_id: None::<i64>,
        resume_file_path: resume_file_path.clone(),
        job_listing_id: practice_job_listing.as_ref().map(|jl| jl.id),
        job_description_text: job_description.clone(),
        status: EvaluationStatus::Processing,
    })
    .await?;

    EvaluateJob {
        resume_file_path,
        job_description,
        evaluation_id: evaluation.id,
    }
    .dispatch()
    .await?;

    let all_evals = Evaluation::query()
        .filter(Evaluation::workspace_id.eq(workspace.id))
        .order_by(Evaluation::id.desc())
        .get()
        .await?;

    if all_evals.len() > 5 {
        let disk = storage::disk("local")?;
        let mut stale_ids = Vec::new();
        for stale in all_evals.into_iter().skip(5) {
            if !stale.resume_file_path.is_empty() {
                disk.delete(&stale.resume_file_path).await?;
            }
            stale_ids.push(stale.id);
        }
        if !stale_ids.is_empty() {
            Evaluation::query()
                .filter(Evaluation::id.is_in(stale_ids))
                .delete()
                .await?;
        }
    }

    let mut redirect = redirect!(show, &workspace, &evaluation);
    if practice_job_listing.is_none()
        && let Some(jd) = form.job_description
    {
        redirect = redirect.with("job_description", jd);
    }
    if let Some(jl) = practice_job_listing {
        redirect = redirect.with("job_listing_id", jl.id);
    }

    Ok(redirect)
}

pub async fn status(
    Authenticated(user): Authenticated<User>,
    workspace: Workspace,
    evaluation: Evaluation,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(WorkspacePolicy::view, &workspace).await?;

    let reload_url = route!(show, &workspace, &evaluation)?;
    Ok(Json(serde_json::json!({
        "status": evaluation.status,
        "reloadUrl": reload_url,
    })))
}

pub async fn retry(
    Authenticated(user): Authenticated<User>,
    workspace: Workspace,
    evaluation: Evaluation,
) -> laravel::Result<Redirect> {
    user.authorize(WorkspacePolicy::update, &workspace).await?;

    let evaluation = retry_evaluation(evaluation).await?;

    Ok(redirect!(show, &workspace, &evaluation))
}
