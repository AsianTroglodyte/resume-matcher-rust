use laravel::http::UploadedFile;
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::invalid;
use laravel::view::View;

use crate::actions::retry_evaluation;
use crate::http::handlers::module_assignments;
use crate::jobs::EvaluateJob;
use crate::models::{
    Assignment, AssignmentPolicy, Evaluation, EvaluationStatus, JobListing, Module, Submission,
    SubmissionPolicy, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSubmissionInput {
    #[validate(required, file, extensions("pdf", "doc", "docx", "txt"), max_kilobytes(10240))]
    pub resume_file: UploadedFile,
    pub job_description: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
    Valid(form): Valid<StoreSubmissionInput>,
) -> laravel::Result<Redirect> {
    user.authorize(AssignmentPolicy::submit, &assignment)
        .await?;

    if assignment.is_past_due() {
        invalid!(submission => "The due date for this assignment has passed.");
    }

    if assignment.submission_for(&user).await?.is_some() {
        invalid!(submission => "You have already submitted to this assignment.");
    }

    let claimed_listing = if assignment.uses_module_listings() {
        match assignment.claim_for(&user).await? {
            Some(claim) => JobListing::find(claim.job_listing_id).await?,
            None => None,
        }
    } else {
        None
    };

    if assignment.requires_claim() && claimed_listing.is_none() {
        invalid!(submission => "Claim a job listing before submitting.");
    }

    let job_description = claimed_listing
        .as_ref()
        .map(|jl| jl.description.clone())
        .or(form.job_description);

    let resume_file_path = form.resume_file.store("resumes/tmp").await?;

    let submission = create!(Submission {
        user_id: user.id,
        assignment_id: assignment.id,
        assignment_version: 1,
        due_date_snapshot: assignment.due_date,
    })
    .await?;

    let evaluation = create!(Evaluation {
        workspace_id: None::<i64>,
        submission_id: Some(submission.id),
        resume_file_path: resume_file_path.clone(),
        job_listing_id: claimed_listing.as_ref().map(|jl| jl.id),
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

    Ok(redirect!(show, &module, &assignment, &submission))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
) -> laravel::Result<Redirect> {
    user.authorize(AssignmentPolicy::submit, &assignment)
        .await?;

    let Some(submission) = assignment.submission_for(&user).await? else {
        return Ok(redirect!(module_assignments::show, &module, &assignment));
    };

    if let Some(evaluation) = Evaluation::query()
        .filter(Evaluation::submission_id.eq(submission.id))
        .first()
        .await?
    {
        if !evaluation.resume_file_path.is_empty() {
            storage::disk("local")?
                .delete(&evaluation.resume_file_path)
                .await?;
        }
        evaluation.delete().await?;
    }

    submission.delete().await?;

    Ok(redirect!(module_assignments::show, &module, &assignment))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
    mut submission: Submission,
) -> laravel::Result<View> {
    user.authorize(SubmissionPolicy::view, &submission).await?;

    submission
        .load((
            Submission::user,
            Submission::evaluation.with(Evaluation::job_listing),
        ))
        .await?;

    let can_retry = submission.user_id == user.id;

    Ok(view(
        "dashboard.modules.assignments.submissions.show",
        data! {
            module,
            assignment,
            submission,
            can_retry,
        },
    ))
}

pub async fn status(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
    submission: Submission,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(SubmissionPolicy::view, &submission).await?;

    let evaluation = Evaluation::query()
        .filter(Evaluation::submission_id.eq(submission.id))
        .first()
        .await?
        .or_abort(404)?;

    let reload_url = route!(show, &module, &assignment, &submission)?;

    Ok(Json(serde_json::json!({
        "status": evaluation.status,
        "reloadUrl": reload_url,
    })))
}

pub async fn retry(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
    submission: Submission,
) -> laravel::Result<Redirect> {
    if submission.user_id != user.id {
        laravel::abort!(403);
    }

    let evaluation = Evaluation::query()
        .filter(Evaluation::submission_id.eq(submission.id))
        .first()
        .await?
        .or_abort(404)?;

    retry_evaluation(evaluation).await?;

    Ok(redirect!(show, &module, &assignment, &submission))
}
