use app::jobs::EvaluateJob;
use app::models::{Evaluation, EvaluationStatus};
use laravel::http::client;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn evaluate_job_goes_through(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _http = client::fake().with(
        "*evaluate",
        json!({
            "resume_text": "Extracted resume...",
            "match_percent": 80,
            "evaluation_data": null
        }),
    );

    let evaluation = Evaluation::factory().create().await?;
    let bytes = std::fs::read("tests/fixtures/evaluations/sample-resume.pdf")?;
    storage::disk("local")?
        .put("resumes/tmp/sample-resume.pdf", bytes)
        .await?;

    app.job(EvaluateJob {
        resume_file_path: "resumes/tmp/sample-resume.pdf".to_string(),
        job_description: Some("test job description".to_string()),
        evaluation_id: evaluation.id,
    })
    .await
    .assert_succeeded();

    let updated = Evaluation::find_or_fail(evaluation.id).await?;
    assert_eq!(updated.status, EvaluationStatus::Completed);
    assert_eq!(updated.resume_text.as_deref(), Some("Extracted resume..."));
    Ok(())
}

#[laravel::test]
async fn evaluate_job_handles_failed_connection(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _http = client::fake().with("*evaluate", client::failed_connection());

    let evaluation = Evaluation::factory().create().await?;
    let bytes = std::fs::read("tests/fixtures/evaluations/sample-resume.pdf")?;
    storage::disk("local")?
        .put("resumes/tmp/sample-resume.pdf", bytes)
        .await?;

    app.job(EvaluateJob {
        resume_file_path: "resumes/tmp/sample-resume.pdf".to_string(),
        job_description: Some("test job description".to_string()),
        evaluation_id: evaluation.id,
    })
    .await
    .assert_succeeded();

    let updated = Evaluation::find_or_fail(evaluation.id).await?;
    assert_eq!(updated.status, EvaluationStatus::Failed);
    assert_eq!(
        updated.failure_reason.as_deref(),
        Some("Evaluation service seems to be down.")
    );
    assert_eq!(updated.resume_text.as_deref(), Some(""));
    assert!(updated.evaluation_data.is_none());
    Ok(())
}

#[laravel::test]
async fn evaluate_job_handles_failed_response(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _http = client::fake().with(
        "*evaluate",
        client::response()
            .status(500)
            .json(json!({ "resume_text": "partial text" })),
    );

    let evaluation = Evaluation::factory().create().await?;
    let bytes = std::fs::read("tests/fixtures/evaluations/sample-resume.pdf")?;
    storage::disk("local")?
        .put("resumes/tmp/sample-resume.pdf", bytes)
        .await?;

    app.job(EvaluateJob {
        resume_file_path: "resumes/tmp/sample-resume.pdf".to_string(),
        job_description: Some("test job description".to_string()),
        evaluation_id: evaluation.id,
    })
    .await
    .assert_succeeded();

    let updated = Evaluation::find_or_fail(evaluation.id).await?;
    assert_eq!(updated.status, EvaluationStatus::Failed);
    assert_eq!(
        updated.failure_reason.as_deref(),
        Some("Evaluation Service was unable to process your request.")
    );
    assert_eq!(updated.resume_text.as_deref(), Some("partial text"));
    assert_eq!(
        updated
            .evaluation_data
            .as_ref()
            .and_then(|v| v.get("resume_text"))
            .and_then(|v| v.as_str()),
        Some("partial text")
    );
    Ok(())
}
