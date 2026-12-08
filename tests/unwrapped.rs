//! `Api::without_wrapping` is process-wide, so these tests run in their own binary.

use laravel::Application;
use laravel::http::Created;
use laravel::testing::prelude::*;
use laravel_jsonapi::{Api, JsonResource, ResourceResponse, operation};

#[derive(JsonResource)]
pub struct UserResource {
    pub id: u64,
}

#[derive(JsonResource)]
#[resource(wrap = "team")]
pub struct TeamResource {
    pub id: u64,
}

#[operation]
async fn show() -> UserResource {
    UserResource { id: 1 }
}

#[operation]
async fn index() -> ResourceResponse<Vec<UserResource>> {
    ResourceResponse::new(vec![UserResource { id: 1 }, UserResource { id: 2 }])
}

#[operation]
async fn store() -> ResourceResponse<Created<UserResource>> {
    ResourceResponse::new(Created(UserResource { id: 3 })).additional("message", "Created.")
}

#[operation]
async fn team() -> TeamResource {
    TeamResource { id: 9 }
}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(Api::new().without_wrapping());
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/users", index);
                route.post("/users", store);
                route.get("/users/1", show);
                route.get("/team", team);
            });
        })
        .create()
}

#[laravel::test(app = app)]
async fn resources_render_without_data(app: Application) {
    assert_eq!(app.get("/api/users/1").await.json(), json!({ "id": 1 }));
    assert_eq!(app.get("/api/users").await.json(), json!([{ "id": 1 }, { "id": 2 }]));
    // A resource's own wrapper still applies.
    assert_eq!(app.get("/api/team").await.json(), json!({ "team": { "id": 9 } }));
    // `additional` needs somewhere to put the resource, so it goes under `data`, as in Laravel.
    let response = app.post("/api/users").await;
    response.assert_status(201);
    assert_eq!(response.json(), json!({ "data": { "id": 3 }, "message": "Created." }));

    let doc = app.get("/docs/api.json").await.json();
    let schema =
        |path: &str| doc["paths"][path]["get"]["responses"]["200"]["content"]["application/json"]["schema"].clone();
    assert_eq!(
        schema("/users/1"),
        json!({ "$ref": "#/components/schemas/UserResource" })
    );
    assert_eq!(
        schema("/users"),
        json!({ "type": "array", "items": { "$ref": "#/components/schemas/UserResource" } })
    );
}
