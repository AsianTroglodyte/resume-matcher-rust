use laravel::auth::policy;
use laravel::model::{BelongsTo, Faker, HasOne, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Assignment, Evaluation, User};

#[model]
pub struct Submission {
    pub id: i64,
    pub user_id: i64,
    pub assignment_id: i64,
    pub assignment_version: i64,
    pub due_date_snapshot: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub assignment: BelongsTo<Assignment>,
    #[has_one]
    pub evaluation: HasOne<Option<Evaluation>>,
}

pub struct SubmissionPolicy;

#[policy]
impl SubmissionPolicy {
    pub async fn view(user: &User, submission: &Submission) -> laravel::Result<bool> {
        if submission.user_id == user.id || user.is_global_admin() {
            return Ok(true);
        }

        let assignment = Assignment::find_or_fail(submission.assignment_id).await?;
        user.is_instructor_in_module(assignment.module_id).await
    }
}

#[factory(Submission)]
pub struct SubmissionFactory;

impl SubmissionFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Submission> {
        create!(Submission {
            user: User::factory(),
            assignment: Assignment::factory(),
            assignment_version: 1,
        })
    }

    pub fn for_assignment(self, assignment: &Assignment) -> Self {
        let assignment_id = assignment.id;
        let due_date_snapshot = assignment.due_date;
        self.state(move |submission, _| {
            submission
                .assignment_id(assignment_id)
                .due_date_snapshot(due_date_snapshot)
        })
    }

    pub fn for_user(self, user: &User) -> Self {
        let user_id = user.id;
        self.state(move |submission, _| submission.user_id(user_id))
    }
}
