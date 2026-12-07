use std::collections::HashSet;

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::module_members::CandidateSearchQuery;
use crate::models::{Module, ModulePolicy, User};
use crate::support::{
    CandidateUser, module_student_candidates, normalize_unique_emails, parse_email_list,
};

#[laravel::input]
#[validate(authenticated)]
pub struct ParseCsvUsersInput {
    pub module_id: Option<i64>,
    pub csv_string: Option<String>,
    #[validate(file, extensions("csv", "txt"), max_kilobytes(2048))]
    pub emails_csv_file: Option<UploadedFile>,
}

pub async fn candidates(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<CandidateSearchQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(ModulePolicy::create, ()).await?;

    let needle = query.q.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(Json(serde_json::json!({ "users": [] })));
    }

    let mut users_query = User::query();
    if !query.exclude.is_empty() {
        users_query = users_query.filter(User::id.is_not_in(query.exclude));
    }

    let users = users_query
        .order_by(User::last_name)
        .order_by(User::first_name)
        .get()
        .await?;

    let matches: Vec<CandidateUser> = users
        .into_iter()
        .filter(|u| {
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

pub async fn parse_csv(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<ParseCsvUsersInput>,
) -> laravel::Result<Json<serde_json::Value>> {
    let raw_text = if let Some(file) = form.emails_csv_file {
        let bytes = file.bytes().await?;
        let Ok(text) = String::from_utf8(bytes) else {
            invalid!(email_list => "Could not read uploaded CSV file as UTF-8.");
        };
        text
    } else if let Some(csv) = form.csv_string {
        csv
    } else {
        invalid!(email_list => "No list content");
    };

    let parsed = parse_email_list(&raw_text)?;
    let emails = normalize_unique_emails(&parsed)?;

    let candidates = if let Some(module_id) = form.module_id {
        let module = Module::find_or_fail(module_id).await?;
        user.authorize(ModulePolicy::update, &module).await?;
        module_student_candidates(module.id, None, None, &[]).await?
    } else {
        user.authorize(ModulePolicy::create, ()).await?;
        User::query()
            .filter(User::email.is_in(emails.clone()))
            .order_by(User::last_name)
            .order_by(User::first_name)
            .get()
            .await?
            .into_iter()
            .map(|u| CandidateUser {
                id: u.id,
                first_name: u.first_name,
                last_name: u.last_name,
                email: u.email,
                picker_note: None,
            })
            .collect()
    };

    let email_set: HashSet<&str> = emails.iter().map(String::as_str).collect();
    let matched: Vec<CandidateUser> = candidates
        .into_iter()
        .filter(|u| email_set.contains(u.email.as_str()))
        .collect();

    let found_emails: HashSet<&str> = matched.iter().map(|u| u.email.as_str()).collect();
    let missing: Vec<String> = emails
        .iter()
        .filter(|e| !found_emails.contains(e.as_str()))
        .cloned()
        .collect();

    if !missing.is_empty() {
        let prefix = if form.module_id.is_some() {
            "Not a student in this module: "
        } else {
            "No account exists for: "
        };
        invalid!(emails => format!("{prefix}{}", missing.join(", ")));
    }

    Ok(Json(serde_json::json!({ "users": matched })))
}
