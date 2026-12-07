use laravel::auth::policy;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Evaluation, EvaluationStatus, User};

#[model]
pub struct Workspace {
    pub id: i64,
    pub name: String,
    pub user_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub evaluations: HasMany<Evaluation>,
}

impl Workspace {
    pub async fn has_processing_evaluations(&self) -> laravel::Result<bool> {
        Evaluation::query()
            .filter(
                Evaluation::workspace_id.eq(self.id)
                    & Evaluation::status.eq(EvaluationStatus::Processing),
            )
            .exists()
            .await
    }
}

pub struct WorkspacePolicy;

#[policy]
impl WorkspacePolicy {
    pub fn view(user: &User, workspace: &Workspace) -> bool {
        user.id == workspace.user_id
    }

    pub fn update(user: &User, workspace: &Workspace) -> bool {
        user.id == workspace.user_id
    }

    pub fn delete(user: &User, workspace: &Workspace) -> bool {
        user.id == workspace.user_id
    }
}

#[factory(Workspace)]
pub struct WorkspaceFactory;

impl WorkspaceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Workspace> {
        create!(Workspace {
            name: format!("Workspace {}", fake.word()),
            user: User::factory(),
        })
    }

    pub fn for_user(self, user: &User) -> Self {
        let user_id = user.id;
        self.state(move |workspace, _| workspace.user_id(user_id))
    }
}
