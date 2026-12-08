use std::collections::{HashMap, HashSet};

use crate::support::delete_resume;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil};
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::http::handlers::modules;
use crate::models::{
    AssigneeScope, Assignment, AssignmentAllowedJobListing, AssignmentAssignee, AssignmentPolicy, Evaluation,
    JobListing, JobListingClaim, JobListingSource, Module, ModuleGroup, ModuleJobListingScope, ModuleMembership,
    ModuleMembershipStatus, RoleInModule, Submission, User,
};
use crate::support::release_inaccessible_claims;

#[derive(Serialize)]
pub struct SubmissionRosterRow {
    pub user: User,
    pub submission: Option<Submission>,
    pub evaluation: Option<Evaluation>,
    pub claim_listing_name: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AssignmentInput {
    #[validate(required, min_length(3), max_length(255))]
    pub title: String,
    #[serde(default)]
    pub due_date_enabled: bool,
    pub due_date: Option<String>,
    #[validate(max_length(500))]
    pub description: Option<String>,
    pub job_listing_source: JobListingSource,
    pub module_job_listing_scope: Option<ModuleJobListingScope>,
    pub assignee_scope: AssigneeScope,
    pub module_group_id: Option<i64>,
    #[serde(default)]
    pub allow_resubmission: bool,
    #[serde(default)]
    pub job_listing_ids: Vec<i64>,
    #[serde(default)]
    pub job_listing_capacities: HashMap<String, Option<i64>>,
    #[serde(default)]
    pub assignee_ids: Vec<i64>,
}

pub async fn create_form(Authenticated(user): Authenticated<User>, module: Module) -> laravel::Result<View> {
    user.authorize(AssignmentPolicy::create, &module).await?;

    let job_listings = JobListing::query()
        .filter(JobListing::module_id.eq(module.id))
        .order_by(JobListing::name)
        .get()
        .await?;

    let assignable_members = assignable_students_in_module(module.id).await?;

    let groups = ModuleGroup::query()
        .filter(ModuleGroup::module_id.eq(module.id))
        .order_by(ModuleGroup::name)
        .get()
        .await?;

    Ok(view(
        "dashboard.modules.assignments.create",
        data! {
            module,
            job_listings,
            assignable_members,
            groups,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    module: Module,
    Valid(form): Valid<AssignmentInput>,
) -> laravel::Result<Redirect> {
    user.authorize(AssignmentPolicy::create, &module).await?;

    let due_date = parse_optional_due_date(form.due_date_enabled, form.due_date.as_deref())?;
    validate_assignment_relations(&module, &form).await?;

    let group_id = (form.assignee_scope == AssigneeScope::Group)
        .then_some(form.module_group_id)
        .flatten();

    let module_id = module.id;
    let creator_id = user.id;
    let title = form.title;
    let description = form.description;
    let assignee_scope = form.assignee_scope;
    let job_listing_source = form.job_listing_source;
    let module_job_listing_scope = form.module_job_listing_scope;
    let job_listing_ids = form.job_listing_ids;
    let job_listing_capacities = form.job_listing_capacities;
    let assignee_ids = form.assignee_ids;

    db::transaction(async move |_| {
        let assignment = create!(Assignment {
            module_id,
            created_by_user_id: creator_id,
            title,
            description,
            due_date,
            assignee_scope,
            module_group_id: group_id,
            job_listing_source,
            module_job_listing_scope,
            allow_resubmission: false,
        })
        .await?;

        sync_allowed_job_listings(assignment.id, &job_listing_ids, &job_listing_capacities).await?;
        if assignee_scope == AssigneeScope::Selected {
            sync_assignees(assignment.id, &assignee_ids).await?;
        }

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(redirect!(modules::show, &module))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    module: Module,
    mut assignment: Assignment,
) -> laravel::Result<View> {
    user.authorize(AssignmentPolicy::view, &assignment).await?;

    assignment.load(Assignment::group).await?;

    let claimable_job_listings = assignment.claimable_job_listings().await?;
    let current_claim = assignment.claim_for(&user).await?;
    let current_claim_listing = match &current_claim {
        Some(claim) => JobListing::find(claim.job_listing_id).await?,
        None => None,
    };

    let mut existing_submission = assignment.submission_for(&user).await?;
    if let Some(ref mut sub) = existing_submission {
        sub.load(Submission::evaluation).await?;
    }
    let is_past_due = assignment.is_past_due();
    let requires_claim = assignment.requires_claim();
    let uses_module_listings = assignment.uses_module_listings();
    let can_claim = user.can(AssignmentPolicy::claim, &assignment).await?;
    let can_see_all = user
        .can(AssignmentPolicy::see_all_assignment_details, &assignment)
        .await?;

    let submission_rows = if can_see_all {
        submission_rows_for(&assignment).await?
    } else {
        Vec::new()
    };

    let assignees = if assignment.assignee_scope == AssigneeScope::Selected {
        assignment.roster().await?
    } else {
        Vec::new()
    };

    Ok(view(
        "dashboard.modules.assignments.show",
        data! {
            module,
            assignment,
            claimable_job_listings,
            current_claim,
            current_claim_listing,
            existing_submission,
            is_past_due,
            requires_claim,
            uses_module_listings,
            can_claim,
            can_see_all,
            submission_rows,
            assignees,
        },
    ))
}

pub async fn edit(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
) -> laravel::Result<View> {
    user.authorize(AssignmentPolicy::update, &assignment).await?;

    let job_listings = JobListing::query()
        .filter(JobListing::module_id.eq(module.id))
        .order_by(JobListing::name)
        .get()
        .await?;

    let assignable_members = assignable_students_in_module(module.id).await?;
    let groups = ModuleGroup::query()
        .filter(ModuleGroup::module_id.eq(module.id))
        .order_by(ModuleGroup::name)
        .get()
        .await?;

    let allowed = AssignmentAllowedJobListing::query()
        .filter(AssignmentAllowedJobListing::assignment_id.eq(assignment.id))
        .get()
        .await?;
    let selected_listing_ids: Vec<i64> = allowed.iter().map(|a| a.job_listing_id).collect();
    let selected_capacities: HashMap<String, Option<i64>> = allowed
        .into_iter()
        .map(|a| (a.job_listing_id.to_string(), a.capacity))
        .collect();

    let selected_assignee_ids = AssignmentAssignee::query()
        .filter(AssignmentAssignee::assignment_id.eq(assignment.id))
        .pluck(AssignmentAssignee::user_id)
        .await?;

    let selected_assignees = if selected_assignee_ids.is_empty() {
        Vec::new()
    } else {
        User::query()
            .filter(User::id.is_in(selected_assignee_ids.clone()))
            .order_by(User::last_name)
            .order_by(User::first_name)
            .get()
            .await?
    };

    Ok(view(
        "dashboard.modules.assignments.edit",
        data! {
            module,
            assignment,
            job_listings,
            assignable_members,
            groups,
            selected_listing_ids,
            selected_capacities,
            selected_assignee_ids,
            selected_assignees,
        },
    ))
}

pub async fn update_assignment(
    Authenticated(user): Authenticated<User>,
    module: Module,
    mut assignment: Assignment,
    Valid(form): Valid<AssignmentInput>,
) -> laravel::Result<Redirect> {
    user.authorize(AssignmentPolicy::update, &assignment).await?;

    let due_date = parse_optional_due_date(form.due_date_enabled, form.due_date.as_deref())?;
    validate_assignment_relations(&module, &form).await?;

    let group_id = (form.assignee_scope == AssigneeScope::Group)
        .then_some(form.module_group_id)
        .flatten();

    let assignment_id = assignment.id;
    let module_id = module.id;
    let assignee_scope = form.assignee_scope;
    let job_listing_ids = form.job_listing_ids;
    let job_listing_capacities = form.job_listing_capacities;
    let assignee_ids = if assignee_scope == AssigneeScope::Selected {
        form.assignee_ids
    } else {
        Vec::new()
    };

    update!(assignment {
        title: form.title,
        description: form.description,
        due_date: due_date,
        assignee_scope: assignee_scope,
        module_group_id: group_id,
        job_listing_source: form.job_listing_source,
        module_job_listing_scope: form.module_job_listing_scope,
        allow_resubmission: false,
    })
    .await?;

    sync_allowed_job_listings(assignment_id, &job_listing_ids, &job_listing_capacities).await?;
    sync_assignees(assignment_id, &assignee_ids).await?;

    let claimable_ids: Vec<i64> = assignment
        .claimable_job_listings()
        .await?
        .into_iter()
        .map(|jl| jl.id)
        .collect();

    if claimable_ids.is_empty() {
        JobListingClaim::query()
            .filter(JobListingClaim::assignment_id.eq(assignment_id))
            .delete()
            .await?;
    } else {
        JobListingClaim::query()
            .filter(
                JobListingClaim::assignment_id.eq(assignment_id)
                    & JobListingClaim::job_listing_id.is_not_in(claimable_ids),
            )
            .delete()
            .await?;
    }

    let claim_user_ids = JobListingClaim::query()
        .filter(JobListingClaim::assignment_id.eq(assignment_id))
        .pluck(JobListingClaim::user_id)
        .await?;
    release_inaccessible_claims(module_id, &claim_user_ids).await?;

    Ok(redirect!(show, &module, &assignment))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
) -> laravel::Result<Redirect> {
    user.authorize(AssignmentPolicy::delete, &assignment).await?;

    let submission_ids = Submission::query()
        .filter(Submission::assignment_id.eq(assignment.id))
        .pluck(Submission::id)
        .await?;

    if !submission_ids.is_empty() {
        let resume_paths = Evaluation::query()
            .filter(Evaluation::submission_id.is_in(submission_ids))
            .pluck(Evaluation::resume_file_path)
            .await?;
        for path in resume_paths {
            delete_resume(&path).await?;
        }
    }

    assignment.delete().await?;

    Ok(redirect!(modules::show, &module))
}

async fn assignable_students_in_module(module_id: i64) -> laravel::Result<Vec<User>> {
    let student_ids = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module_id)
                & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                & ModuleMembership::role_in_module.eq(RoleInModule::Student),
        )
        .pluck(ModuleMembership::user_id)
        .await?;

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

async fn submission_rows_for(assignment: &Assignment) -> laravel::Result<Vec<SubmissionRosterRow>> {
    let roster = assignment.roster().await?;
    if roster.is_empty() {
        return Ok(Vec::new());
    }

    let roster_ids: Vec<i64> = roster.iter().map(|u| u.id).collect();
    let claims = JobListingClaim::query()
        .filter(JobListingClaim::assignment_id.eq(assignment.id) & JobListingClaim::user_id.is_in(roster_ids.clone()))
        .with(JobListingClaim::job_listing)
        .get()
        .await?;

    let mut claim_name_by_user: HashMap<i64, String> = HashMap::new();
    for claim in claims {
        claim_name_by_user.insert(claim.user_id, claim.job_listing.name.clone());
    }

    let submissions = Submission::query()
        .filter(Submission::assignment_id.eq(assignment.id) & Submission::user_id.is_in(roster_ids))
        .with(Submission::evaluation)
        .get()
        .await?;

    let mut sub_by_user: HashMap<i64, Submission> = HashMap::new();
    for sub in submissions {
        sub_by_user.insert(sub.user_id, sub);
    }

    Ok(roster
        .into_iter()
        .map(|user| {
            let submission = sub_by_user.remove(&user.id);
            let evaluation = submission.as_ref().and_then(|s| s.evaluation.as_ref().cloned());
            let claim_listing_name = claim_name_by_user.get(&user.id).cloned();
            SubmissionRosterRow {
                user,
                submission,
                evaluation,
                claim_listing_name,
            }
        })
        .collect())
}

async fn validate_assignment_relations(module: &Module, form: &AssignmentInput) -> laravel::Result<()> {
    if form.assignee_scope == AssigneeScope::Group {
        let Some(group_id) = form.module_group_id else {
            invalid!(module_group_id => "Select a group for this assignment.");
        };
        let valid_group = ModuleGroup::query()
            .filter(ModuleGroup::id.eq(group_id) & ModuleGroup::module_id.eq(module.id))
            .exists()
            .await?;
        if !valid_group {
            invalid!(module_group_id => "Selected group does not belong to this module.");
        }
    }

    if form.module_job_listing_scope == Some(ModuleJobListingScope::Selected) && form.job_listing_ids.is_empty() {
        invalid!(job_listing_ids => "Select at least one job listing.");
    }

    if !form.job_listing_ids.is_empty() {
        let valid_count = JobListing::query()
            .filter(JobListing::module_id.eq(module.id) & JobListing::id.is_in(form.job_listing_ids.clone()))
            .count()
            .await?;
        let unique_count = form.job_listing_ids.iter().collect::<HashSet<_>>().len() as u64;
        if valid_count != unique_count {
            invalid!(job_listing_ids => "One or more selected job listings do not belong to this module.");
        }
    }

    for (key, cap) in &form.job_listing_capacities {
        if let Some(c) = cap
            && *c < 1
        {
            invalid!(format!("job_listing_capacities.{key}") => "Capacity must be at least 1.");
        }
    }

    if form.assignee_scope == AssigneeScope::Selected && !form.assignee_ids.is_empty() {
        let unique_ids: Vec<i64> = form
            .assignee_ids
            .iter()
            .copied()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let valid_count = ModuleMembership::query()
            .filter(
                ModuleMembership::module_id.eq(module.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                    & ModuleMembership::role_in_module.eq(RoleInModule::Student)
                    & ModuleMembership::user_id.is_in(unique_ids.clone()),
            )
            .count()
            .await?;
        if valid_count != unique_ids.len() as u64 {
            invalid!(assignee_ids => "All assignees must be active students in this module.");
        }
    }

    Ok(())
}

async fn sync_allowed_job_listings(
    assignment_id: i64,
    listing_ids: &[i64],
    capacities: &HashMap<String, Option<i64>>,
) -> laravel::Result<()> {
    AssignmentAllowedJobListing::query()
        .filter(AssignmentAllowedJobListing::assignment_id.eq(assignment_id))
        .delete()
        .await?;

    let mut seen = HashSet::new();
    for &job_listing_id in listing_ids {
        if !seen.insert(job_listing_id) {
            continue;
        }
        let capacity = capacities.get(&job_listing_id.to_string()).copied().flatten();
        create!(AssignmentAllowedJobListing {
            assignment_id,
            job_listing_id,
            capacity,
        })
        .await?;
    }

    Ok(())
}

async fn sync_assignees(assignment_id: i64, assignee_ids: &[i64]) -> laravel::Result<()> {
    AssignmentAssignee::query()
        .filter(AssignmentAssignee::assignment_id.eq(assignment_id))
        .delete()
        .await?;

    let mut seen = HashSet::new();
    for &user_id in assignee_ids {
        if !seen.insert(user_id) {
            continue;
        }
        create!(AssignmentAssignee { assignment_id, user_id }).await?;
    }

    Ok(())
}

fn parse_optional_due_date(enabled: bool, raw: Option<&str>) -> laravel::Result<Option<Timestamp>> {
    if !enabled {
        return Ok(None);
    }
    let Some(text) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        invalid!(due_date => "The due date field is required when due date is enabled.");
    };

    if let Ok(ts) = text.parse::<Timestamp>() {
        return Ok(Some(ts));
    }

    if let Ok(dt) = text.parse::<civil::DateTime>() {
        let Ok(zoned) = dt.in_tz("UTC") else {
            invalid!(due_date => "Invalid due date.");
        };
        return Ok(Some(zoned.into()));
    }

    invalid!(due_date => "The due date must be a valid date.");
}
