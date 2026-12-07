use laravel::Application;
use laravel::testing::prelude::*;
use laravel_jsonapi::Api;
use laravel_jsonapi::openapi::SecurityScheme;

mod posts {
    use laravel::http::{Json, NoContent, Query};
    use laravel::routing::{Bound, RouteModel};
    use laravel::time::Timestamp;
    use laravel::validation::Valid;
    use laravel_jsonapi::{JsonApi, JsonApiResource, Relationship, ToSchema, When, operation};
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, laravel::Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum Status {
        /// Only the author sees it.
        Draft,
        /// Everyone sees it.
        Published,
    }

    #[derive(JsonApiResource, Clone)]
    #[jsonapi(type = "users")]
    pub struct UserResource {
        pub id: u64,
        pub name: String,
        /// Only administrators see email addresses.
        pub email: When<String>,
    }

    #[derive(JsonApiResource, Clone)]
    pub struct CommentResource {
        pub id: u64,
        pub body: String,
        pub author: Relationship<UserResource>,
    }

    /// A blog post.
    #[derive(JsonApiResource)]
    #[jsonapi(links = PostResource::links)]
    pub struct PostResource {
        pub id: u64,
        /// The post's title.
        pub title: String,
        pub status: Status,
        pub published_at: Option<Timestamp>,
        pub author: Relationship<UserResource>,
        pub comments: Relationship<Vec<CommentResource>>,
    }

    impl PostResource {
        fn links(&self) -> serde_json::Map<String, serde_json::Value> {
            let mut links = serde_json::Map::new();
            links.insert("self".into(), format!("/api/posts/{}", self.id).into());
            links
        }
    }

    #[derive(Clone)]
    pub struct Post {
        pub id: u64,
        pub title: String,
    }

    impl RouteModel for Post {
        const PARAMETER: &'static str = "post";
        type Key = u64;

        async fn find(key: u64) -> laravel::Result<Option<Self>> {
            Ok((key < 100).then(|| Post {
                id: key,
                title: format!("Post {key}"),
            }))
        }
    }

    fn taylor(admin: bool) -> UserResource {
        UserResource {
            id: 1,
            name: "Taylor".into(),
            email: When::when(admin, || "taylor@example.com".into()),
        }
    }

    fn resource(post: Post) -> PostResource {
        PostResource {
            id: post.id,
            title: post.title,
            status: Status::Published,
            published_at: None,
            author: taylor(false).into(),
            comments: vec![
                CommentResource {
                    id: 7,
                    body: "First!".into(),
                    author: taylor(true).into(),
                },
                CommentResource {
                    id: 8,
                    body: "Second".into(),
                    author: Relationship::NotLoaded,
                },
            ]
            .into(),
        }
    }

    #[laravel::input]
    #[derive(ToSchema)]
    #[validate(anyone)]
    pub struct StorePost {
        /// The post's title.
        #[validate(required, max_length(255))]
        pub title: String,
        #[validate(max_length(10_000))]
        pub body: Option<String>,
        #[validate(max_items(5), each(max_length(20)))]
        pub tags: Vec<String>,
        pub status: Status,
        #[validate(email)]
        pub notify: laravel::validation::Sometimes<String>,
    }

    #[laravel::query]
    #[derive(ToSchema)]
    pub struct PostFilters {
        /// Only posts by this author.
        pub author: Option<u64>,
        #[default = 15]
        #[validate(between(1, 100))]
        pub per_page: u32,
    }

    /// List posts
    ///
    /// Returns the newest posts first.
    #[operation]
    pub async fn index(Query(filters): Query<PostFilters>) -> JsonApi<Vec<PostResource>> {
        let _ = filters.per_page;
        JsonApi::new(vec![resource(Post {
            id: 1,
            title: "Hello".into(),
        })])
        .meta("author", filters.author)
    }

    #[operation]
    pub async fn show(Bound(post): Bound<Post>) -> laravel::Result<JsonApi<PostResource>> {
        Ok(JsonApi::new(resource(post)))
    }

    /// Create a post
    #[operation(tag = "Writing")]
    pub async fn store(Valid(input): Valid<StorePost>) -> JsonApi<PostResource, 201> {
        JsonApi::created(resource(Post {
            id: 2,
            title: input.title,
        }))
    }

    #[operation(deprecated)]
    pub async fn destroy(_post: Bound<Post>) -> NoContent {
        NoContent
    }

    #[derive(Serialize, ToSchema)]
    pub struct Health {
        pub ok: bool,
    }

    #[operation]
    pub async fn health() -> Json<Health> {
        Json(Health { ok: true })
    }

    #[operation(hidden)]
    pub async fn secret() -> &'static str {
        "hidden"
    }

    pub async fn undocumented() -> &'static str {
        "no attribute"
    }
}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(
                Api::new()
                    .title("Blog API")
                    .version("2.0.0")
                    .security("bearer", SecurityScheme::bearer())
                    .transform(|document| document.info.description = Some("Transformed".into())),
            );
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/posts", posts::index);
                route.post("/posts", posts::store);
                route.get("/posts/{post}", posts::show);
                route.delete("/posts/{post}", posts::destroy);
                route.get("/health", posts::health);
                route.get("/secret", posts::secret);
                route.get("/undocumented/{thing}", posts::undocumented);
            });
            routing.web(|route| {
                route.get("/", async || "home");
            });
        })
        .create()
}

#[laravel::test(app = app)]
async fn the_document_describes_operations_from_their_types(app: Application) {
    let response = app.get("/docs/api.json").await;
    response.assert_ok();
    let doc = response.json();

    assert_eq!(doc["openapi"], "3.1.0");
    assert_eq!(doc["info"]["title"], "Blog API");
    assert_eq!(doc["info"]["version"], "2.0.0");
    assert_eq!(doc["info"]["description"], "Transformed");
    assert!(
        doc["servers"][0]["url"].as_str().unwrap().ends_with("/api"),
        "{}",
        doc["servers"]
    );

    // Only API routes, without the hidden one, relative to the API path.
    let paths: Vec<&String> = doc["paths"].as_object().unwrap().keys().collect();
    assert_eq!(paths, ["/posts", "/posts/{post}", "/health", "/undocumented/{thing}"]);

    // The doc comment becomes the summary and description, and the module the tag.
    let index = &doc["paths"]["/posts"]["get"];
    assert_eq!(index["summary"], "List posts");
    assert_eq!(index["description"], "Returns the newest posts first.");
    assert_eq!(index["tags"], json!(["Posts"]));
    assert_eq!(index["operationId"], "posts.index");

    // `Query<T>` fields become query parameters, with their docs and rules.
    let params = parameters(index);
    assert_eq!(params["author"]["in"], "query");
    assert_eq!(params["author"]["description"], "Only posts by this author.");
    assert_eq!(params["author"].get("required"), None);
    assert_eq!(params["per_page"]["schema"]["minimum"], 1);
    assert_eq!(params["per_page"]["schema"]["maximum"], 100);
    assert_eq!(
        params["per_page"].get("required"),
        None,
        "a defaulted field is optional"
    );
    // JSON:API documents add `include` and sparse fieldsets for every reachable type.
    assert!(
        params["include"]["description"]
            .as_str()
            .unwrap()
            .contains("`comments.author`")
    );
    assert_eq!(
        params["fields[posts]"]["schema"]["examples"][0],
        "title,status,published_at,author,comments"
    );
    assert!(params.contains_key("fields[users]"));
    assert!(params.contains_key("fields[comments]"));

    let ok = &index["responses"]["200"]["content"]["application/vnd.api+json"]["schema"];
    assert_eq!(ok["$ref"], "#/components/schemas/PostResourceCollectionDocument");
    assert!(index["responses"]["400"].is_object(), "an invalid include is a 400");
    assert!(index["responses"]["422"].is_object(), "invalid query input is a 422");

    // A route model's parameter takes its key's schema, and can 404.
    let show = &doc["paths"]["/posts/{post}"]["get"];
    let post = &parameters(show)["post"];
    assert_eq!(post["in"], "path");
    assert_eq!(post["required"], true);
    assert_eq!(post["schema"]["type"], "integer");
    assert_eq!(show["summary"], "Show");
    assert!(show["responses"]["404"].is_object());

    // `Valid<T>` is the request body and adds the validation error.
    let store = &doc["paths"]["/posts"]["post"];
    assert_eq!(store["tags"], json!(["Writing"]));
    assert_eq!(
        store["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/StorePost"
    );
    assert!(store["responses"]["201"]["content"]["application/vnd.api+json"].is_object());
    assert_eq!(
        store["responses"]["422"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/ValidationError"
    );

    let destroy = &doc["paths"]["/posts/{post}"]["delete"];
    assert_eq!(destroy["deprecated"], true);
    assert_eq!(destroy["responses"]["204"]["description"], "No content");

    let health = &doc["paths"]["/health"]["get"];
    assert_eq!(
        health["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Health"
    );

    // A handler without `#[operation]` still gets its path parameters and a response.
    let undocumented = &doc["paths"]["/undocumented/{thing}"]["get"];
    assert_eq!(parameters(undocumented)["thing"]["schema"]["type"], "string");
    assert!(undocumented["responses"]["200"].is_object());
}

#[laravel::test(app = app)]
async fn input_schemas_follow_serde_and_validation(app: Application) {
    let doc = app.get("/docs/api.json").await.json();
    let schemas = &doc["components"]["schemas"];

    assert_eq!(
        schemas["StorePost"],
        json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "The post's title.", "maxLength": 255 },
                "body": { "type": ["string", "null"], "maxLength": 10000 },
                "tags": { "type": "array", "items": { "type": "string", "maxLength": 20 }, "maxItems": 5 },
                "status": { "$ref": "#/components/schemas/Status" },
                "notify": { "type": "string", "format": "email" },
            },
            "required": ["title", "tags", "status"],
        })
    );
    assert_eq!(
        schemas["Status"],
        json!({
            "type": "string",
            "enum": ["draft", "published"],
            "description": "- `draft`: Only the author sees it.\n- `published`: Everyone sees it.",
        })
    );
}

#[laravel::test(app = app)]
async fn resource_schemas_describe_attributes_and_relationships(app: Application) {
    let doc = app.get("/docs/api.json").await.json();
    let schemas = &doc["components"]["schemas"];

    let post = &schemas["PostResource"];
    assert_eq!(post["description"], "A blog post.");
    assert_eq!(
        post["properties"]["type"],
        json!({ "type": "string", "const": "posts" })
    );
    assert_eq!(post["properties"]["id"], json!({ "type": "string" }));
    let attributes = &post["properties"]["attributes"];
    assert_eq!(attributes["required"], json!(["title", "status", "published_at"]));
    assert_eq!(
        attributes["properties"]["published_at"]["type"],
        json!(["string", "null"])
    );
    assert_eq!(attributes["properties"]["published_at"]["format"], "date-time");
    assert_eq!(
        post["properties"]["relationships"]["properties"]["comments"]["properties"]["data"]["items"]["properties"]["type"]
            ["const"],
        "comments"
    );
    assert!(post["properties"]["links"].is_object());

    // A conditional attribute is documented but not required.
    let user = &schemas["UserResource"]["properties"]["attributes"];
    assert_eq!(user["required"], json!(["name"]));
    assert_eq!(
        user["properties"]["email"]["description"],
        "Only administrators see email addresses."
    );

    let collection = &schemas["PostResourceCollectionDocument"];
    assert_eq!(
        collection["properties"]["data"]["items"]["$ref"],
        "#/components/schemas/PostResource"
    );
    assert_eq!(
        collection["properties"]["included"]["items"]["oneOf"],
        json!([
            { "$ref": "#/components/schemas/UserResource" },
            { "$ref": "#/components/schemas/CommentResource" },
        ])
    );
}

#[laravel::test(app = app)]
async fn resources_render_as_json_api_documents(app: Application) {
    let response = app.get("/api/posts/3").await;
    response
        .assert_ok()
        .assert_header("content-type", "application/vnd.api+json");
    assert_eq!(
        response.json(),
        json!({
            "data": {
                "type": "posts",
                "id": "3",
                "attributes": { "title": "Post 3", "status": "published", "published_at": null },
                "relationships": {
                    "author": { "data": { "type": "users", "id": "1" } },
                    "comments": { "data": [{ "type": "comments", "id": "7" }, { "type": "comments", "id": "8" }] },
                },
                "links": { "self": "/api/posts/3" },
            },
        })
    );
}

#[laravel::test(app = app)]
async fn includes_and_sparse_fieldsets_shape_the_document(app: Application) {
    let response = app
        .get("/api/posts/3?include=comments.author,author&fields[posts]=title,comments&fields[comments]=body")
        .await;
    response.assert_ok();
    let doc = response.json();

    assert_eq!(doc["data"]["attributes"], json!({ "title": "Post 3" }));
    assert_eq!(
        doc["data"]["relationships"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["comments"]
    );
    // `comments.author` includes the comments too; Taylor appears once, as the author of
    // the post, without the email the comment's copy of him shows to administrators.
    assert_eq!(
        doc["included"],
        json!([
            { "type": "users", "id": "1", "attributes": { "name": "Taylor" } },
            { "type": "comments", "id": "7", "attributes": { "body": "First!" } },
            { "type": "comments", "id": "8", "attributes": { "body": "Second" } },
        ])
    );
}

#[laravel::test(app = app)]
async fn an_unknown_include_is_a_bad_request(app: Application) {
    let response = app.get("/api/posts/3?include=editor").await;
    response.assert_status(400);
    assert_eq!(response.json()["errors"][0]["source"]["parameter"], "include");
}

#[laravel::test(app = app)]
async fn collections_carry_top_level_meta(app: Application) {
    let doc = app.get("/api/posts?author=4").await.json();
    assert_eq!(doc["data"][0]["id"], "1");
    assert_eq!(doc["meta"], json!({ "author": 4 }));
}

#[laravel::test(app = app)]
async fn the_ui_loads_the_document(app: Application) {
    let response = app.get("/docs/api").await;
    response
        .assert_ok()
        .assert_header("content-type", "text/html; charset=utf-8");
    assert!(response.text().contains(r#"apiDescriptionUrl="/docs/api.json""#));
}

fn parameters(operation: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    operation["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|parameter| (parameter["name"].as_str().unwrap().to_owned(), parameter.clone()))
        .collect()
}
