use laravel::foundation::ApplicationBuilder;
use laravel::validation::PasswordRule;
use laravel::{Application, inertia, model};

use crate::http::json_api;
use crate::http::middleware::HandleInertiaRequests;
use crate::models::User;
use crate::{lang, routes};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            app.instance(PasswordRule::min(8).letters().numbers());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_errors(|errors, _| {
            json_api::render_errors(errors);
        })
        .with_middleware(|middleware, _| {
            middleware.trust_proxies(["*"]);

            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });

            middleware.api(|api| {
                api.prepend(lang::set_locale);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
