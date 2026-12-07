use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::http::UploadedFile;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};
use laravel::view::View;
use serde::Serialize;

use crate::http::handlers::module_members::{CandidateSearchQuery, collect_emails_from_input};
use crate::models::{
    Assignment, Module, ModuleGroup, ModuleGroupPolicy, ModuleMembership, ModuleMembershipStatus,
    RoleInModule, User,
};
use crate::support::{
    module_student_candidates, normalize_unique_emails, release_inaccessible_claims,
};

#[derive(Serialize)]
pub struct GroupRow {
    pub id: i64,
    pub module_id: i64,
    pub name: String,
    pub members_count: i64,
    pub assignments_count: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGroupInput {
    #[validate(required, max_length(255))]
    pub name: String,
    #[serde(default)]
    pub student_ids: Vec<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGroupInput {
    #[validate(required, max_length(255))]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RemoveGroupMemberInput {
    #[validate(required)]
    pub user_id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddGroupMembersInput {
    #[serde(default)]
    pub emails: Vec<String>,
    pub csv_string: Option<String>,
    #[validate(file, extensions("csv", "txt"), max_kilobytes(2048))]
    pub emails_csv_file: Option<UploadedFile>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    module: Module,
) -> laravel::Result<View> {
    user.authorize(ModuleGroupPolicy::view_any, &module).await?;

    let groups = ModuleGroup::query()
        .filter(ModuleGroup::module_id.eq(module.id))
        .order_by(ModuleGroup::name)
        .get()
        .await?;

    let memberships = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                & ModuleMembership::module_group_id.is_not_null(),
        )
        .get()
        .await?;

    let mut member_counts: HashMap<i64, i64> = HashMap::new();
    for m in memberships {
        if let Some(gid) = m.module_group_id {
            *member_counts.entry(gid).or_default() += 1;
        }
    }

    let assignments = Assignment::query()
        .filter(Assignment::module_id.eq(module.id) & Assignment::module_group_id.is_not_null())
        .get()
        .await?;

    let mut assignment_counts: HashMap<i64, i64> = HashMap::new();
    for a in assignments {
        if let Some(gid) = a.module_group_id {
            *assignment_counts.entry(gid).or_default() += 1;
        }
    }

    let group_rows: Vec<GroupRow> = groups
        .into_iter()
        .map(|g| GroupRow {
            id: g.id,
            module_id: g.module_id,
            name: g.name,
            members_count: member_counts.get(&g.id).copied().unwrap_or(0),
            assignments_count: assignment_counts.get(&g.id).copied().unwrap_or(0),
        })
        .collect();

    Ok(view(
        "dashboard.modules.groups.index",
        data! { module, groups => group_rows },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    module: Module,
    group: ModuleGroup,
) -> laravel::Result<View> {
    user.authorize(ModuleGroupPolicy::view, &group).await?;

    let member_ids = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::module_group_id.eq(group.id)
                & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
        )
        .pluck(ModuleMembership::user_id)
        .await?;

    let members = if member_ids.is_empty() {
        Vec::new()
    } else {
        User::query()
            .filter(User::id.is_in(member_ids))
            .order_by(User::last_name)
            .order_by(User::first_name)
            .get()
            .await?
    };

    Ok(view(
        "dashboard.modules.groups.show",
        data! { module, group, members },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    module: Module,
    Valid(form): Valid<StoreGroupInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ModuleGroupPolicy::create, &module).await?;

    let name_taken = ModuleGroup::query()
        .filter(ModuleGroup::module_id.eq(module.id) & ModuleGroup::name.eq(&form.name))
        .exists()
        .await?;
    if name_taken {
        invalid!(name => "A group with this name already exists in this module.");
    }

    if !form.student_ids.is_empty() {
        let mut errors = InvalidInput::new();
        let mut seen = HashSet::new();
        for (idx, &sid) in form.student_ids.iter().enumerate() {
            if !seen.insert(sid) {
                errors.add(format!("student_ids.{idx}"), "Duplicate student selected.");
                continue;
            }

            let is_active_student = ModuleMembership::query()
                .filter(
                    ModuleMembership::module_id.eq(module.id)
                        & ModuleMembership::user_id.eq(sid)
                        & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                        & ModuleMembership::role_in_module.eq(RoleInModule::Student),
                )
                .exists()
                .await?;
            if !is_active_student {
                errors.add(
                    format!("student_ids.{idx}"),
                    "Only active students of this module can be added to a group.",
                );
            }
        }
        if !errors.is_empty() {
            return Err(errors.into());
        }
    }

    let module_id = module.id;
    let student_ids = form.student_ids.clone();
    let group_name = form.name;

    db::transaction(async move |_| {
        let group = create!(ModuleGroup {
            module_id,
            name: group_name,
        })
        .await?;

        if !student_ids.is_empty() {
            let memberships = ModuleMembership::query()
                .filter(
                    ModuleMembership::module_id.eq(module_id)
                        & ModuleMembership::user_id.is_in(student_ids.clone()),
                )
                .get()
                .await?;

            for mut m in memberships {
                update!(m {
                    module_group_id: Some(group.id),
                })
                .await?;
            }

            release_inaccessible_claims(module_id, &student_ids).await?;
        }

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(redirect!(index, &module))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    module: Module,
    mut group: ModuleGroup,
    Valid(form): Valid<UpdateGroupInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ModuleGroupPolicy::update, &group).await?;

    let name_taken = ModuleGroup::query()
        .filter(
            ModuleGroup::module_id.eq(module.id)
                & ModuleGroup::name.eq(&form.name)
                & ModuleGroup::id.ne(group.id),
        )
        .exists()
        .await?;
    if name_taken {
        invalid!(name => "A group with this name already exists in this module.");
    }

    update!(group {
        name: form.name,
    })
    .await?;

    Ok(redirect!(index, &module))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    module: Module,
    group: ModuleGroup,
) -> laravel::Result<Redirect> {
    user.authorize(ModuleGroupPolicy::delete, &group).await?;

    let has_assignments = Assignment::query()
        .filter(Assignment::module_group_id.eq(group.id))
        .exists()
        .await?;
    if has_assignments {
        invalid!(group => format!("{} still has assignments. Re-target or delete them before deleting the group.", group.name));
    }

    group.delete().await?;

    Ok(redirect!(index, &module))
}

pub async fn add_members(
    Authenticated(user): Authenticated<User>,
    module: Module,
    group: ModuleGroup,
    Valid(form): Valid<AddGroupMembersInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ModuleGroupPolicy::update, &group).await?;

    let raw_emails =
        collect_emails_from_input(form.emails, form.csv_string, form.emails_csv_file).await?;
    let emails = normalize_unique_emails(&raw_emails)?;

    let users = User::query()
        .filter(User::email.is_in(emails.clone()))
        .get()
        .await?;

    let user_ids: Vec<i64> = users.iter().map(|u| u.id).collect();
    let memberships = if user_ids.is_empty() {
        Vec::new()
    } else {
        ModuleMembership::query()
            .filter(
                ModuleMembership::module_id.eq(module.id)
                    & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
                    & ModuleMembership::role_in_module.eq(RoleInModule::Student)
                    & ModuleMembership::user_id.is_in(user_ids),
            )
            .get()
            .await?
    };

    let member_user_ids: HashSet<i64> = memberships.iter().map(|m| m.user_id).collect();
    let student_emails: HashSet<&str> = users
        .iter()
        .filter(|u| member_user_ids.contains(&u.id))
        .map(|u| u.email.as_str())
        .collect();

    let not_students: Vec<String> = emails
        .iter()
        .filter(|e| !student_emails.contains(e.as_str()))
        .cloned()
        .collect();
    if !not_students.is_empty() {
        invalid!(emails => format!("Not a student in this module: {}", not_students.join(", ")));
    }

    let moved_user_ids: Vec<i64> = memberships.iter().map(|m| m.user_id).collect();
    for mut m in memberships {
        update!(m {
            module_group_id: Some(group.id),
        })
        .await?;
    }

    release_inaccessible_claims(module.id, &moved_user_ids).await?;

    Ok(redirect!(show, &module, &group)
        .with("group_status_message", format!("Students added to {}.", group.name))
        .with("group_status_type", "success"))
}

pub async fn remove_member(
    Authenticated(user): Authenticated<User>,
    module: Module,
    group: ModuleGroup,
    Valid(form): Valid<RemoveGroupMemberInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ModuleGroupPolicy::update, &group).await?;

    let Some(mut membership) = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::module_group_id.eq(group.id)
                & ModuleMembership::user_id.eq(form.user_id),
        )
        .first()
        .await?
    else {
        invalid!(user_id => "Student is not in this group.");
    };

    update!(membership {
        module_group_id: None::<i64>,
    })
    .await?;

    release_inaccessible_claims(module.id, &[form.user_id]).await?;

    Ok(redirect!(show, &module, &group)
        .with("group_status_message", "Student removed from group.")
        .with("group_status_type", "success"))
}

pub async fn group_candidates(
    Authenticated(user): Authenticated<User>,
    module: Module,
    group: ModuleGroup,
    Query(query): Query<CandidateSearchQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(ModuleGroupPolicy::update, &group).await?;

    if query.q.trim().is_empty() {
        return Ok(Json(serde_json::json!({ "users": [] })));
    }

    let users = module_student_candidates(
        module.id,
        Some(group.id),
        Some(&query.q),
        &query.exclude,
    )
    .await?;

    Ok(Json(serde_json::json!({ "users": users })))
}

pub async fn module_student_candidate_search(
    Authenticated(user): Authenticated<User>,
    module: Module,
    Query(query): Query<CandidateSearchQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(ModuleGroupPolicy::view_any, &module).await?;

    if query.q.trim().is_empty() {
        return Ok(Json(serde_json::json!({ "users": [] })));
    }

    let users = module_student_candidates(module.id, None, Some(&query.q), &query.exclude).await?;

    Ok(Json(serde_json::json!({ "users": users })))
}
