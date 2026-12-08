use laravel::Application;
use laravel::http::Created;
use laravel::testing::prelude::*;
use laravel_jsonapi::{Api, JsonApi, JsonApiRequest, JsonApiResource, Relationship, ToSchema, operation};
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

#[derive(JsonApiResource)]
#[jsonapi(type = "users")]
pub struct UserResource {
    pub id: String,
}

#[derive(JsonApiResource)]
#[jsonapi(type = "tags")]
pub struct TagResource {
    pub id: String,
}

#[derive(JsonApiResource)]
#[jsonapi(type = "comments")]
pub struct CommentResource {
    pub id: String,
    pub body: String,
    pub post: Relationship<PostResource>,
    pub tags: Relationship<Vec<TagResource>>,
    pub author: Relationship<UserResource>,
}

#[laravel::input]
#[derive(ToSchema)]
#[validate(anyone)]
pub struct StoreComment {
    #[validate(required)]
    pub body: String,
    /// The post the comment is on.
    #[validate(required, min_value(1))]
    pub post: i64,
    #[serde(default)]
    #[validate(each(max_length(3)))]
    pub tags: Vec<String>,
    /// Who should review the comment, which isn't one of the comment's relationships.
    #[jsonapi(relationship = UserResource)]
    pub editor: Option<String>,
}

/// Comment on a post
#[operation]
async fn comment(request: JsonApiRequest<CommentResource, StoreComment>) -> Created<serde_json::Value> {
    let input = request.into_inner();
    Created(json!({ "body": input.body, "post": input.post, "tags": input.tags, "editor": input.editor }))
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
                route.post("/comments", comment);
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

fn comment_document(relationships: serde_json::Value) -> serde_json::Value {
    json!({
        "data": {
            "type": "comments",
            "attributes": { "body": "Nice", "post": 99 },
            "relationships": relationships,
        },
    })
}

#[laravel::test(app = app)]
async fn relationships_fill_their_fields(app: Application) {
    let response = app
        .post("/api/comments")
        .json(comment_document(json!({
            "post": { "data": { "type": "posts", "id": "5" } },
            "tags": { "data": [{ "type": "tags", "id": "a" }, { "type": "tags", "id": "b" }] },
            "editor": { "data": { "type": "users", "id": "7" } },
            "unrelated": { "data": { "type": "users", "id": "1" } },
        })))
        .await;
    response.assert_status(201);
    // `post` and `tags` are the resource's relationships, and `editor` is the input's own. The
    // `post` attribute is ignored: a relationship's field comes only from `relationships`.
    assert_eq!(
        response.json(),
        json!({ "body": "Nice", "post": 5, "tags": ["a", "b"], "editor": "7" })
    );

    // Without the relationship, the attribute doesn't stand in for it.
    let response = app.post("/api/comments").json(comment_document(json!({}))).await;
    response.assert_status(422);
    assert_eq!(
        response.json()["errors"][0]["source"]["pointer"],
        "/data/relationships/post/data"
    );
}

#[laravel::test(app = app)]
async fn relationship_errors_point_into_relationships(app: Application) {
    let post = |id: &str| json!({ "data": { "type": "posts", "id": id } });
    let cases = [
        // Related resources of the wrong type conflict.
        (
            json!({ "post": { "data": { "type": "users", "id": "5" } } }),
            409,
            "/data/relationships/post/data/type",
        ),
        (
            json!({ "post": post("5"), "tags": { "data": [{ "type": "tags", "id": "a" }, { "type": "posts", "id": "b" }] } }),
            409,
            "/data/relationships/tags/data/1/type",
        ),
        // Malformed linkage is a bad request.
        (json!({ "post": { "data": [] } }), 400, "/data/relationships/post/data"),
        (
            json!({ "post": post("5"), "editor": { "data": { "type": "tags", "id": "1" } } }),
            409,
            "/data/relationships/editor/data/type",
        ),
        (
            json!({ "post": post("5"), "tags": { "data": { "type": "tags", "id": "a" } } }),
            400,
            "/data/relationships/tags/data",
        ),
        (
            json!({ "post": { "data": { "type": "posts", "id": 5 } } }),
            400,
            "/data/relationships/post/data/id",
        ),
        // IDs are validated as the field's type and rules.
        (json!({ "post": post("abc") }), 422, "/data/relationships/post/data"),
        (json!({ "post": post("0") }), 422, "/data/relationships/post/data"),
        (
            json!({ "post": post("5"), "tags": { "data": [{ "type": "tags", "id": "ok" }, { "type": "tags", "id": "long" }] } }),
            422,
            "/data/relationships/tags/data/1",
        ),
    ];
    for (relationships, status, pointer) in cases {
        let response = app
            .post("/api/comments")
            .json(comment_document(relationships.clone()))
            .await;
        response.assert_status(status);
        assert_eq!(
            response.json()["errors"][0]["source"]["pointer"],
            pointer,
            "{relationships}"
        );
    }
}

#[laravel::test(app = app)]
async fn relationships_are_described(app: Application) {
    let api = app.get("/docs/api.json").await.assert_ok().json();
    let body = &api["paths"]["/comments"]["post"]["requestBody"]["content"]["application/vnd.api+json"]["schema"];
    let data = &body["properties"]["data"];
    assert_eq!(data["required"], json!(["type", "attributes", "relationships"]));
    let attributes = &data["properties"]["attributes"];
    assert_eq!(attributes["required"], json!(["body"]));
    assert!(attributes["properties"].get("post").is_none(), "{attributes}");

    let relationships = &data["properties"]["relationships"];
    assert_eq!(relationships["required"], json!(["post"]));
    // The resource's `author` isn't an input field, so the request doesn't take it.
    let mut names: Vec<&String> = relationships["properties"].as_object().unwrap().keys().collect();
    names.sort();
    assert_eq!(names, ["editor", "post", "tags"]);
    let post = &relationships["properties"]["post"];
    assert_eq!(post["description"], "The post the comment is on.");
    assert_eq!(post["properties"]["data"]["properties"]["type"]["const"], "posts");
    let editor = &relationships["properties"]["editor"]["properties"]["data"];
    assert_eq!(editor["properties"]["type"]["const"], "users");
    let tags = &relationships["properties"]["tags"]["properties"]["data"];
    assert_eq!(tags["type"], "array");
    assert_eq!(tags["items"]["properties"]["type"]["const"], "tags");
}
