use laravel::auth::policy;
use laravel::model::{
    BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, join_row, model,
};
use laravel::time::Timestamp;

use crate::models::{
    Assignment, JobListing, ModuleGroup, ModuleMembershipStatus, ModuleStatus, RoleInModule, User,
};

#[join_row(table = "module_memberships")]
pub struct ModuleMembershipPivot {
    pub role_in_module: RoleInModule,
    pub module_group_id: Option<i64>,
    pub status: ModuleMembershipStatus,
    pub joined_at: Timestamp,
    pub removed_at: Option<Timestamp>,
}

#[model]
pub struct Module {
    pub id: i64,
    pub name: String,
    #[default]
    pub status: ModuleStatus,
    pub created_by_user_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "created_by_user_id")]
    pub creator: BelongsTo<User>,
    #[has_many]
    pub job_listings: HasMany<JobListing>,
    #[has_many]
    pub assignments: HasMany<Assignment>,
    #[has_many]
    pub groups: HasMany<ModuleGroup>,
    #[has_many]
    pub memberships: HasMany<ModuleMembership>,
    #[belongs_to_many(filter = ModuleMembershipPivot::status.eq(ModuleMembershipStatus::Active))]
    pub members: BelongsToMany<User, ModuleMembershipPivot>,
    #[belongs_to_many(filter = ModuleMembershipPivot::status.eq(ModuleMembershipStatus::Active) & ModuleMembershipPivot::role_in_module.eq(RoleInModule::Student))]
    pub assignable_members: BelongsToMany<User, ModuleMembershipPivot>,
    #[belongs_to_many(filter = ModuleMembershipPivot::status.eq(ModuleMembershipStatus::Active) & ModuleMembershipPivot::role_in_module.eq(RoleInModule::Instructor))]
    pub instructors: BelongsToMany<User, ModuleMembershipPivot>,
    #[belongs_to_many]
    pub all_users: BelongsToMany<User, ModuleMembershipPivot>,
}

pub struct ModulePolicy;

#[policy]
impl ModulePolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_global_admin()
    }

    pub async fn view(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_in_module(module.id).await?)
    }

    pub fn create(user: &User) -> bool {
        user.is_global_admin()
    }

    pub async fn update(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(module.id).await?)
    }

    pub fn delete(user: &User) -> bool {
        user.is_global_admin()
    }

    pub async fn view_members(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(module.id).await?)
    }

    pub async fn manage_users(user: &User, module: &Module) -> laravel::Result<bool> {
        Ok(user.is_global_admin() || user.is_instructor_in_module(module.id).await?)
    }
}

#[factory(Module)]
pub struct ModuleFactory;

impl ModuleFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Module> {
        create!(Module {
            name: format!("Module {}", fake.word()),
            status: ModuleStatus::Active,
            creator: User::factory(),
        })
    }

    pub fn archived(self) -> Self {
        self.state(|module, _| module.status(ModuleStatus::Archived))
    }

    pub fn created_by(self, user: &User) -> Self {
        let user_id = user.id;
        self.state(move |module, _| module.created_by_user_id(user_id))
    }
}

#[model]
pub struct ModuleMembership {
    pub id: i64,
    pub module_id: i64,
    pub user_id: i64,
    pub role_in_module: RoleInModule,
    pub module_group_id: Option<i64>,
    pub status: ModuleMembershipStatus,
    pub added_by_user_id: i64,
    pub removed_by_user_id: Option<i64>,
    pub updated_at: Option<Timestamp>,
    #[default]
    pub joined_at: Timestamp,
    pub removed_at: Option<Timestamp>,

    #[belongs_to]
    pub module: BelongsTo<Module>,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to(foreign_key = "module_group_id")]
    pub group: BelongsTo<Option<ModuleGroup>>,
}

#[factory(ModuleMembership)]
pub struct ModuleMembershipFactory;

impl ModuleMembershipFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<ModuleMembership> {
        create!(ModuleMembership {
            module: Module::factory(),
            user: User::factory(),
            role_in_module: RoleInModule::Student,
            status: ModuleMembershipStatus::Active,
            added_by_user_id: 1,
        })
    }
}
