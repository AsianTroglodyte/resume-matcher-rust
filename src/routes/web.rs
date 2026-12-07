use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    admin_users, auth, home, job_listing_claims, module_assignments, module_groups,
    module_job_listings, module_members, module_settings, modules, submissions, user_pickers,
    users, verification, workspace_evaluations, workspaces,
};

pub fn routes(route: &mut Router) {
    route.get("/", home::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/register", auth::show_register);
        route.post("/register", auth::register);
        route.get("/login", auth::show_login);
        route.post("/login", auth::login);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/email/verify", verification::notice);
        route.get("/email/verify/{id}/{hash}", verification::verify);
        route
            .post("/email/verification-notification", verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route.post("/logout", auth::logout);
    });

    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/user/profile", users::profile);
            route.get("/user/show/{user}", users::show);
            route.patch("/user/profile/update-password", users::update_password);
            route.patch("/user/profile/update-name", users::update_name);

            route.get("/dashboard/admin/users", admin_users::index);

            route.get("/dashboard/users/candidates", user_pickers::candidates);
            route.post("/dashboard/users/parse-csv", user_pickers::parse_csv);

            route.get("/dashboard/workspaces", workspaces::index);
            route.post("/dashboard/workspaces", workspaces::store);
            route.get("/dashboard/workspaces/{workspace}", workspaces::show);
            route.patch("/dashboard/workspaces/{workspace}", workspaces::update);
            route.delete("/dashboard/workspaces/{workspace}", workspaces::destroy);
            route.get("/dashboard/workspaces/{workspace}/test", workspaces::test_pending);

            route.post("/dashboard/workspaces/{workspace}", workspace_evaluations::store);
            route.scope_bindings().group(|route| {
                route.get(
                    "/dashboard/workspaces/{workspace}/evaluations/{evaluation}",
                    workspace_evaluations::show,
                );
                route.get(
                    "/dashboard/workspaces/{workspace}/evaluations/{evaluation}/status",
                    workspace_evaluations::status,
                );
                route.post(
                    "/dashboard/workspaces/{workspace}/evaluations/{evaluation}/retry",
                    workspace_evaluations::retry,
                );
            });

            route.get("/dashboard/modules", modules::index);
            route.post("/dashboard/modules", modules::store);
            route.get("/dashboard/modules/create", modules::create);
            route.get("/dashboard/modules/{module}", modules::show);
            route.delete("/dashboard/modules/{module}", modules::destroy);

            route.get(
                "/dashboard/modules/{module}/settings/index",
                module_settings::index,
            );
            route.patch(
                "/dashboard/modules/{module}/settings/index",
                module_settings::update,
            );

            route.get(
                "/dashboard/modules/{module}/members/index",
                module_members::index,
            );
            route.post(
                "/dashboard/modules/{module}/members/index",
                module_members::store,
            );
            route.post(
                "/dashboard/modules/{module}/members/bulk",
                module_members::bulk_store,
            );
            route.delete(
                "/dashboard/modules/{module}/members/index",
                module_members::destroy,
            );
            route.get(
                "/dashboard/modules/{module}/members/candidates",
                module_members::candidates,
            );

            route.get(
                "/dashboard/modules/{module}/groups",
                module_groups::index,
            );
            route.post(
                "/dashboard/modules/{module}/groups",
                module_groups::store,
            );
            route.get(
                "/dashboard/modules/{module}/student-candidates",
                module_groups::module_student_candidate_search,
            );

            route.scope_bindings().group(|route| {
                route.get(
                    "/dashboard/modules/{module}/groups/{module_group}",
                    module_groups::show,
                );
                route.patch(
                    "/dashboard/modules/{module}/groups/{module_group}",
                    module_groups::update,
                );
                route.delete(
                    "/dashboard/modules/{module}/groups/{module_group}",
                    module_groups::destroy,
                );
                route.post(
                    "/dashboard/modules/{module}/groups/{module_group}/members",
                    module_groups::add_members,
                );
                route.delete(
                    "/dashboard/modules/{module}/groups/{module_group}/members",
                    module_groups::remove_member,
                );
                route.get(
                    "/dashboard/modules/{module}/groups/{module_group}/candidates",
                    module_groups::group_candidates,
                );

                route.post(
                    "/dashboard/modules/{module}/job-listings",
                    module_job_listings::store,
                );
                route.patch(
                    "/dashboard/modules/{module}/job-listings/{job_listing}",
                    module_job_listings::update,
                );
                route.delete(
                    "/dashboard/modules/{module}/job-listings/{job_listing}",
                    module_job_listings::destroy,
                );

                route.get(
                    "/dashboard/modules/{module}/assignment/create",
                    module_assignments::create_form,
                );
                route.post(
                    "/dashboard/modules/{module}/assignment/create",
                    module_assignments::store,
                );
                route.get(
                    "/dashboard/modules/{module}/assignment/{assignment}",
                    module_assignments::show,
                );
                route.get(
                    "/dashboard/modules/{module}/assignment/{assignment}/edit",
                    module_assignments::edit,
                );
                route.patch(
                    "/dashboard/modules/{module}/assignment/{assignment}",
                    module_assignments::update_assignment,
                );
                route.delete(
                    "/dashboard/modules/{module}/assignment/{assignment}",
                    module_assignments::destroy,
                );

                route.post(
                    "/dashboard/modules/{module}/assignments/{assignment}",
                    submissions::store,
                );
                route.delete(
                    "/dashboard/modules/{module}/assignments/{assignment}",
                    submissions::destroy,
                );
                route.get(
                    "/dashboard/modules/{module}/assignments/{assignment}/submission/{submission}",
                    submissions::show,
                );
                route.get(
                    "/dashboard/modules/{module}/assignments/{assignment}/submission/{submission}/status",
                    submissions::status,
                );
                route.post(
                    "/dashboard/modules/{module}/assignments/{assignment}/submission/{submission}/retry",
                    submissions::retry,
                );

                route.put(
                    "/dashboard/modules/{module}/assignments/{assignment}/claim",
                    job_listing_claims::update,
                );
                route.delete(
                    "/dashboard/modules/{module}/assignments/{assignment}/claim",
                    job_listing_claims::destroy,
                );
            });
        });

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
