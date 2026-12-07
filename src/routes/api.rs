use laravel::prelude::*;
use serde_json::json;

use crate::config::services::AppRelease;

pub fn routes(route: &mut Router) {
    route.get("/version", async || {
        let app_version = laravel::config().section::<AppRelease>().version.clone();
        Json(json!({
            "app_version": app_version,
            "laravel": laravel::VERSION,
        }))
    });

    route.fallback(async || laravel::abort(404));
}
