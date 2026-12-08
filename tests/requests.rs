use laravel::Application;
use laravel::http::Created;
use laravel::testing::prelude::*;
use laravel_jsonapi::{Api, JsonApi, JsonApiRequest, JsonApiResource, ToSchema, operation};
use serde_json::json;

#[derive(JsonApiResource)]
#[jsonapi(type = "posts")]
pub struct PostResource {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
}

#[laravel::input]
#[derive(ToSchema)]
#[validate(anyone)]
pub struct StorePost {
    #[validate(required, max_length(10))]
    pub title: String,
    #[serde(default)]
    #[validate(each(max_length(3)))]
    pub tags: Vec<String>,
}

/// Create a post
#[operation]
async fn store(request: JsonApiRequest<PostResource, StorePost>) -> JsonApi<Created<PostResource>> {
    let id = request.id.clone().unwrap_or_else(|| "new".into());
    let input = request.into_inner();
    JsonApi::new(Created(PostResource {
        id,
        title: input.title,
        tags: input.tags,
    }))
}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(Api::new());
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/posts", store);
            });
        })
        .create()
}

#[laravel::test(app = app)]
async fn a_request_document_is_validated_from_its_attributes(app: Application) {
    let response = app
        .post("/api/posts?ignored=1")
        .json(json!({
            "data": {
                "type": "posts",
                "id": "client-id",
                "attributes": { "title": "Hello", "tags": ["a", "b"] },
            },
        }))
        .header("content-type", "application/vnd.api+json")
        .await;
    response.assert_status(201);
    assert_eq!(
        response.json()["data"],
        json!({
            "type": "posts",
            "id": "client-id",
            "attributes": { "title": "Hello", "tags": ["a", "b"] },
        })
    );
}

#[laravel::test(app = app)]
async fn invalid_attributes_point_at_each_attribute(app: Application) {
    let response = app
        .post("/api/posts")
        .json(json!({
            "data": { "type": "posts", "attributes": { "title": "Far too long a title", "tags": ["ok", "long"] } },
        }))
        .await;
    response.assert_status(422);
    response.assert_header("content-type", "application/vnd.api+json");
    let errors = response.json()["errors"].clone();
    let pointers: Vec<&str> = errors
        .as_array()
        .unwrap()
        .iter()
        .map(|error| error["source"]["pointer"].as_str().unwrap())
        .collect();
    assert_eq!(
        pointers,
        ["/data/attributes/title", "/data/attributes/tags/1"],
        "{errors}"
    );
    assert_eq!(errors[0]["status"], "422");
    assert!(errors[0]["detail"].as_str().unwrap().contains("10"), "{errors}");

    // A missing attribute is invalid too, rather than read from elsewhere in the document.
    let response = app
        .post("/api/posts")
        .json(json!({ "title": "Top level", "data": { "type": "posts" } }))
        .await;
    response.assert_status(422);
    assert_eq!(
        response.json()["errors"][0]["source"]["pointer"],
        "/data/attributes/title"
    );
}

#[laravel::test(app = app)]
async fn the_document_must_name_the_resource_type(app: Application) {
    let conflict = app
        .post("/api/posts")
        .json(json!({ "data": { "type": "comments", "attributes": { "title": "Hi" } } }))
        .await;
    conflict.assert_status(409);
    assert_eq!(conflict.json()["errors"][0]["source"]["pointer"], "/data/type");

    for (body, pointer) in [
        (json!({ "title": "Hi" }), "/data"),
        (json!({ "data": { "attributes": { "title": "Hi" } } }), "/data/type"),
        (
            json!({ "data": { "type": "posts", "id": 5, "attributes": { "title": "Hi" } } }),
            "/data/id",
        ),
    ] {
        let response = app.post("/api/posts").json(body.clone()).await;
        response.assert_status(400);
        assert_eq!(response.json()["errors"][0]["source"]["pointer"], pointer, "{body}");
    }
}

#[laravel::test(app = app)]
async fn the_request_document_is_described(app: Application) {
    let api = app.get("/docs/api.json").await.assert_ok().json();
    let store = &api["paths"]["/posts"]["post"];
    let body = &store["requestBody"]["content"]["application/vnd.api+json"]["schema"];
    assert_eq!(body["required"], json!(["data"]));
    assert_eq!(body["properties"]["data"]["required"], json!(["type", "attributes"]));
    assert_eq!(body["properties"]["data"]["properties"]["type"]["const"], "posts");
    assert_eq!(
        body["properties"]["data"]["properties"]["attributes"]["$ref"],
        "#/components/schemas/StorePost"
    );
    for status in ["201", "400", "409", "422"] {
        assert!(store["responses"][status].is_object(), "{status}: {store}");
    }
    assert_eq!(
        store["responses"]["422"]["content"]["application/vnd.api+json"]["schema"]["$ref"],
        "#/components/schemas/JsonApiErrorDocument"
    );
}
