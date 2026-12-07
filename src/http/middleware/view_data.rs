use laravel::http::{Next, Request, Response, middleware};
use laravel::view;

use crate::config::services::AppRelease;
use crate::models::User;

#[middleware]
pub async fn share_view_data(request: Request, next: Next) -> laravel::Result<Response> {
    let user: Option<User> = request.user().await?;
    let current_path = request.path().to_string();
    let app_version = laravel::config().section::<AppRelease>().version.clone();

    view::share("auth_user", user);
    view::share("current_path", current_path);
    view::share("app_version", app_version);

    Ok(next.run(request).await)
}
