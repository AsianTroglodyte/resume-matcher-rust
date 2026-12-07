use std::collections::HashMap;

use serde::Serialize;

use crate::models::{
    ModuleGroup, ModuleMembership, ModuleMembershipStatus, RoleInModule, User,
};

#[derive(Clone, Debug, Serialize)]
pub struct CandidateUser {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub picker_note: Option<String>,
}

pub async fn module_student_candidates(
    module_id: i64,
    except_group_id: Option<i64>,
    search_query: Option<&str>,
    exclude_ids: &[i64],
) -> laravel::Result<Vec<CandidateUser>> {
    let mut memberships_query = ModuleMembership::query().filter(
        ModuleMembership::module_id.eq(module_id)
            & ModuleMembership::status.eq(ModuleMembershipStatus::Active)
            & ModuleMembership::role_in_module.eq(RoleInModule::Student),
    );

    if let Some(group_id) = except_group_id {
        memberships_query = memberships_query.filter(
            ModuleMembership::module_group_id.is_null()
                | ModuleMembership::module_group_id.ne(group_id),
        );
    }

    let memberships = memberships_query.get().await?;
    if memberships.is_empty() {
        return Ok(Vec::new());
    }

    let group_names: HashMap<i64, String> = ModuleGroup::query()
        .filter(ModuleGroup::module_id.eq(module_id))
        .get()
        .await?
        .into_iter()
        .map(|g| (g.id, g.name))
        .collect();

    let note_by_user: HashMap<i64, Option<String>> = memberships
        .iter()
        .map(|m| {
            let note = m
                .module_group_id
                .and_then(|gid| group_names.get(&gid).cloned());
            (m.user_id, note)
        })
        .collect();

    let user_ids: Vec<i64> = memberships
        .into_iter()
        .map(|m| m.user_id)
        .filter(|id| !exclude_ids.contains(id))
        .collect();

    if user_ids.is_empty() {
        return Ok(Vec::new());
    }

    let users = User::query()
        .filter(User::id.is_in(user_ids))
        .order_by(User::last_name)
        .order_by(User::first_name)
        .get()
        .await?;

    let needle = search_query.map(|q| q.trim().to_lowercase());
    Ok(users
        .into_iter()
        .filter(|u| {
            let Some(ref q) = needle else {
                return true;
            };
            if q.is_empty() {
                return true;
            }
            let haystack = format!("{} {}; {}", u.first_name, u.last_name, u.email).to_lowercase();
            haystack.contains(q)
        })
        .map(|u| {
            let picker_note = note_by_user.get(&u.id).cloned().flatten();
            CandidateUser {
                id: u.id,
                first_name: u.first_name,
                last_name: u.last_name,
                email: u.email,
                picker_note,
            }
        })
        .collect())
}
