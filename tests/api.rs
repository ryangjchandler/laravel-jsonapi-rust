use laravel::Application;
use laravel::testing::prelude::*;
use laravel_jsonapi::openapi::SecurityScheme;
use laravel_jsonapi::{Api, Apis};

mod posts {
    use laravel::http::{Created, Json, NoContent, Query};
    use laravel::routing::{Bound, RouteModel};
    use laravel::time::Timestamp;
    use laravel::validation::Valid;
    use laravel_jsonapi::{JsonApi, JsonApiResource, Relationship, ToSchema, When, operation, when};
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
            email: when(admin, || "taylor@example.com".into()),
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

    impl From<&Post> for PostResource {
        fn from(post: &Post) -> Self {
            resource(post.clone())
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

    /// Lists posts, keeping their relationships under sparse fieldsets.
    #[operation]
    pub async fn index_sparse() -> JsonApi<Vec<PostResource>> {
        JsonApi::new(vec![resource(Post {
            id: 1,
            title: "Hello".into(),
        })])
        .link("self", "/api/posts-sparse")
        .meta("count", 1)
        .keep_relationships_in_sparse_fields()
    }

    #[operation]
    pub async fn show(Bound(post): Bound<Post>) -> laravel::Result<JsonApi<PostResource>> {
        Ok(JsonApi::new(resource(post)))
    }

    /// Show a post, without the wrapper
    #[operation]
    pub async fn bare(Bound(post): Bound<Post>) -> laravel::Result<PostResource> {
        Ok(resource(post))
    }

    /// Create a post
    #[operation(tag = "Writing")]
    pub async fn store(Valid(input): Valid<StorePost>) -> JsonApi<Created<PostResource>> {
        PostResource::make(Created(&Post {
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

    /// Ignores includes that aren't relationships, as Spatie's query builder did.
    #[operation]
    pub async fn lenient(Bound(post): Bound<Post>) -> JsonApi<PostResource> {
        JsonApi::new(resource(post)).ignore_unknown_includes()
    }

    /// Renders for a query the handler chose, whatever the request asked for.
    #[operation]
    pub async fn fixed(Bound(post): Bound<Post>) -> JsonApi<PostResource> {
        JsonApi::new(resource(post)).with_query(laravel_jsonapi::DocumentQuery::parse("fields[posts]=title"))
    }

    /// A page the application paginates itself.
    pub struct Feed(pub Vec<UserResource>);

    impl laravel_jsonapi::Document for Feed {
        type Resource = UserResource;
        const KIND: laravel_jsonapi::DocumentKind = laravel_jsonapi::DocumentKind::Collection;

        fn primary(&self) -> laravel_jsonapi::Primary<'_> {
            laravel_jsonapi::Primary::Many(
                self.0
                    .iter()
                    .map(|user| user as &dyn laravel_jsonapi::Resource)
                    .collect(),
            )
        }

        fn top_level(
            &self,
            meta: &mut serde_json::Map<String, serde_json::Value>,
            _: &mut serde_json::Map<String, serde_json::Value>,
        ) {
            meta.insert("next_cursor".into(), serde_json::Value::Null);
        }

        fn keep_empty_links(&self) -> bool {
            true
        }

        fn schema_suffix() -> &'static str {
            "Feed"
        }

        fn top_level_schema(_: &mut laravel_jsonapi::SchemaGenerator) -> laravel_jsonapi::TopLevelSchema {
            use laravel_jsonapi::openapi::Schema;
            laravel_jsonapi::TopLevelSchema {
                meta: Schema::object().property("next_cursor", Schema::string().nullable(), true),
                meta_required: true,
                links: Schema::object(),
                links_required: true,
            }
        }

        fn describe(context: &mut laravel_jsonapi::OperationContext<'_>) {
            context
                .operation
                .set_parameter(laravel_jsonapi::openapi::Parameter::new(
                    "page[cursor]",
                    laravel_jsonapi::openapi::ParameterLocation::Query,
                    laravel_jsonapi::openapi::Schema::string(),
                ));
        }
    }

    /// Query parameters the handler reads from the raw query string.
    #[derive(ToSchema)]
    #[allow(dead_code, reason = "only documented")]
    pub struct UserListing {
        /// Sort by these fields, such as `-name`.
        pub sort: Option<String>,
        #[serde(rename = "filter[name]")]
        pub filter_name: Option<String>,
    }

    #[operation(query = UserListing)]
    pub async fn users() -> JsonApi<Feed> {
        JsonApi::new(Feed(vec![taylor(false)]))
    }

    /// An airport, whose attributes keep the reserved names a PHP API used.
    #[derive(JsonApiResource)]
    #[jsonapi(type = "airports")]
    pub struct AirportResource {
        #[jsonapi(id)]
        pub ident: String,
        /// The type of the airport.
        #[jsonapi(rename = "type", allow_reserved)]
        pub kind: String,
        #[jsonapi(attribute, allow_reserved)]
        pub id: u64,
        pub manager: Relationship<UserResource>,
    }

    #[operation]
    pub async fn airport() -> JsonApi<AirportResource> {
        JsonApi::new(AirportResource {
            ident: "EGLL".into(),
            kind: "large_airport".into(),
            id: 2434,
            manager: Relationship::loaded(taylor(false)),
        })
    }
}

#[laravel::http::middleware]
async fn cache_docs(request: laravel::http::Request, next: laravel::http::Next) -> laravel::http::Response {
    next.run(request)
        .await
        .with_header("cache-control", "public, s-maxage=60")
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
                    .middleware(cache_docs)
                    .canonical_url("https://blog.test/docs/api")
                    .transform_operations(|route, operation| {
                        if route.uri == "/api/posts/{post}/lenient" {
                            operation.parameters.retain(|parameter| parameter.name != "include");
                        }
                    })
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
                route.get("/posts/{post}/lenient", posts::lenient);
                route.get("/posts/{post}/fixed", posts::fixed);
                route.get("/users", posts::users);
                route.get("/airports/egll", posts::airport);
                route.get("/posts-sparse", posts::index_sparse);
            });
            routing.web(|route| {
                route.get("/", async || "home");
            });
        })
        .create()
}

mod access {
    use laravel::auth::{Authenticatable, RememberToken, policy};
    use laravel::hash::PasswordHash;
    use laravel::http::NoContent;
    use laravel::routing::Bound;
    use laravel::validation::Valid;
    use laravel_jsonapi::{ToSchema, operation};

    use super::posts::Post;

    #[derive(Clone, Authenticatable)]
    pub struct User {
        pub id: i64,
        pub password: Option<PasswordHash>,
        pub remember_token: Option<RememberToken>,
    }

    pub struct PostPolicy;

    #[policy]
    impl PostPolicy {
        pub fn update(user: &User, post: &Post) -> bool {
            user.id.cast_unsigned() == post.id
        }
    }

    #[laravel::input]
    #[derive(ToSchema)]
    #[validate(authorize(PostPolicy::update, route("post")))]
    pub struct RenamePost {
        #[validate(required)]
        pub title: String,
    }

    #[operation]
    pub async fn rename(_post: Bound<Post>, Valid(_input): Valid<RenamePost>) -> NoContent {
        NoContent
    }

    /// Archive a post
    #[operation(authorizes)]
    pub async fn archive(_post: Bound<Post>) -> NoContent {
        NoContent
    }

    /// Publish a post
    #[operation]
    pub async fn publish() -> NoContent {
        NoContent
    }

    /// Show a post, the old way
    ///
    /// Returns the post.
    #[operation]
    #[deprecated(note = "Use `GET /posts/{post}` instead.")]
    pub async fn legacy() -> NoContent {
        NoContent
    }

    #[deprecated]
    #[operation]
    pub async fn ancient() -> NoContent {
        NoContent
    }

    /// Transfer a post to another author
    #[operation]
    pub async fn transfer(Bound(post): Bound<Post>) -> laravel::Result<NoContent> {
        laravel::abort_unless(post.id == 1, 403)?;
        laravel::abort_if(post.id == 2, laravel::http::StatusCode::LOCKED)?;
        let _author = Some(post.id).filter(|id| *id > 3).ok_or_else(|| laravel::abort(422))?;
        if post.id == 4 {
            laravel::abort!(409, "The post is already being transferred.");
        }
        if post.id == 5 {
            laravel::abort!(410, "Post {} was deleted.", post.id);
        }
        if post.id == 6 {
            // Already documented by `Bound`, which keeps its own description.
            laravel::abort!(404, "Gone fishing.");
        }
        let status = 418;
        if post.id == 7 {
            return Err(laravel::abort(status));
        }
        fn unrelated() -> laravel::Error {
            laravel::abort(451)
        }
        let _ = unrelated;
        Ok(NoContent)
    }
}

#[allow(deprecated)]
fn app_with_access_rules() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(Api::new());
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.patch("/posts/{post}", access::rename);
                route.post("/posts/{post}/archive", access::archive);
                route
                    .post("/posts/{post}/publish", access::publish)
                    .middleware(laravel::auth::RequireVerifiedEmail);
                route.get("/legacy", access::legacy);
                route.get("/ancient", access::ancient);
                route.post("/posts/{post}/transfer", access::transfer);
            });
        })
        .create()
}

#[laravel::test(app = app_with_access_rules)]
async fn access_rules_and_deprecations_are_documented(app: Application) {
    let doc = app.get("/docs/api.json").await.assert_ok().json();
    let responses = |path: &str, method: &str| -> Vec<String> {
        doc["paths"][path][method]["responses"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };

    // A policy denies guests with a `403` too, so the policy alone doesn't add a `401`.
    let rename = responses("/posts/{post}", "patch");
    assert!(rename.contains(&"403".to_owned()), "{rename:?}");
    assert!(!rename.contains(&"401".to_owned()), "{rename:?}");
    assert!(responses("/posts/{post}/archive", "post").contains(&"403".to_owned()));
    let publish = &doc["paths"]["/posts/{post}/publish"]["post"]["responses"]["403"];
    assert_eq!(publish["description"], "Your email address is not verified.");

    let legacy = &doc["paths"]["/legacy"]["get"];
    assert_eq!(legacy["deprecated"], true);
    assert_eq!(
        legacy["description"],
        "Returns the post.\n\n**Deprecated:** Use `GET /posts/{post}` instead."
    );
    assert_eq!(
        doc["paths"]["/ancient"]["get"]["deprecated"], true,
        "`#[deprecated]` above `#[operation]`"
    );

    // Errors the handler's body returns with `abort`, described by their message or reason.
    let transfer = &doc["paths"]["/posts/{post}/transfer"]["post"]["responses"];
    let description = |status: &str| transfer[status]["description"].as_str().map(str::to_owned);
    assert_eq!(description("403").as_deref(), Some("Forbidden"));
    assert_eq!(description("423").as_deref(), Some("Locked"), "`StatusCode::LOCKED`");
    assert_eq!(
        description("422").as_deref(),
        Some("Unprocessable Entity"),
        "inside a closure"
    );
    assert_eq!(
        description("409").as_deref(),
        Some("The post is already being transferred.")
    );
    assert_eq!(
        description("410").as_deref(),
        Some("Gone"),
        "a formatted message isn't kept"
    );
    assert_ne!(
        description("404").as_deref(),
        Some("Gone fishing."),
        "the existing 404 wins"
    );
    assert_eq!(
        transfer["409"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Error"
    );
    for ignored in ["418", "451"] {
        assert!(transfer.get(ignored).is_none(), "{ignored}: {transfer}");
    }

    // Operations without these stay as they were.
    for (path, method) in [("/posts/{post}/archive", "post"), ("/legacy", "get")] {
        assert!(!responses(path, method).contains(&"401".to_owned()));
    }
    assert!(
        doc["paths"]["/posts/{post}/archive"]["post"]
            .get("deprecated")
            .is_none()
    );
}

fn app_with_bare_resources() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(Api::new());
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/posts/{post}", posts::show);
                route.get("/posts/{post}/bare", posts::bare);
            });
        })
        .create()
}

#[laravel::test(app = app_with_bare_resources)]
async fn a_resource_responds_like_its_document(app: Application) {
    let wrapped = app.get("/api/posts/3?include=author").await;
    let bare = app.get("/api/posts/3/bare?include=author").await;
    bare.assert_ok()
        .assert_header("content-type", "application/vnd.api+json");
    assert_eq!(bare.json(), wrapped.json());
    assert_eq!(bare.json()["data"]["type"], "posts");
    app.get("/api/posts/3/bare?include=editor").await.assert_status(400);

    let doc = app.get("/docs/api.json").await.json();
    let (show, bare) = (
        &doc["paths"]["/posts/{post}"]["get"],
        &doc["paths"]["/posts/{post}/bare"]["get"],
    );
    assert_eq!(bare["responses"], show["responses"]);
    assert_eq!(bare["parameters"], show["parameters"]);
}

fn app_with_two_documents() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(
                Apis::new()
                    .with(Api::new().title("Blog API"))
                    .with(Api::named("admin").title("Admin API").api_path("/api/admin")),
            );
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/posts", posts::index);
                route.get("/admin/users", posts::users);
            });
        })
        .create()
}

#[laravel::test(app = app_with_two_documents)]
async fn each_document_lists_only_its_own_routes(app: Application) {
    let blog = app.get("/docs/api.json").await.assert_ok().json();
    assert_eq!(blog["info"]["title"], "Blog API");
    let paths: Vec<&String> = blog["paths"].as_object().unwrap().keys().collect();
    assert_eq!(paths, ["/posts"]);

    let admin = app.get("/docs/api/admin.json").await.assert_ok().json();
    assert_eq!(admin["info"]["title"], "Admin API");
    let paths: Vec<&String> = admin["paths"].as_object().unwrap().keys().collect();
    assert_eq!(paths, ["/users"]);
    assert!(
        admin["servers"][0]["url"].as_str().unwrap().ends_with("/api/admin"),
        "{admin}"
    );

    let html = app.get("/docs/api/admin").await.assert_ok().text();
    assert!(html.contains(r#"apiDescriptionUrl="/docs/api/admin.json""#), "{html}");
    assert!(html.contains("<title>Admin API</title>"), "{html}");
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
    assert_eq!(
        paths,
        [
            "/posts",
            "/posts/{post}",
            "/health",
            "/undocumented/{thing}",
            "/posts/{post}/lenient",
            "/posts/{post}/fixed",
            "/users",
            "/airports/egll",
            "/posts-sparse",
        ]
    );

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
    let html = response.text();
    assert!(html.contains(r#"apiDescriptionUrl="/docs/api.json""#));

    // Crawlers that don't run JavaScript read the document as HTML.
    assert!(
        html.contains(r#"<meta name="description" content="Transformed">"#),
        "{html}"
    );
    assert!(html.contains(r#"<link rel="canonical" href="https://blog.test/docs/api">"#));
    assert!(html.contains(r#"<link rel="alternate" type="application/json" href="/docs/api.json">"#));
    assert!(html.contains("<h3>List posts</h3>"), "{html}");
    assert!(html.contains("<p>Returns the newest posts first.</p>"), "{html}");
    assert!(html.contains("/api/posts</code></p>"), "{html}");
    assert!(
        html.contains(
            "<tr><td><code>author</code></td><td>query</td><td>No</td><td>Only posts by this author.</td></tr>"
        ),
        "{html}"
    );
}

fn parameters(operation: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    operation["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|parameter| (parameter["name"].as_str().unwrap().to_owned(), parameter.clone()))
        .collect()
}

#[laravel::test(app = app)]
async fn unknown_includes_can_be_ignored(app: Application) {
    let doc = app
        .get("/api/posts/3/lenient?include=editor,author,commentsCount")
        .await
        .assert_ok()
        .json();
    assert_eq!(
        doc["included"],
        json!([{ "type": "users", "id": "1", "attributes": { "name": "Taylor" } }])
    );
}

#[laravel::test(app = app)]
async fn a_handler_can_render_for_its_own_query(app: Application) {
    let doc = app
        .get("/api/posts/3/fixed?include=nope&fields[posts]=status")
        .await
        .assert_ok()
        .json();
    assert_eq!(doc["data"]["attributes"], json!({ "title": "Post 3" }));
    assert!(doc.get("included").is_none());
}

#[laravel::test(app = app)]
async fn custom_documents_keep_empty_links_and_describe_themselves(app: Application) {
    let doc = app.get("/api/users").await.assert_ok().json();
    assert_eq!(doc["links"], json!({}));
    assert_eq!(doc["meta"], json!({ "next_cursor": null }));

    let api = app.get("/docs/api.json").await.json();
    let feed = &api["components"]["schemas"]["UserResourceFeedDocument"];
    assert_eq!(feed["required"], json!(["data", "meta", "links"]));
    assert_eq!(
        feed["properties"]["meta"]["properties"]["next_cursor"]["type"],
        json!(["string", "null"])
    );

    // `#[operation(query = T)]` and the document's own parameter.
    let users = parameters(&api["paths"]["/users"]["get"]);
    assert_eq!(users["sort"]["description"], "Sort by these fields, such as `-name`.");
    assert!(users.contains_key("filter[name]"));
    assert!(users.contains_key("page[cursor]"));
}

#[laravel::test(app = app)]
async fn removing_the_include_parameter_removes_its_400(app: Application) {
    let api = app.get("/docs/api.json").await.json();
    assert!(api["paths"]["/posts/{post}"]["get"]["responses"]["400"].is_object());
    let lenient = &api["paths"]["/posts/{post}/lenient"]["get"];
    assert!(lenient["responses"].get("400").is_none(), "{lenient}");
}

#[laravel::test(app = app)]
async fn docs_routes_run_their_middleware(app: Application) {
    app.get("/docs/api.json")
        .await
        .assert_header("cache-control", "public, s-maxage=60");
    app.get("/docs/api")
        .await
        .assert_header("cache-control", "public, s-maxage=60");
}

#[laravel::test(app = app)]
async fn reserved_attribute_names_can_be_allowed(app: Application) {
    let response = app.get("/api/airports/egll?include=manager").await;
    response.assert_ok();
    assert_eq!(
        response.json(),
        json!({
            "data": {
                "type": "airports",
                "id": "EGLL",
                "attributes": { "type": "large_airport", "id": 2434 },
                "relationships": { "manager": { "data": { "type": "users", "id": "1" } } },
            },
            "included": [{ "type": "users", "id": "1", "attributes": { "name": "Taylor" } }],
        })
    );

    let api = app.get("/docs/api.json").await.json();
    let airport = &api["components"]["schemas"]["AirportResource"]["properties"];
    assert_eq!(airport["type"], json!({ "type": "string", "const": "airports" }));
    assert_eq!(airport["attributes"]["required"], json!(["type", "id"]));
    assert_eq!(
        airport["attributes"]["properties"]["type"]["description"],
        "The type of the airport."
    );
    assert_eq!(airport["attributes"]["properties"]["id"]["type"], "integer");
}

#[laravel::test(app = app)]
async fn sparse_fields_can_keep_relationships(app: Application) {
    let response = app
        .get("/api/posts-sparse?fields[posts]=title&fields[users]=name&include=author")
        .await;
    response.assert_ok();
    // `author` and `comments` stay although `fields[posts]` lists only `title`, and the author is
    // still included.
    assert_eq!(
        response.text(),
        json!({
            "data": [{
                "type": "posts",
                "id": "1",
                "attributes": { "title": "Hello" },
                "relationships": {
                    "author": { "data": { "type": "users", "id": "1" } },
                    "comments": { "data": [{ "type": "comments", "id": "7" }, { "type": "comments", "id": "8" }] },
                },
                "links": { "self": "/api/posts/1" },
            }],
            "included": [{ "type": "users", "id": "1", "attributes": { "name": "Taylor" } }],
            "links": { "self": "/api/posts-sparse" },
            "meta": { "count": 1 },
        })
        .to_string()
    );
}

#[laravel::test(app = app)]
async fn collection_keeps_the_shape_of_the_models(_app: Application) {
    use laravel::pagination::Paginator;
    use posts::{Post, PostResource};

    let models = vec![
        Post {
            id: 5,
            title: "Five".into(),
        },
        Post {
            id: 6,
            title: "Six".into(),
        },
    ];
    let ids = |resources: &[PostResource]| resources.iter().map(|post| post.id).collect::<Vec<_>>();

    // A paginator stays a paginator, with its page numbers.
    let page: Paginator<PostResource> = PostResource::collection(Paginator::new(models.clone(), 12, 2, 3)).into_inner();
    assert_eq!(ids(page.items()), [5, 6]);
    assert_eq!((page.current_page(), page.last_page(), page.total()), (3, 6, 12));

    // A borrowed `Vec`, a slice, and an owned `Vec` become a `Vec`.
    let borrowed: Vec<PostResource> = PostResource::collection(&models).into_inner();
    let slice: Vec<PostResource> = PostResource::collection(&models[1..]).into_inner();
    let owned: Vec<PostResource> = PostResource::collection(models).into_inner();
    assert_eq!(
        (ids(&borrowed), ids(&slice), ids(&owned)),
        (vec![5, 6], vec![6], vec![5, 6])
    );
}
