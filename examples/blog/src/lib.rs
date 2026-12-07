pub mod http;
pub mod models;
pub mod routes;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_jsonapi::Api;
use laravel_jsonapi::openapi::SecurityScheme;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_providers(|providers| {
            providers.add(
                Api::new()
                    .title("Blog API")
                    .version("1.0.0")
                    .description("Posts, comments, and the people who write them.")
                    .security("token", SecurityScheme::bearer().description("A user's API token."))
                    .tag("Posts", "Reading and writing blog posts."),
            );
        })
        .with_routing(|routing, _| {
            routing.api(routes::api);
        })
}

/// The application for tests, with a fresh in-memory database.
pub fn testing() -> Application {
    configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_NAME", "Blog"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
        ])
        .refresh_database()
        .create()
}
