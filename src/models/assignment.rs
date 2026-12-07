use laravel::auth::policy;
use laravel::db::{Builder, Condition};
use laravel::model::{
    BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, join_row, model,
};
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{
    AssigneeScope, JobListing, JobListingClaim, JobListingSource, Module, ModuleGroup,
    ModuleJobListingScope, ModuleMembership, ModuleMembershipStatus, RoleInModule, Submission,
    User,
};

#[join_row(table = "assignment_allowed_job_listings")]
pub struct AssignmentAllowedJobListingPivot {
    pub capacity: Option<i64>,
}

#[join_row(table = "assignment_assignees")]
pub struct AssignmentAssigneePivot {
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClaimableJobListing {
    pub id: i64,
    pub module_id: i64,
    pub name: String,
    pub description: String,
    pub created_at: Timestamp,
    pub capacity: Option<i64>,
    pub claims_count: i64,
}

impl ClaimableJobListing {
    pub fn is_full(&self) -> bool {
        self.capacity.is_some_and(|cap| self.claims_count >= cap)
    }
}

#[model]
pub struct Assignment {
    pub id: i64,
    pub module_id: i64,
    pub created_by_user_id: i64,
    pub title: String,
    pub description: Option<String>,
    pub due_date: Option<Timestamp>,
    pub assignee_scope: AssigneeScope,
    pub module_group_id: Option<i64>,
    pub job_listing_source: JobListingSource,
    pub module_job_listing_scope: Option<ModuleJobListingScope>,
    #[default]
    pub allow_resubmission: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub module: BelongsTo<Module>,
    #[belongs_to(foreign_key = "created_by_user_id")]
    pub creator: BelongsTo<User>,
    #[belongs_to(foreign_key = "module_group_id")]
    pub group: BelongsTo<Option<ModuleGroup>>,
    #[belongs_to_many]
    pub job_listings: BelongsToMany<JobListing, AssignmentAllowedJobListingPivot>,
    #[belongs_to_many]
    pub all_assignees: BelongsToMany<User, AssignmentAssigneePivot>,
    #[has_many]
    pub assignment_assignees: HasMany<AssignmentAssignee>,
    #[has_many]
    pub assignment_allowed_job_listings: HasMany<AssignmentAllowedJobListing>,
    #[has_many]
    pub claims: HasMany<JobListingClaim>,
    #[has_many]
    pub submissions: HasMany<Submission>,
}

impl Assignment {
    pub fn uses_module_listings(&self) -> bool {
        self.job_listing_source != JobListingSource::External
    }

    pub fn requires_claim(&self) -> bool {
        self.job_listing_source == JobListingSource::Module
    }

    pub fn is_past_due(&self) -> bool {
        self.due_date.is_some_and(|due| due < laravel::now().into())
    }

    pub fn given_to_condition(user: &User) -> Condition {
        let active_module_ids = ModuleMembership::query()
            .filter(
                ModuleMembership::user_id.eq(user.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
            )
            .select_column(ModuleMembership::module_id);

        let user_group_ids = ModuleMembership::query()
            .filter(
                ModuleMembership::user_id.eq(user.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                    & ModuleMembership::module_group_id.is_not_null(),
            )
            .select_column(ModuleMembership::module_group_id);

        let selected_assignment_ids = AssignmentAssignee::query()
            .filter(AssignmentAssignee::user_id.eq(user.id))
            .select_column(AssignmentAssignee::assignment_id);

        Assignment::module_id.is_in(active_module_ids)
            & (Assignment::assignee_scope.eq(AssigneeScope::Everyone)
                | (Assignment::assignee_scope.eq(AssigneeScope::Group)
                    & Assignment::module_group_id.is_in(user_group_ids))
                | (Assignment::assignee_scope.eq(AssigneeScope::Selected)
                    & Assignment::id.is_in(selected_assignment_ids)))
    }

    pub fn given_to(query: Builder<Assignment>, user: &User) -> Builder<Assignment> {
        query.filter(Self::given_to_condition(user))
    }

    pub async fn claimable_job_listings(&self) -> laravel::Result<Vec<ClaimableJobListing>> {
        if !self.uses_module_listings() {
            return Ok(Vec::new());
        }

        let listings = match self.module_job_listing_scope {
            Some(ModuleJobListingScope::Selected) => {
                let allowed = AssignmentAllowedJobListing::query()
                    .filter(AssignmentAllowedJobListing::assignment_id.eq(self.id))
                    .get()
                    .await?;
                if allowed.is_empty() {
                    return Ok(Vec::new());
                }
                let allowed_ids: Vec<i64> = allowed.iter().map(|a| a.job_listing_id).collect();
                let cap_by_id: std::collections::HashMap<i64, Option<i64>> = allowed
                    .into_iter()
                    .map(|a| (a.job_listing_id, a.capacity))
                    .collect();

                JobListing::query()
                    .filter(
                        JobListing::module_id.eq(self.module_id)
                            & JobListing::id.is_in(allowed_ids),
                    )
                    .order_by(JobListing::name)
                    .get()
                    .await?
                    .into_iter()
                    .map(|jl| {
                        let cap = cap_by_id.get(&jl.id).copied().flatten();
                        (jl, cap)
                    })
                    .collect::<Vec<_>>()
            }
            _ => JobListing::query()
                .filter(JobListing::module_id.eq(self.module_id))
                .order_by(JobListing::name)
                .get()
                .await?
                .into_iter()
                .map(|jl| (jl, None))
                .collect::<Vec<_>>(),
        };

        let claims = JobListingClaim::query()
            .filter(JobListingClaim::assignment_id.eq(self.id))
            .get()
            .await?;

        let mut counts = std::collections::HashMap::<i64, i64>::new();
        for claim in claims {
            *counts.entry(claim.job_listing_id).or_default() += 1;
        }

        Ok(listings
            .into_iter()
            .map(|(jl, capacity)| ClaimableJobListing {
                id: jl.id,
                module_id: jl.module_id,
                name: jl.name,
                description: jl.description,
                created_at: jl.created_at,
                capacity,
                claims_count: counts.get(&jl.id).copied().unwrap_or(0),
            })
            .collect())
    }

    pub async fn roster(&self) -> laravel::Result<Vec<User>> {
        let student_ids = match self.assignee_scope {
            AssigneeScope::Everyone => ModuleMembership::query()
                .filter(
                    ModuleMembership::module_id.eq(self.module_id)
                        & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                        & ModuleMembership::role_in_module.eq(RoleInModule::Student),
                )
                .pluck(ModuleMembership::user_id)
                .await?,
            AssigneeScope::Group => {
                let Some(group_id) = self.module_group_id else {
                    return Ok(Vec::new());
                };
                ModuleMembership::query()
                    .filter(
                        ModuleMembership::module_id.eq(self.module_id)
                            & ModuleMembership::module_group_id.eq(group_id)
                            & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                            & ModuleMembership::role_in_module.eq(RoleInModule::Student),
                    )
                    .pluck(ModuleMembership::user_id)
                    .await?
            }
            AssigneeScope::Selected => {
                let active_member_ids = ModuleMembership::query()
                    .filter(
                        ModuleMembership::module_id.eq(self.module_id)
                            & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
                    )
                    .select_column(ModuleMembership::user_id);

                AssignmentAssignee::query()
                    .filter(
                        AssignmentAssignee::assignment_id.eq(self.id)
                            & AssignmentAssignee::user_id.is_in(active_member_ids),
                    )
                    .pluck(AssignmentAssignee::user_id)
                    .await?
            }
        };

        if student_ids.is_empty() {
            return Ok(Vec::new());
        }

        User::query()
            .filter(User::id.is_in(student_ids))
            .order_by(User::last_name)
            .order_by(User::first_name)
            .get()
            .await
    }

    pub async fn claim_for(&self, user: &User) -> laravel::Result<Option<JobListingClaim>> {
        JobListingClaim::query()
            .filter(
                JobListingClaim::assignment_id.eq(self.id) & JobListingClaim::user_id.eq(user.id),
            )
            .first()
            .await
    }

    pub async fn submission_for(&self, user: &User) -> laravel::Result<Option<Submission>> {
        Submission::query()
            .filter(Submission::assignment_id.eq(self.id) & Submission::user_id.eq(user.id))
            .first()
            .await
    }
}

pub struct AssignmentPolicy;

#[policy]
impl AssignmentPolicy {
    pub fn view_any(_user: &User) -> bool {
        false
    }

    pub async fn view(user: &User, assignment: &Assignment) -> laravel::Result<bool> {
        Ok(user.is_global_admin()
            || user.is_instructor_in_module(assignment.module_id).await?
            || user.is_given_assignment(assignment.id).await?)
    }

    pub async fn submit(user: &User, assignment: &Assignment) -> laravel::Result<bool> {
        Ok(user.is_global_admin()
            || user.is_instructor_in_module(assignment.module_id).await?
            || user.is_given_assignment(assignment.id).await?)
    }

    pub async fn claim(user: &User, assignment: &Assignment) -> laravel::Result<bool> {
        if !assignment.uses_module_listings() {
            return Ok(false);
        }

        let is_student = ModuleMembership::query()
            .filter(
                ModuleMembership::module_id.eq(assignment.module_id)
                    & ModuleMembership::user_id.eq(user.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                    & ModuleMembership::role_in_module.eq(RoleInModule::Student),
            )
            .exists()
            .await?;

        Ok(is_student && user.is_given_assignment(assignment.id).await?)
    }

    pub async fn create(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(module.id).await?)
    }

    pub async fn update(user: &User, assignment: &Assignment) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(assignment.module_id).await?)
    }

    pub async fn delete(user: &User, assignment: &Assignment) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(assignment.module_id).await?)
    }

    pub async fn see_all_assignment_details(
        user: &User,
        assignment: &Assignment,
    ) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(assignment.module_id).await?)
    }
}

#[factory(Assignment)]
pub struct AssignmentFactory;

impl AssignmentFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Assignment> {
        create!(Assignment {
            module: Module::factory(),
            creator: User::factory(),
            title: fake.sentence(),
            description: fake.paragraph(),
            assignee_scope: AssigneeScope::Everyone,
            job_listing_source: JobListingSource::External,
            allow_resubmission: false,
        })
    }

    pub fn for_module(self, module: &Module) -> Self {
        let module_id = module.id;
        let creator_id = module.created_by_user_id;
        self.state(move |assignment, _| {
            assignment
                .module_id(module_id)
                .created_by_user_id(creator_id)
        })
    }
}

#[model]
pub struct AssignmentAssignee {
    pub id: i64,
    pub assignment_id: i64,
    pub user_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub assignment: BelongsTo<Assignment>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct AssignmentAllowedJobListing {
    pub id: i64,
    pub assignment_id: i64,
    pub job_listing_id: i64,
    pub capacity: Option<i64>,

    #[belongs_to]
    pub assignment: BelongsTo<Assignment>,
    #[belongs_to]
    pub job_listing: BelongsTo<JobListing>,
}
