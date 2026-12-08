use app::models::User;
use laravel::Application;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

fn configured_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("GOOGLE_CLIENT_ID", "test-google-client-id"),
            ("GOOGLE_CLIENT_SECRET", "test-google-client-secret"),
            ("GOOGLE_REDIRECT_URI", "https://example.test/auth/google/callback"),
        ])
        .create()
}

#[laravel::test]
async fn login_hides_google_button_when_unconfigured(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_dont_see("Continue with Google");

    app.get("/auth/google/redirect").await.assert_redirect_to("/login");
}

#[laravel::test(app = configured_app)]
async fn google_redirect_sets_state_and_renders_button(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_see("Continue with Google")
        .assert_see("/auth/google/redirect");

    app.get("/register")
        .await
        .assert_ok()
        .assert_see("Continue with Google");

    let response = app.get("/auth/google/redirect").await;
    response
        .assert_redirect_contains("https://accounts.google.com/o/oauth2/v2/auth")
        .assert_redirect_contains("client_id=test-google-client-id")
        .assert_redirect_contains("redirect_uri=https%3A%2F%2Fexample.test%2Fauth%2Fgoogle%2Fcallback");

    let state = response
        .session("google_oauth_state")
        .and_then(|value| value.as_str())
        .expect("google_oauth_state should be stored in session");
    assert!(!state.is_empty());
}

#[laravel::test(app = configured_app)]
async fn google_callback_creates_verified_user_and_logs_in(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with(
            "https://oauth2.googleapis.com/token",
            json!({
                "access_token": "google-access-token",
                "token_type": "Bearer"
            }),
        )
        .with(
            "https://openidconnect.googleapis.com/v1/userinfo",
            json!({
                "sub": "google-sub-123",
                "email": "Ada.Lovelace@Example.com",
                "email_verified": true,
                "given_name": "Ada",
                "family_name": "Lovelace"
            }),
        );

    let redirect_resp = app.get("/auth/google/redirect").await;
    let state = redirect_resp
        .session("google_oauth_state")
        .and_then(|value| value.as_str())
        .expect("missing state")
        .to_string();

    let callback_resp = app
        .get(format!("/auth/google/callback?code=auth-code-123&state={state}"))
        .with_cookies_from(&redirect_resp)
        .await;

    callback_resp
        .assert_redirect_to("/dashboard/workspaces")
        .assert_authenticated();

    let user = User::query()
        .filter(User::email.eq("ada.lovelace@example.com"))
        .first()
        .await?
        .expect("user should be created");

    assert_eq!(user.first_name, "Ada");
    assert_eq!(user.last_name, "Lovelace");
    assert_eq!(user.google_sub.as_deref(), Some("google-sub-123"));
    assert!(user.email_verified_at.is_some());
    callback_resp.assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test(app = configured_app)]
async fn google_callback_links_existing_user_by_verified_email(app: Application) -> laravel::Result<()> {
    let existing = create!(User::factory().unverified() {
        email: "existing@example.com",
        first_name: "Grace",
        last_name: "Hopper",
    })
    .await?;

    let _http = client::fake()
        .with(
            "https://oauth2.googleapis.com/token",
            json!({ "access_token": "google-access-token" }),
        )
        .with(
            "https://openidconnect.googleapis.com/v1/userinfo",
            json!({
                "sub": "google-sub-existing",
                "email": "existing@example.com",
                "email_verified": true,
                "given_name": "Grace",
                "family_name": "Hopper"
            }),
        );

    let redirect_resp = app.get("/auth/google/redirect").await;
    let state = redirect_resp
        .session("google_oauth_state")
        .and_then(|value| value.as_str())
        .expect("missing state")
        .to_string();

    let callback_resp = app
        .get(format!("/auth/google/callback?code=auth-code-456&state={state}"))
        .with_cookies_from(&redirect_resp)
        .await;

    callback_resp
        .assert_redirect_to("/dashboard/workspaces")
        .assert_authenticated_as(&existing);

    let reloaded = User::find_or_fail(existing.id).await?;
    assert_eq!(reloaded.google_sub.as_deref(), Some("google-sub-existing"));
    assert!(reloaded.email_verified_at.is_some());
    assert_eq!(User::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = configured_app)]
async fn google_callback_rejects_invalid_state_and_cancelled_flow(app: Application) {
    let redirect_resp = app.get("/auth/google/redirect").await;

    app.get("/auth/google/callback?code=auth-code&state=wrong-state")
        .with_cookies_from(&redirect_resp)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    let redirect_resp = app.get("/auth/google/redirect").await;
    let state = redirect_resp
        .session("google_oauth_state")
        .and_then(|value| value.as_str())
        .expect("missing state")
        .to_string();

    app.get(format!("/auth/google/callback?error=access_denied&state={state}"))
        .with_cookies_from(&redirect_resp)
        .await
        .assert_redirect_to("/login")
        .assert_guest();
}

#[laravel::test(app = configured_app)]
async fn google_callback_rejects_unverified_google_email(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with(
            "https://oauth2.googleapis.com/token",
            json!({ "access_token": "google-access-token" }),
        )
        .with(
            "https://openidconnect.googleapis.com/v1/userinfo",
            json!({
                "sub": "google-sub-unverified",
                "email": "unverified@example.com",
                "email_verified": false,
                "given_name": "Test",
                "family_name": "User"
            }),
        );

    let redirect_resp = app.get("/auth/google/redirect").await;
    let state = redirect_resp
        .session("google_oauth_state")
        .and_then(|value| value.as_str())
        .expect("missing state")
        .to_string();

    app.get(format!("/auth/google/callback?code=auth-code&state={state}"))
        .with_cookies_from(&redirect_resp)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    assert_eq!(User::query().count().await?, 0);
    Ok(())
}
