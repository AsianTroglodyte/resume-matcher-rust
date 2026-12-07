use std::collections::HashSet;

use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;

use crate::models::{
    Assignment, AssignmentPolicy, JobListing, JobListingPolicy, Module, ModuleMembership,
    ModuleMembershipStatus, ModulePolicy, ModuleStatus, RoleInModule, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreModuleInput {
    #[validate(required, min_length(3), max_length(255))]
    pub name: String,
    #[serde(default)]
    #[validate(each(exists(User::id)))]
    pub instructor_ids: Vec<i64>,
    #[serde(default)]
    #[validate(each(exists(User::id)))]
    pub student_ids: Vec<i64>,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    let modules = if user.is_global_admin() {
        Module::query().order_by(Module::name).get().await?
    } else {
        let member_module_ids = ModuleMembership::query()
            .filter(
                ModuleMembership::user_id.eq(user.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
            )
            .select_column(ModuleMembership::module_id);

        Module::query()
            .filter(Module::id.is_in(member_module_ids))
            .order_by(Module::name)
            .get()
            .await?
    };

    Ok(view("dashboard.modules.index", data! { modules }))
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    user.authorize(ModulePolicy::create, ()).await?;

    Ok(view("dashboard.modules.create", ()))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StoreModuleInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ModulePolicy::create, ()).await?;

    let mut seen_instructors = HashSet::new();
    for &id in &form.instructor_ids {
        if !seen_instructors.insert(id) {
            invalid!(instructor_ids => "Duplicate instructor selected.");
        }
    }

    let mut seen_students = HashSet::new();
    for (idx, &id) in form.student_ids.iter().enumerate() {
        if !seen_students.insert(id) {
            invalid!(student_ids => "Duplicate student selected.");
        }
        if seen_instructors.contains(&id) {
            invalid!(format!("student_ids.{idx}") => "A user cannot be both an instructor and a student.");
        }
    }

    let creator_id = user.id;
    let module = db::transaction(async move |_| {
        let module = create!(Module {
            name: form.name.clone(),
            status: ModuleStatus::Active,
            created_by_user_id: creator_id,
        })
        .await?;

        for &user_id in &form.instructor_ids {
            create!(ModuleMembership {
                module_id: module.id,
                user_id,
                role_in_module: RoleInModule::Instructor,
                status: ModuleMembershipStatus::Active,
                added_by_user_id: creator_id,
            })
            .await?;
        }

        for &user_id in &form.student_ids {
            create!(ModuleMembership {
                module_id: module.id,
                user_id,
                role_in_module: RoleInModule::Student,
                status: ModuleMembershipStatus::Active,
                added_by_user_id: creator_id,
            })
            .await?;
        }

        Ok::<_, laravel::Error>(module)
    })
    .await?;

    Ok(redirect!(show, &module))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    module: Module,
) -> laravel::Result<View> {
    user.authorize(ModulePolicy::view, &module).await?;

    let all_listings = JobListing::query()
        .filter(JobListing::module_id.eq(module.id))
        .order_by(JobListing::name)
        .get()
        .await?;

    let mut job_listings = Vec::new();
    for listing in all_listings {
        if user.can(JobListingPolicy::view, &listing).await? {
            job_listings.push(listing);
        }
    }

    let can_manage = user.can(ModulePolicy::update, &module).await?;
    let all_assignments = Assignment::query()
        .filter(Assignment::module_id.eq(module.id))
        .order_by(Assignment::id)
        .get()
        .await?;

    let mut assignments = Vec::new();
    for assignment in all_assignments {
        if can_manage || user.can(AssignmentPolicy::view, &assignment).await? {
            assignments.push(assignment);
        }
    }

    Ok(view(
        "dashboard.modules.show",
        data! {
            module,
            job_listings,
            assignments,
            can_manage,
        },
    ))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    module: Module,
) -> laravel::Result<Redirect> {
    user.authorize(ModulePolicy::delete, ()).await?;

    module.delete().await?;

    Ok(redirect!(index))
}
