use laravel::http::{Next, Request, Response, middleware};
use laravel::view;

use crate::models::User;

#[middleware]
pub async fn share_view_data(request: Request, next: Next) -> laravel::Result<Response> {
    let user: Option<User> = request.user().await?;
    let current_path = request.path().to_string();

    view::share("auth_user", user);
    view::share("current_path", current_path);

    Ok(next.run(request).await)
}
