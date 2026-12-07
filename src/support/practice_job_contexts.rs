use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::models::{
    Assignment, AssignmentPolicy, ClaimableJobListing, JobListingClaim, JobListingSource, Module,
    Submission, User,
};

#[derive(Clone, Debug, Serialize)]
pub struct PracticeJobContext {
    pub assignment: Assignment,
    pub module_name: String,
    pub listings: Vec<ClaimableJobListing>,
    pub claimed_job_listing_id: Option<i64>,
    pub has_submitted: bool,
    pub is_active_open: bool,
    pub can_claim: bool,
}

pub async fn practice_job_contexts(user: &User) -> laravel::Result<Vec<PracticeJobContext>> {
    let claimed_by_assignment: HashMap<i64, i64> = JobListingClaim::query()
        .filter(JobListingClaim::user_id.eq(user.id))
        .get()
        .await?
        .into_iter()
        .map(|claim| (claim.assignment_id, claim.job_listing_id))
        .collect();

    let assignments = Assignment::query()
        .scope(|q| Assignment::given_to(q, user))
        .filter(Assignment::job_listing_source.ne(JobListingSource::External))
        .get()
        .await?;

    if assignments.is_empty() {
        return Ok(Vec::new());
    }

    let module_ids: Vec<i64> = assignments.iter().map(|a| a.module_id).collect();
    let module_names: HashMap<i64, String> = Module::query()
        .filter(Module::id.is_in(module_ids))
        .get()
        .await?
        .into_iter()
        .map(|m| (m.id, m.name))
        .collect();

    let assignment_ids: Vec<i64> = assignments.iter().map(|a| a.id).collect();
    let submitted_ids: HashSet<i64> = Submission::query()
        .filter(Submission::user_id.eq(user.id) & Submission::assignment_id.is_in(assignment_ids))
        .pluck(Submission::assignment_id)
        .await?
        .into_iter()
        .collect();

    let mut contexts = Vec::new();
    for assignment in assignments {
        let mut listings = assignment.claimable_job_listings().await?;
        if listings.is_empty() {
            continue;
        }

        let claimed_id = claimed_by_assignment.get(&assignment.id).copied();
        listings.sort_by_key(|listing| if Some(listing.id) == claimed_id { 0 } else { 1 });

        let module_name = module_names
            .get(&assignment.module_id)
            .cloned()
            .unwrap_or_default();
        let has_submitted = submitted_ids.contains(&assignment.id);
        let is_active_open = !has_submitted && !assignment.is_past_due();
        let can_claim = AssignmentPolicy::claim(user, &assignment).await?;

        contexts.push(PracticeJobContext {
            assignment,
            module_name,
            listings,
            claimed_job_listing_id: claimed_id,
            has_submitted,
            is_active_open,
            can_claim,
        });
    }

    contexts.sort_by(|a, b| {
        (
            &a.module_name,
            !a.is_active_open,
            a.claimed_job_listing_id.is_none(),
            &a.assignment.title,
        )
            .cmp(&(
                &b.module_name,
                !b.is_active_open,
                b.claimed_job_listing_id.is_none(),
                &b.assignment.title,
            ))
    });

    Ok(contexts)
}

pub async fn practice_allows_job_listing(
    user: &User,
    job_listing_id: i64,
) -> laravel::Result<Option<ClaimableJobListing>> {
    let contexts = practice_job_contexts(user).await?;
    Ok(contexts
        .into_iter()
        .flat_map(|ctx| ctx.listings)
        .find(|listing| listing.id == job_listing_id))
}
