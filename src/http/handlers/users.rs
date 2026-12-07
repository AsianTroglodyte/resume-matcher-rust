use laravel::hash::Password;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;

use crate::models::{User, UserPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateNameInput {
    #[validate(required, max_length(255))]
    pub first_name: String,
    #[validate(required, max_length(255))]
    pub last_name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePasswordInput {
    #[validate(required, current_password)]
    pub current_password: Password,
    #[validate(required, min_length(6), confirmed)]
    pub new_password: Password,
}

pub async fn profile(Authenticated(user): Authenticated<User>) -> View {
    view("user.profile", data! { user })
}

pub async fn show(
    Authenticated(viewer): Authenticated<User>,
    target: User,
) -> laravel::Result<View> {
    viewer.authorize(UserPolicy::view, &target).await?;

    Ok(view("user.show", data! { user => target }))
}

pub async fn update_name(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateNameInput>,
) -> laravel::Result<Redirect> {
    if user.first_name == form.first_name && user.last_name == form.last_name {
        return Ok(redirect!(profile)
            .with("profile_notice_message", "Your name is already up to date.")
            .with("profile_notice_type", "info"));
    }

    update!(user {
        first_name: form.first_name,
        last_name: form.last_name,
    })
    .await?;

    Ok(redirect!(profile)
        .with("profile_notice_message", "Name updated.")
        .with("profile_notice_type", "success"))
}

pub async fn update_password(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdatePasswordInput>,
) -> laravel::Result<Redirect> {
    if form.current_password.as_str() == form.new_password.as_str() {
        invalid!(new_password => "The new password must be different from your current password.");
    }

    update!(user {
        password: &form.new_password,
    })
    .await?;

    Ok(redirect!(profile))
}
