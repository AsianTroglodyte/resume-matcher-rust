use laravel::prelude::*;
use laravel::view::View;

use crate::models::{User, UserPolicy};

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    user.authorize(UserPolicy::view_any, ()).await?;

    let users = User::query()
        .order_by(User::last_name)
        .order_by(User::first_name)
        .order_by(User::id)
        .paginate(25)
        .await?;

    Ok(view("dashboard.admin.users.index", data! { users }))
}
