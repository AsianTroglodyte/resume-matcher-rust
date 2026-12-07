use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::{module_assignments, workspaces};
use crate::models::{Assignment, AssignmentPolicy, JobListingClaim, Module, User, Workspace};

#[laravel::input]
#[validate(authenticated)]
pub struct ClaimJobListingInput {
    #[validate(required)]
    pub job_listing_id: i64,
    pub workspace_id: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReleaseClaimInput {
    pub workspace_id: Option<i64>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
    Valid(form): Valid<ClaimJobListingInput>,
) -> laravel::Result<Redirect> {
    user.authorize(AssignmentPolicy::claim, &assignment).await?;

    let user_id = user.id;
    let listing_id = form.job_listing_id;

    db::transaction(async |_| {
        let listings = assignment.claimable_job_listings().await?;
        let Some(job_listing) = listings.into_iter().find(|jl| jl.id == listing_id) else {
            invalid!(job_listing_id => "That job listing is not available for this assignment.");
        };

        let current_claim = assignment.claim_for(&user).await?;
        if current_claim
            .as_ref()
            .is_some_and(|claim| claim.job_listing_id == job_listing.id)
        {
            return Ok::<_, laravel::Error>(());
        }

        if job_listing.is_full() {
            invalid!(job_listing_id => format!("{} is full. Choose another listing.", job_listing.name));
        }

        if let Some(mut claim) = current_claim {
            update!(claim {
                job_listing_id: job_listing.id,
            })
            .await?;
        } else {
            create!(JobListingClaim {
                assignment_id: assignment.id,
                job_listing_id: job_listing.id,
                user_id,
            })
            .await?;
        }

        Ok(())
    })
    .await?;

    redirect_after_claim_change(&user, form.workspace_id, &module, &assignment)
        .await
        .map(|r| {
            r.with("claim_status", "Job listing claimed.")
                .with("job_listing_id", listing_id)
        })
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    module: Module,
    assignment: Assignment,
    Valid(form): Valid<ReleaseClaimInput>,
) -> laravel::Result<Redirect> {
    user.authorize(AssignmentPolicy::claim, &assignment).await?;

    JobListingClaim::query()
        .filter(
            JobListingClaim::assignment_id.eq(assignment.id) & JobListingClaim::user_id.eq(user.id),
        )
        .delete()
        .await?;

    redirect_after_claim_change(&user, form.workspace_id, &module, &assignment)
        .await
        .map(|r| r.with("claim_status", "Claim released."))
}

async fn redirect_after_claim_change(
    user: &User,
    workspace_id: Option<i64>,
    module: &Module,
    assignment: &Assignment,
) -> laravel::Result<Redirect> {
    if let Some(ws_id) = workspace_id
        && let Some(workspace) = Workspace::query()
            .filter(Workspace::id.eq(ws_id) & Workspace::user_id.eq(user.id))
            .first()
            .await?
    {
        return Ok(redirect!(workspaces::show, &workspace));
    }

    Ok(redirect!(module_assignments::show, module, assignment))
}
