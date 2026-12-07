use laravel::auth::{EmailVerification, InvalidVerificationLink, MustVerifyEmail};
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::http::handlers::{home, workspaces};
use crate::models::User;

#[laravel::auth::page(verification_notice)]
pub async fn notice(Authenticated(user): Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(workspaces::index, ()).into_response();
    }

    view("auth.verify-email", data! { email => &user.email }).into_response()
}

#[laravel::auth::page(verify_email)]
pub async fn verify(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if let Err(error) = verification.verify().await {
        if error.is::<InvalidSignature>() || error.is::<InvalidVerificationLink>() {
            return Ok(redirect!(notice).with(
                "message",
                "That verification link has expired or is invalid. Please request a new one.",
            ));
        }

        return Err(error);
    }

    Ok(redirect!(home::show).with("message", "Verification link sent!"))
}

pub async fn resend(
    Authenticated(user): Authenticated<User>,
    verification: EmailVerification<User>,
) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(workspaces::index, ()));
    }

    verification.send_link(&user).await?;

    Ok(Redirect::back().with("message", "Verification link sent!"))
}
