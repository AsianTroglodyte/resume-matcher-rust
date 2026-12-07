use laravel::auth::policy;
use laravel::model::{
    BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model,
};
use laravel::time::Timestamp;

use crate::models::{
    Assignment, AssignmentAllowedJobListing, AssignmentAllowedJobListingPivot, JobListingSource,
    Module, ModuleJobListingScope, User,
};

#[model]
pub struct JobListing {
    pub id: i64,
    pub module_id: i64,
    pub name: String,
    pub description: String,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub module: BelongsTo<Module>,
    #[belongs_to_many]
    pub assignments: BelongsToMany<Assignment, AssignmentAllowedJobListingPivot>,
    #[has_many]
    pub claims: HasMany<JobListingClaim>,
}

pub struct JobListingPolicy;

#[policy]
impl JobListingPolicy {
    pub fn view_any(_user: &User) -> bool {
        false
    }

    pub async fn view(user: &User, job_listing: &JobListing) -> laravel::Result<bool> {
        if user.is_global_admin() || user.is_instructor_in_module(job_listing.module_id).await? {
            return Ok(true);
        }

        let allowed_assignment_ids = AssignmentAllowedJobListing::query()
            .filter(AssignmentAllowedJobListing::job_listing_id.eq(job_listing.id))
            .select_column(AssignmentAllowedJobListing::assignment_id);

        Assignment::query()
            .filter(
                Assignment::module_id.eq(job_listing.module_id)
                    & Assignment::job_listing_source.ne(JobListingSource::External)
                    & Assignment::given_to_condition(user)
                    & (Assignment::module_job_listing_scope.eq(ModuleJobListingScope::All)
                        | (Assignment::module_job_listing_scope
                            .eq(ModuleJobListingScope::Selected)
                            & Assignment::id.is_in(allowed_assignment_ids))),
            )
            .exists()
            .await
    }

    pub async fn create(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(module.id).await?)
    }

    pub async fn update(user: &User, job_listing: &JobListing) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(job_listing.module_id).await?)
    }

    pub async fn delete(user: &User, job_listing: &JobListing) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(job_listing.module_id).await?)
    }
}

#[factory(JobListing)]
pub struct JobListingFactory;

impl JobListingFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<JobListing> {
        create!(JobListing {
            module: Module::factory(),
            name: format!("{} Engineer", fake.word()),
            description: fake.paragraph(),
        })
    }

    pub fn for_module(self, module: &Module) -> Self {
        let module_id = module.id;
        self.state(move |listing, _| listing.module_id(module_id))
    }
}

#[model]
pub struct JobListingClaim {
    pub id: i64,
    pub assignment_id: i64,
    pub job_listing_id: i64,
    pub user_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub assignment: BelongsTo<Assignment>,
    #[belongs_to]
    pub job_listing: BelongsTo<JobListing>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[factory(JobListingClaim)]
pub struct JobListingClaimFactory;

impl JobListingClaimFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<JobListingClaim> {
        create!(JobListingClaim {
            assignment: Assignment::factory(),
            job_listing: JobListing::factory(),
            user: User::factory(),
        })
    }

    pub fn on(self, assignment: &Assignment, listing: &JobListing) -> Self {
        let assignment_id = assignment.id;
        let listing_id = listing.id;
        self.state(move |claim, _| {
            claim
                .assignment_id(assignment_id)
                .job_listing_id(listing_id)
        })
    }

    pub fn by(self, user: &User) -> Self {
        let user_id = user.id;
        self.state(move |claim, _| claim.user_id(user_id))
    }
}
