use laravel::model::{create, update};
use laravel::prelude::*;

use crate::http::handlers::modules;
use crate::models::{JobListing, JobListingPolicy, Module, User};

#[laravel::input]
#[validate(authenticated)]
pub struct JobListingInput {
    #[validate(required, min_length(3), max_length(255))]
    pub name: String,
    #[validate(required)]
    pub description: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    module: Module,
    Valid(form): Valid<JobListingInput>,
) -> laravel::Result<Redirect> {
    user.authorize(JobListingPolicy::create, &module).await?;

    create!(JobListing {
        module_id: module.id,
        name: form.name,
        description: form.description,
    })
    .await?;

    Ok(redirect!(modules::show, &module))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    module: Module,
    mut job_listing: JobListing,
    Valid(form): Valid<JobListingInput>,
) -> laravel::Result<Redirect> {
    user.authorize(JobListingPolicy::update, &job_listing).await?;

    update!(job_listing {
        name: form.name,
        description: form.description,
    })
    .await?;

    Ok(redirect!(modules::show, &module))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    module: Module,
    job_listing: JobListing,
) -> laravel::Result<Redirect> {
    user.authorize(JobListingPolicy::delete, &job_listing).await?;

    job_listing.delete().await?;

    Ok(redirect!(modules::show, &module))
}
