use laravel::auth::policy;
use laravel::model::{
    BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model,
};
use laravel::time::Timestamp;

use crate::models::{
    Assignment, Module, ModuleMembership, ModuleMembershipPivot, ModuleMembershipStatus, User,
};

#[model]
pub struct ModuleGroup {
    pub id: i64,
    pub module_id: i64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub module: BelongsTo<Module>,
    #[has_many]
    pub memberships: HasMany<ModuleMembership>,
    #[belongs_to_many(
        foreign_join_key = "module_group_id",
        related_join_key = "user_id",
        filter = ModuleMembershipPivot::status.eq(ModuleMembershipStatus::Active),
    )]
    pub members: BelongsToMany<User, ModuleMembershipPivot>,
    #[has_many]
    pub assignments: HasMany<Assignment>,
}

pub struct ModuleGroupPolicy;

#[policy]
impl ModuleGroupPolicy {
    pub async fn view_any(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(module.id).await?)
    }

    pub async fn view(user: &User, group: &ModuleGroup) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(group.module_id).await?)
    }

    pub async fn create(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(module.id).await?)
    }

    pub async fn update(user: &User, group: &ModuleGroup) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(group.module_id).await?)
    }

    pub async fn delete(user: &User, group: &ModuleGroup) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(group.module_id).await?)
    }
}

#[factory(ModuleGroup)]
pub struct ModuleGroupFactory;

impl ModuleGroupFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ModuleGroup> {
        create!(ModuleGroup {
            module: Module::factory(),
            name: format!("Group {}", fake.word()),
        })
    }

    pub fn for_module(self, module: &Module) -> Self {
        let module_id = module.id;
        self.state(move |group, _| group.module_id(module_id))
    }
}
