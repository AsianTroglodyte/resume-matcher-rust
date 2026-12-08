use std::time::Duration;

use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Deserialize;
use uuid::Uuid;

use crate::config::services::GoogleOAuth;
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

#[laravel::query]
pub struct GoogleCallbackQuery {
    #[default]
    pub code: String,
    #[default]
    pub state: String,
    #[default]
    pub error: String,
}

#[derive(Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct GoogleUserInfo {
    sub: String,
    email: String,
    #[serde(default)]
    email_verified: bool,
    #[serde(default)]
    given_name: String,
    #[serde(default)]
    family_name: String,
    #[serde(default)]
    name: String,
}

const GOOGLE_OAUTH_STATE_SESSION_KEY: &str = "google_oauth_state";

fn google_oauth_config() -> Option<(String, String, String)> {
    let app_config = laravel::config();
    let cfg = app_config.section::<GoogleOAuth>();
    let client_id = cfg.client_id.trim().to_string();
    let client_secret = cfg.client_secret.trim().to_string();
    if client_id.is_empty() || client_secret.is_empty() {
        return None;
    }

    let redirect_uri = {
        let configured = cfg.redirect_uri.trim();
        if configured.is_empty() {
            laravel::url::to("/auth/google/callback")
        } else {
            configured.to_string()
        }
    };

    Some((client_id, client_secret, redirect_uri))
}

fn percent_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            encoded.push(HEX[(byte >> 4) as usize] as char);
            encoded.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    encoded
}

fn resolve_oauth_names(info: &GoogleUserInfo, normalized_email: &str) -> (String, String) {
    let given = info.given_name.trim();
    let family = info.family_name.trim();
    if !given.is_empty() || !family.is_empty() {
        let first = if given.is_empty() { "Google" } else { given };
        let last = if family.is_empty() { "User" } else { family };
        return (first.to_string(), last.to_string());
    }

    let full = info.name.trim();
    if !full.is_empty() {
        let mut parts = full.split_whitespace();
        let first = parts.next().unwrap_or("Google").to_string();
        let rest: Vec<&str> = parts.collect();
        let last = if rest.is_empty() {
            "User".to_string()
        } else {
            rest.join(" ")
        };
        return (first, last);
    }

    let local = normalized_email.split('@').next().unwrap_or("Google");
    let first = if local.is_empty() { "Google" } else { local };
    (first.to_string(), "User".to_string())
}

pub async fn show_register() -> View {
    view(
        "auth.register",
        data! {
            google_oauth_enabled => google_oauth_config().is_some(),
        },
    )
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
    view(
        "auth.login",
        data! {
            google_oauth_enabled => google_oauth_config().is_some(),
        },
    )
}

pub async fn google_redirect(request: Request) -> laravel::Result<Redirect> {
    let Some((client_id, _, redirect_uri)) = google_oauth_config() else {
        return Ok(redirect!(show_login).with("auth_error", "Google sign-in is not configured."));
    };

    let state = format!("{}-{}", Uuid::new_v4(), Uuid::new_v4());
    request.session()?.put(GOOGLE_OAUTH_STATE_SESSION_KEY, &state);

    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&prompt=select_account",
        percent_encode(&client_id),
        percent_encode(&redirect_uri),
        percent_encode("openid email profile"),
        percent_encode(&state),
    );

    Ok(Redirect::to(auth_url))
}

pub async fn google_callback(
    auth: Auth<User>,
    Query(query): Query<GoogleCallbackQuery>,
    request: Request,
) -> laravel::Result<Redirect> {
    let Some((client_id, client_secret, redirect_uri)) = google_oauth_config() else {
        return Ok(redirect!(show_login).with("auth_error", "Google sign-in is not configured."));
    };

    let expected_state: Option<String> = request.session()?.pull(GOOGLE_OAUTH_STATE_SESSION_KEY);
    if !query.error.trim().is_empty() {
        return Ok(redirect!(show_login).with("auth_error", "Google sign-in was cancelled or denied."));
    }

    if query.code.trim().is_empty() || expected_state.as_deref() != Some(query.state.as_str()) {
        return Ok(redirect!(show_login).with(
            "auth_error",
            "Invalid or expired Google sign-in state. Please try again.",
        ));
    }

    let token_response = match client::post("https://oauth2.googleapis.com/token")
        .timeout(Duration::from_secs(15))
        .accept_json()
        .form([
            ("code", query.code.trim()),
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .await
    {
        Ok(resp) if !resp.failed() => resp,
        Ok(resp) => {
            tracing::warn!(status = %resp.status(), "Google token exchange failed");
            return Ok(redirect!(show_login).with("auth_error", "Could not complete Google sign-in. Please try again."));
        }
        Err(err) => {
            tracing::warn!(error = %err, "Google token exchange request error");
            return Ok(redirect!(show_login).with("auth_error", "Could not reach Google to finish sign-in."));
        }
    };

    let Ok(token_payload) = token_response.json::<GoogleTokenResponse>() else {
        return Ok(redirect!(show_login).with("auth_error", "Received an invalid token response from Google."));
    };

    let userinfo_response = match client::get("https://openidconnect.googleapis.com/v1/userinfo")
        .timeout(Duration::from_secs(15))
        .accept_json()
        .token(token_payload.access_token)
        .await
    {
        Ok(resp) if !resp.failed() => resp,
        Ok(resp) => {
            tracing::warn!(status = %resp.status(), "Google userinfo request failed");
            return Ok(redirect!(show_login).with("auth_error", "Could not fetch your Google account profile."));
        }
        Err(err) => {
            tracing::warn!(error = %err, "Google userinfo request error");
            return Ok(redirect!(show_login).with("auth_error", "Could not reach Google to load your profile."));
        }
    };

    let Ok(info) = userinfo_response.json::<GoogleUserInfo>() else {
        return Ok(redirect!(show_login).with("auth_error", "Received an invalid profile response from Google."));
    };

    let sub = info.sub.trim().to_string();
    let email = info.email.trim().to_lowercase();
    if sub.is_empty() || email.is_empty() || !info.email_verified {
        return Ok(redirect!(show_login).with("auth_error", "Your Google account must have a verified email address."));
    }

    let user = if let Some(existing) = User::query().filter(User::google_sub.eq(&sub)).first().await? {
        existing
    } else if let Some(mut existing) = User::query().filter(User::email.eq(&email)).first().await? {
        let verified_at = existing.email_verified_at.or_else(|| Some(laravel::now().into()));
        update!(existing {
            google_sub: Some(&sub),
            email_verified_at: verified_at,
        })
        .await?;
        existing
    } else {
        let (first_name, last_name) = resolve_oauth_names(&info, &email);
        let generated_password = format!("oauth-{}", Uuid::new_v4());
        create!(User {
            first_name: &first_name,
            last_name: &last_name,
            email: &email,
            google_sub: Some(&sub),
            global_role: GlobalRole::User,
            email_verified_at: laravel::now(),
            password: &generated_password,
        })
        .await?
    };

    auth.login(&user).await?;

    Ok(Redirect::intended(workspaces::index, ()))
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
