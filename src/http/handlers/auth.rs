use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;

use crate::http::handlers::{home, verification, workspaces};
use crate::models::{GlobalRole, User};

#[laravel::input]
#[validate(anyone)]
pub struct RegisterInput {
    #[validate(required, max_length(255))]
    pub first_name: String,
    #[validate(required, max_length(255))]
    pub last_name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(254), unique(User::email))]
    pub email: String,
    #[validate(required, min_length(6), confirmed)]
    pub password: Password,
}

#[laravel::input]
#[validate(anyone)]
pub struct LoginInput {
    #[transform(lowercase)]
    #[validate(required, email, max_length(254))]
    pub email: String,
    #[validate(required, min_length(6))]
    pub password: Password,
    #[serde(default)]
    pub remember: bool,
}

pub async fn show_register() -> View {
    view("auth.register", ())
}

pub async fn register(
    auth: Auth<User>,
    verification_svc: EmailVerification<User>,
    Valid(form): Valid<RegisterInput>,
) -> laravel::Result<Redirect> {
    let user = create!(User {
        first_name: &form.first_name,
        last_name: &form.last_name,
        email: &form.email,
        global_role: GlobalRole::User,
        password: &form.password,
    })
    .await?;

    auth.login(&user).await?;
    verification_svc.send_link(&user).await?;

    Ok(redirect!(verification::notice))
}

#[laravel::auth::page(login)]
pub async fn show_login() -> View {
    view("auth.login", ())
}

pub async fn login(auth: Auth<User>, Valid(form): Valid<LoginInput>) -> laravel::Result<Redirect> {
    if auth
        .attempt(&form.email, &form.password)
        .remember(form.remember)
        .await
        .is_err()
    {
        invalid!(email => "Sorry, those credentials do not match.");
    }

    Ok(Redirect::intended(workspaces::index, ()))
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(redirect!(home::show))
}
