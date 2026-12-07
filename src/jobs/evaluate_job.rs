use std::path::Path;

use laravel::http::client::{self, Attachment};
use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::storage;
use serde_json::Value;

use crate::config::services::EvalService;
use crate::models::{Evaluation, EvaluationStatus};

#[derive(Queueable)]
pub struct EvaluateJob {
    pub resume_file_path: String,
    pub job_description: Option<String>,
    pub evaluation_id: i64,
}

#[job]
impl EvaluateJob {
    pub async fn handle(self) -> laravel::Result<()> {
        let mut evaluation = Evaluation::find_or_fail(self.evaluation_id).await?;
        let bytes = storage::disk("local")?
            .get_with_limit(&self.resume_file_path, 32 * 1024 * 1024)
            .await?;

        let filename = Path::new(&self.resume_file_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("resume.pdf")
            .to_string();

        let app_config = laravel::config();
        let config = app_config.section::<EvalService>();
        let endpoint = format!("{}/evaluate", config.url.trim_end_matches('/'));

        let mut request = client::post(&endpoint)
            .timeout(config.timeout)
            .accept_json()
            .attach("resume_file", Attachment::from_data(bytes, filename));

        if let Some(ref jd) = self.job_description {
            request = request.form([("job_description", jd.as_str())]);
        }

        let response = match request.await {
            Ok(response) => response,
            Err(_) => {
                update!(evaluation {
                    resume_file_path: self.resume_file_path,
                    resume_text: Some(String::new()),
                    status: EvaluationStatus::Failed,
                    evaluation_data: None::<Value>,
                    failure_reason: Some("Evaluation service seems to be down.".to_string()),
                })
                .await?;
                return Ok(());
            }
        };

        let payload: Option<Value> = response.json().ok();
        let resume_text = payload
            .as_ref()
            .and_then(|data| data.get("resume_text"))
            .and_then(|text| text.as_str())
            .map(ToOwned::to_owned);

        if response.failed() {
            update!(evaluation {
                resume_file_path: self.resume_file_path,
                resume_text: resume_text,
                status: EvaluationStatus::Failed,
                failure_reason: Some(
                    "Evaluation Service was unable to process your request.".to_string(),
                ),
                evaluation_data: payload,
            })
            .await?;
        } else {
            update!(evaluation {
                resume_file_path: self.resume_file_path,
                resume_text: resume_text,
                status: EvaluationStatus::Completed,
                failure_reason: None::<String>,
                evaluation_data: payload,
            })
            .await?;
        }

        Ok(())
    }
}
