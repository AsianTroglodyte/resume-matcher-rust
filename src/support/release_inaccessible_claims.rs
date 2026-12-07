use crate::models::{Assignment, JobListingClaim, Submission, User};

pub async fn release_inaccessible_claims(module_id: i64, user_ids: &[i64]) -> laravel::Result<()> {
    if user_ids.is_empty() {
        return Ok(());
    }

    let users = User::query()
        .filter(User::id.is_in(user_ids.to_vec()))
        .get()
        .await?;

    for user in users {
        let given_assignment_ids = Assignment::query()
            .filter(Assignment::module_id.eq(module_id))
            .scope(|q| Assignment::given_to(q, &user))
            .pluck(Assignment::id)
            .await?;

        let module_assignment_ids = Assignment::query()
            .filter(Assignment::module_id.eq(module_id))
            .pluck(Assignment::id)
            .await?;

        let inaccessible_ids: Vec<i64> = module_assignment_ids
            .into_iter()
            .filter(|id| !given_assignment_ids.contains(id))
            .collect();

        if inaccessible_ids.is_empty() {
            continue;
        }

        let submitted_assignment_ids = Submission::query()
            .filter(
                Submission::user_id.eq(user.id) & Submission::assignment_id.is_in(inaccessible_ids.clone()),
            )
            .pluck(Submission::assignment_id)
            .await?;

        let releasable_ids: Vec<i64> = inaccessible_ids
            .into_iter()
            .filter(|id| !submitted_assignment_ids.contains(id))
            .collect();

        if releasable_ids.is_empty() {
            continue;
        }

        JobListingClaim::query()
            .filter(
                JobListingClaim::user_id.eq(user.id)
                    & JobListingClaim::assignment_id.is_in(releasable_ids),
            )
            .delete()
            .await?;
    }

    Ok(())
}
