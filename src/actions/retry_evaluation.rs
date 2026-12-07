use laravel::model::update;
use laravel::validation::invalid;

use crate::jobs::EvaluateJob;
use crate::models::{Evaluation, EvaluationStatus, Workspace};

pub async fn ensure_can_retry(evaluation: &Evaluation) -> laravel::Result<()> {
    if let Some(workspace_id) = evaluation.workspace_id {
        let workspace = Workspace::find_or_fail(workspace_id).await?;
        if workspace.has_processing_evaluations().await? {
            invalid!(evaluation => "An evaluation is already processing. Wait for it to complete.");
        }
        return Ok(());
    }

    if evaluation.submission_id.is_some() {
        if evaluation.status == EvaluationStatus::Processing {
            invalid!(evaluation => "This evaluation is already processing.");
        }
        return Ok(());
    }

    invalid!(evaluation => "This evaluation cannot be retried.");
}

pub async fn retry_evaluation(mut evaluation: Evaluation) -> laravel::Result<Evaluation> {
    ensure_can_retry(&evaluation).await?;

    let resume_file_path = evaluation.resume_file_path.clone();
    let job_description = evaluation.job_description_text.clone();
    let evaluation_id = evaluation.id;

    update!(evaluation {
        status: EvaluationStatus::Processing,
        failure_reason: None::<String>,
    })
    .await?;

    EvaluateJob {
        resume_file_path,
        job_description,
        evaluation_id,
    }
    .dispatch()
    .await?;

    Ok(evaluation)
}
