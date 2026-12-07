use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{EvaluationStatus, JobListing, Submission, Workspace};

#[model]
pub struct Evaluation {
    pub id: i64,
    pub workspace_id: Option<i64>,
    pub submission_id: Option<i64>,
    pub resume_file_path: String,
    pub resume_text: Option<String>,
    pub job_listing_id: Option<i64>,
    pub job_description_text: Option<String>,
    #[default]
    pub status: EvaluationStatus,
    pub failure_reason: Option<String>,
    pub evaluation_data: Option<Value>,
    pub evaluator_version: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub workspace: BelongsTo<Option<Workspace>>,
    #[belongs_to]
    pub submission: BelongsTo<Option<Submission>>,
    #[belongs_to]
    pub job_listing: BelongsTo<Option<JobListing>>,
}

#[factory(Evaluation)]
pub struct EvaluationFactory;

impl EvaluationFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Evaluation> {
        create!(Evaluation {
            resume_file_path: format!("resumes/tmp/{}.pdf", fake.word()),
            status: EvaluationStatus::Processing,
        })
    }

    pub fn for_workspace(self, workspace: &Workspace) -> Self {
        let workspace_id = workspace.id;
        self.state(move |eval, _| eval.workspace_id(workspace_id).submission_id(None::<i64>))
    }

    pub fn for_submission(self, submission: &Submission) -> Self {
        let submission_id = submission.id;
        self.state(move |eval, _| eval.submission_id(submission_id).workspace_id(None::<i64>))
    }
}
