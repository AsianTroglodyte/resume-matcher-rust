use std::collections::HashMap;

use laravel::db;
use laravel::http::UploadedFile;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::models::{
    Module, ModuleMembership, ModuleMembershipStatus, ModulePolicy, RoleInModule, User,
};
use crate::support::{
    CandidateUser, normalize_unique_emails, parse_email_list, release_inaccessible_claims,
};

#[derive(Serialize)]
pub struct MemberRow {
    pub user: User,
    pub role_in_module: RoleInModule,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddSingleMemberInput {
    pub role_in_module: RoleInModule,
    #[transform(lowercase)]
    #[validate(required, email, exists(User::email))]
    pub new_member_email: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RemoveMemberInput {
    #[validate(required)]
    pub user_id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BulkAddMembersInput {
    pub role_in_module: RoleInModule,
    #[serde(default)]
    pub emails: Vec<String>,
    pub csv_string: Option<String>,
    #[validate(file, extensions("csv", "txt"), max_kilobytes(2048))]
    pub emails_csv_file: Option<UploadedFile>,
}

#[laravel::query]
pub struct CandidateSearchQuery {
    #[default]
    pub q: String,
    #[serde(default)]
    pub exclude: Vec<i64>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    module: Module,
) -> laravel::Result<View> {
    user.authorize(ModulePolicy::manage_users, &module).await?;

    let memberships = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
        )
        .get()
        .await?;

    let members = if memberships.is_empty() {
        Vec::new()
    } else {
        let role_by_user: HashMap<i64, RoleInModule> = memberships
            .iter()
            .map(|m| (m.user_id, m.role_in_module))
            .collect();
        let user_ids: Vec<i64> = memberships.into_iter().map(|m| m.user_id).collect();
        User::query()
            .filter(User::id.is_in(user_ids))
            .order_by(User::last_name)
            .order_by(User::first_name)
            .get()
            .await?
            .into_iter()
            .map(|u| {
                let role_in_module = role_by_user[&u.id];
                MemberRow {
                    user: u,
                    role_in_module,
                }
            })
            .collect()
    };

    Ok(view(
        "dashboard.modules.members.index",
        data! { module, members },
    ))
}

pub async fn store(
    Authenticated(actor): Authenticated<User>,
    module: Module,
    Valid(form): Valid<AddSingleMemberInput>,
) -> laravel::Result<Redirect> {
    actor.authorize(ModulePolicy::manage_users, &module).await?;

    let target = User::query()
        .filter(User::email.eq(&form.new_member_email))
        .first_or_fail()
        .await?;

    let existing = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id) & ModuleMembership::user_id.eq(target.id),
        )
        .first()
        .await?;

    if let Some(mut membership) = existing {
        if membership.status == ModuleMembershipStatus::Active {
            invalid!(new_member_email => "This user is already an active member of the module.");
        }

        update!(membership {
            role_in_module: form.role_in_module,
            status: ModuleMembershipStatus::Active,
            removed_by_user_id: None::<i64>,
            removed_at: None::<laravel::time::Timestamp>,
            added_by_user_id: actor.id,
        })
        .await?;
    } else {
        create!(ModuleMembership {
            module_id: module.id,
            user_id: target.id,
            role_in_module: form.role_in_module,
            status: ModuleMembershipStatus::Active,
            added_by_user_id: actor.id,
            removed_by_user_id: None::<i64>,
        })
        .await?;
    }

    Ok(redirect!(index, &module))
}

pub async fn bulk_store(
    Authenticated(actor): Authenticated<User>,
    module: Module,
    Valid(form): Valid<BulkAddMembersInput>,
) -> laravel::Result<Redirect> {
    actor.authorize(ModulePolicy::manage_users, &module).await?;

    let raw_emails = collect_emails_from_input(
        form.emails,
        form.csv_string,
        form.emails_csv_file,
    )
    .await?;

    let emails = normalize_unique_emails(&raw_emails)?;
    let users = User::query()
        .filter(User::email.is_in(emails.clone()))
        .get()
        .await?;

    let found_emails: std::collections::HashSet<&str> =
        users.iter().map(|u| u.email.as_str()).collect();
    let unknown: Vec<String> = emails
        .iter()
        .filter(|e| !found_emails.contains(e.as_str()))
        .cloned()
        .collect();
    if !unknown.is_empty() {
        invalid!(emails => format!("No account exists for: {}", unknown.join(", ")));
    }

    let user_ids: Vec<i64> = users.iter().map(|u| u.id).collect();
    let memberships = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::user_id.is_in(user_ids),
        )
        .get()
        .await?;

    let membership_by_user: HashMap<i64, ModuleMembership> =
        memberships.into_iter().map(|m| (m.user_id, m)).collect();

    let already_active: Vec<String> = users
        .iter()
        .filter(|u| {
            membership_by_user
                .get(&u.id)
                .is_some_and(|m| m.status == ModuleMembershipStatus::Active)
        })
        .map(|u| u.email.clone())
        .collect();
    if !already_active.is_empty() {
        invalid!(emails => format!("Already active in this module: {}", already_active.join(", ")));
    }

    let actor_id = actor.id;
    let module_id = module.id;
    let role = form.role_in_module;
    db::transaction(async move |_| {
        for user in users {
            if let Some(mut existing) = membership_by_user.get(&user.id).cloned() {
                update!(existing {
                    role_in_module: role,
                    status: ModuleMembershipStatus::Active,
                    added_by_user_id: actor_id,
                    removed_by_user_id: None::<i64>,
                    removed_at: None::<laravel::time::Timestamp>,
                    joined_at: laravel::now(),
                })
                .await?;
            } else {
                create!(ModuleMembership {
                    module_id,
                    user_id: user.id,
                    role_in_module: role,
                    status: ModuleMembershipStatus::Active,
                    added_by_user_id: actor_id,
                    joined_at: laravel::now(),
                })
                .await?;
            }
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(redirect!(index, &module)
        .with("membership_message", "Users added to module.")
        .with("membership_type", "success"))
}

pub async fn destroy(
    Authenticated(actor): Authenticated<User>,
    module: Module,
    Valid(form): Valid<RemoveMemberInput>,
) -> laravel::Result<Redirect> {
    actor.authorize(ModulePolicy::manage_users, &module).await?;

    let Some(mut membership) = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::user_id.eq(form.user_id),
        )
        .first()
        .await?
    else {
        invalid!(user_id => "The selected user is not a member of this module.");
    };

    update!(membership {
        status: ModuleMembershipStatus::Removed,
        removed_by_user_id: Some(actor.id),
        removed_at: laravel::now(),
        module_group_id: None::<i64>,
    })
    .await?;

    release_inaccessible_claims(module.id, &[form.user_id]).await?;

    Ok(redirect!(index, &module)
        .with("membership_message", "User removed.")
        .with("membership_type", "success"))
}

pub async fn candidates(
    Authenticated(actor): Authenticated<User>,
    module: Module,
    Query(query): Query<CandidateSearchQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    actor.authorize(ModulePolicy::manage_users, &module).await?;

    let active_ids = ModuleMembership::query()
        .filter(
            ModuleMembership::module_id.eq(module.id)
                & ModuleMembership::status.eq(ModuleMembershipStatus::Active),
        )
        .pluck(ModuleMembership::user_id)
        .await?;

    let mut users_query = User::query();
    let mut all_exclude = active_ids;
    all_exclude.extend(query.exclude);
    if !all_exclude.is_empty() {
        users_query = users_query.filter(User::id.is_not_in(all_exclude));
    }

    let users = users_query
        .order_by(User::last_name)
        .order_by(User::first_name)
        .get()
        .await?;

    let needle = query.q.trim().to_lowercase();
    let matches: Vec<CandidateUser> = users
        .into_iter()
        .filter(|u| {
            if needle.is_empty() {
                return false;
            }
            let haystack = format!("{} {}; {}", u.first_name, u.last_name, u.email).to_lowercase();
            haystack.contains(&needle)
        })
        .take(25)
        .map(|u| CandidateUser {
            id: u.id,
            first_name: u.first_name,
            last_name: u.last_name,
            email: u.email,
            picker_note: None,
        })
        .collect();

    Ok(Json(serde_json::json!({ "users": matches })))
}

pub async fn collect_emails_from_input(
    emails: Vec<String>,
    csv_string: Option<String>,
    csv_file: Option<UploadedFile>,
) -> laravel::Result<Vec<String>> {
    if !emails.is_empty() {
        return Ok(emails);
    }

    if let Some(file) = csv_file {
        let bytes = file.bytes().await?;
        let Ok(text) = String::from_utf8(bytes) else {
            invalid!(email_list => "Could not read uploaded CSV file as UTF-8.");
        };
        return parse_email_list(&text);
    }

    if let Some(csv) = csv_string {
        return parse_email_list(&csv);
    }

    invalid!(emails => "You did not select any users.");
}
