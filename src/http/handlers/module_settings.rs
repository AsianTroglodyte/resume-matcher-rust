use laravel::model::update;
use laravel::prelude::*;
use laravel::view::View;

use crate::models::{Module, ModulePolicy, ModuleStatus, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateModuleSettingsInput {
    #[validate(required, min_length(3), max_length(255))]
    pub name: String,
    pub status: ModuleStatus,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    mut module: Module,
) -> laravel::Result<View> {
    user.authorize(ModulePolicy::update, &module).await?;

    module.load(Module::creator).await?;

    Ok(view("dashboard.modules.settings.index", data! { module }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut module: Module,
    Valid(form): Valid<UpdateModuleSettingsInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ModulePolicy::update, &module).await?;

    update!(module {
        name: form.name,
        status: form.status,
    })
    .await?;

    Ok(redirect!(index, &module))
}
