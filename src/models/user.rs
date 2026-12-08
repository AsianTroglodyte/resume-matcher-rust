use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken, policy};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{
    Assignment, GlobalRole, Module, ModuleMembership, ModuleMembershipPivot, ModuleMembershipStatus, RoleInModule,
    Workspace,
};

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub google_sub: Option<String>,
    #[default]
    pub global_role: GlobalRole,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub memberships: HasMany<ModuleMembership>,
    #[belongs_to_many(filter = ModuleMembershipPivot::status.eq(ModuleMembershipStatus::Active))]
    pub modules_part_of: BelongsToMany<Module, ModuleMembershipPivot>,
    #[has_many]
    pub workspaces: HasMany<Workspace>,
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(user.full_name())
    }
}

impl User {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    pub fn is_global_admin(&self) -> bool {
        self.global_role == GlobalRole::Admin
    }

    pub async fn is_in_module(&self, module_id: i64) -> laravel::Result<bool> {
        ModuleMembership::query()
            .filter(
                ModuleMembership::module_id.eq(module_id)
                    & ModuleMembership::user_id.eq(self.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
            )
            .exists()
            .await
    }

    pub async fn is_instructor_in_module(&self, module_id: i64) -> laravel::Result<bool> {
        ModuleMembership::query()
            .filter(
                ModuleMembership::module_id.eq(module_id)
                    & ModuleMembership::user_id.eq(self.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                    & ModuleMembership::role_in_module.eq(RoleInModule::Instructor),
            )
            .exists()
            .await
    }

    pub async fn is_given_assignment(&self, assignment_id: i64) -> laravel::Result<bool> {
        Assignment::query()
            .filter(Assignment::id.eq(assignment_id))
            .scope(|q| Assignment::given_to(q, self))
            .exists()
            .await
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_global_admin()
    }

    pub async fn view(user: &User, target: &User) -> laravel::Result<bool> {
        if user.id == target.id || user.is_global_admin() {
            return Ok(true);
        }

        let target_module_ids = ModuleMembership::query()
            .filter(
                ModuleMembership::user_id.eq(target.id) & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
            )
            .select_column(ModuleMembership::module_id);

        ModuleMembership::query()
            .filter(
                ModuleMembership::user_id.eq(user.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                    & ModuleMembership::role_in_module.eq(RoleInModule::Instructor)
                    & ModuleMembership::module_id.is_in(target_module_ids),
            )
            .exists()
            .await
    }

    pub fn create(_user: &User) -> bool {
        false
    }

    pub fn update(_user: &User, _target: &User) -> bool {
        false
    }

    pub fn delete(_user: &User, _target: &User) -> bool {
        false
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            first_name: fake.first_name(),
            last_name: fake.last_name(),
            email: fake.unique().email(),
            google_sub: None::<String>,
            global_role: GlobalRole::User,
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn admin(self) -> Self {
        self.state(|user, _| user.global_role(GlobalRole::Admin))
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
