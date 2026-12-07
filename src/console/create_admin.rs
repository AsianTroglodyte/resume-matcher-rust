use laravel::console::{Console, command};
use laravel::model::create;

use crate::models::{GlobalRole, User};
use crate::support::is_valid_email;

/// Create an admin user.
#[command("app:create-admin")]
pub async fn create_admin(
    first_name: String,
    last_name: String,
    email: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email.trim().to_lowercase();
    if !is_valid_email(&email) {
        console.error("Invalid email address.");
        return Ok(());
    }

    if User::query().filter(User::email.eq(&email)).exists().await? {
        console.error(format!("A user with email {email} already exists."));
        return Ok(());
    }

    let password = console.password("Password (min 6 characters)").required(true).await?;
    if password.len() < 6 {
        console.error("Password must be at least 6 characters.");
        return Ok(());
    }
    let confirm = console.password("Confirm password").required(true).await?;
    if password != confirm {
        console.error("Passwords do not match.");
        return Ok(());
    }

    create!(User {
        first_name: &first_name,
        last_name: &last_name,
        email: &email,
        global_role: GlobalRole::Admin,
        email_verified_at: laravel::now(),
        password: &password,
    })
    .await?;

    console.info(format!(
        "User {first_name} {last_name} with email {email} was created."
    ));

    Ok(())
}
