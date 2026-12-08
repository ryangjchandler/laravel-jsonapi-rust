use laravel::Application;
use laravel::pagination::Paginator;
use laravel::testing::prelude::*;
use laravel_jsonapi::{Api, JsonResource, ResourceResponse, When, operation};

struct User {
    id: u64,
    name: String,
    email: String,
}

/// A person who writes posts.
#[derive(JsonResource)]
#[serde(rename_all = "camelCase")]
pub struct UserResource {
    pub id: u64,
    pub display_name: String,
    /// Only shown to administrators.
    pub email: When<String>,
    #[serde(skip)]
    pub internal: u8,
}

impl From<&User> for UserResource {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            display_name: user.name.clone(),
            email: When::when(user.id == 1, || user.email.clone()),
            internal: 0,
        }
    }
}

fn users() -> Vec<User> {
    vec![
        User {
            id: 1,
            name: "Taylor".into(),
            email: "taylor@example.com".into(),
        },
        User {
            id: 2,
            name: "Abigail".into(),
            email: "abigail@example.com".into(),
        },
    ]
}

/// Show a user
#[operation]
async fn show() -> UserResource {
    UserResource::from(&users()[1])
}

/// Create a user
#[operation]
async fn store() -> ResourceResponse<UserResource, 201> {
    ResourceResponse::created(UserResource::from(&users()[0])).additional("message", "Created.")
}

/// List users
#[operation]
async fn index() -> ResourceResponse<Vec<UserResource>> {
    ResourceResponse::new(UserResource::collection(users()))
}

/// Page through users
#[operation]
async fn page() -> ResourceResponse<Paginator<UserResource>> {
    let users = Paginator::new(users(), 5, 2, 1);
    ResourceResponse::new(UserResource::collection(users)).additional("meta", serde_json::json!({ "extra": true }))
}

/// A country.
#[derive(JsonResource)]
#[resource(wrap = "country")]
pub struct CountryResource {
    pub code: String,
}

#[derive(JsonResource)]
#[resource(wrap = None)]
pub struct HealthResource {
    pub ok: bool,
}

#[operation]
async fn country() -> CountryResource {
    CountryResource { code: "CH".into() }
}

#[operation]
async fn health() -> HealthResource {
    HealthResource { ok: true }
}

#[operation]
async fn health_page() -> ResourceResponse<Paginator<HealthResource>> {
    ResourceResponse::new(Paginator::new(vec![HealthResource { ok: true }], 1, 15, 1))
}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(Api::new());
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/users", index);
                route.post("/users", store);
                route.get("/users/page", page);
                route.get("/users/2", show);
                route.get("/countries/ch", country);
                route.get("/health", health);
                route.get("/health/page", health_page);
            });
        })
        .create()
}

#[laravel::test(app = app)]
async fn resources_render_wrapped_in_data(app: Application) {
    let response = app.get("/api/users/2").await;
    response.assert_ok().assert_header("content-type", "application/json");
    // `email` is missing, so it's left out, and `internal` is skipped.
    assert_eq!(
        response.json(),
        json!({ "data": { "id": 2, "displayName": "Abigail" } })
    );

    let response = app.post("/api/users").await;
    response.assert_status(201);
    assert_eq!(
        response.json(),
        json!({
            "data": { "id": 1, "displayName": "Taylor", "email": "taylor@example.com" },
            "message": "Created.",
        })
    );

    let doc = app.get("/api/users").await.assert_ok().json();
    assert_eq!(doc["data"].as_array().unwrap().len(), 2);
}

#[laravel::test(app = app)]
async fn paginators_render_like_laravel(app: Application) {
    let doc = app.get("/api/users/page").await.assert_ok().json();
    assert_eq!(doc["data"][0]["displayName"], "Taylor");
    let links = doc["links"].as_object().unwrap();
    assert_eq!(links.keys().collect::<Vec<_>>(), ["first", "last", "prev", "next"]);
    assert!(links["last"].as_str().unwrap().ends_with("page=3"), "{links:?}");
    assert_eq!(links["prev"], json!(null));
    assert_eq!(doc["meta"]["total"], 5);
    assert_eq!(doc["meta"]["last_page"], 3);
    assert_eq!(doc["meta"]["extra"], true, "`additional` merges into `meta`");
    assert!(doc["meta"].get("first_page_url").is_none(), "{doc}");
    assert!(doc["meta"].get("data").is_none(), "{doc}");
}

#[laravel::test(app = app)]
async fn resources_are_documented(app: Application) {
    let doc = app.get("/docs/api.json").await.assert_ok().json();
    let schemas = &doc["components"]["schemas"];

    let user = &schemas["UserResource"];
    assert_eq!(user["description"], "A person who writes posts.");
    assert_eq!(
        user["properties"].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["id", "displayName", "email"]
    );
    assert_eq!(user["required"], json!(["id", "displayName"]));

    let response = |path: &str, method: &str, status: &str| {
        doc["paths"][path][method]["responses"][status]["content"]["application/json"]["schema"]["$ref"].clone()
    };
    assert_eq!(
        response("/users/2", "get", "200"),
        "#/components/schemas/UserResourceResponse"
    );
    assert_eq!(
        response("/users", "post", "201"),
        "#/components/schemas/UserResourceResponse"
    );
    assert_eq!(
        response("/users", "get", "200"),
        "#/components/schemas/UserResourceCollectionResponse"
    );
    assert_eq!(
        schemas["UserResourceResponse"]["properties"]["data"]["$ref"],
        "#/components/schemas/UserResource"
    );

    let page = &schemas["UserResourcePageResponse"];
    assert_eq!(
        page["properties"]["data"]["items"]["$ref"],
        "#/components/schemas/UserResource"
    );
    assert_eq!(page["properties"]["meta"]["properties"]["total"]["type"], "integer");
    let parameters = &doc["paths"]["/users/page"]["get"]["parameters"];
    assert_eq!(parameters[0]["name"], "page");
}

#[laravel::test(app = app)]
async fn resources_choose_their_wrapper(app: Application) {
    assert_eq!(
        app.get("/api/countries/ch").await.json(),
        json!({ "country": { "code": "CH" } })
    );
    assert_eq!(app.get("/api/health").await.json(), json!({ "ok": true }));
    // Pagination needs `links` and `meta` beside the items, so they're wrapped in `data` anyway.
    let page = app.get("/api/health/page").await.json();
    assert_eq!(page["data"], json!([{ "ok": true }]));
    assert_eq!(page["meta"]["total"], 1);

    let doc = app.get("/docs/api.json").await.json();
    let schema =
        |path: &str| doc["paths"][path]["get"]["responses"]["200"]["content"]["application/json"]["schema"].clone();
    assert_eq!(schema("/health")["$ref"], "#/components/schemas/HealthResource");
    let country = &doc["components"]["schemas"]["CountryResourceResponse"];
    assert_eq!(country["required"], json!(["country"]));
    let page = &doc["components"]["schemas"]["HealthResourcePageResponse"];
    assert_eq!(page["required"], json!(["data", "links", "meta"]));
}
