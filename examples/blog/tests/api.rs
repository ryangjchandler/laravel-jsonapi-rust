use app::http::resources::{CommentResource, UserResource};
use app::models::{Comment, Post, Status, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_jsonapi::{Relationship, When};

async fn seed() -> laravel::Result<(User, Post)> {
    let taylor = create!(User {
        name: "Taylor",
        email: "taylor@example.com",
        password: "password",
        api_token: Some("taylor-token".to_owned()),
    })
    .await?;
    let abigail = create!(User {
        name: "Abigail",
        email: "abigail@example.com",
        password: "password",
        api_token: None::<String>,
    })
    .await?;
    let post = create!(Post {
        user: &taylor,
        title: "Hello, world",
        body: "The first post.",
        status: Status::Published,
        published_at: laravel::now(),
    })
    .await?;
    create!(Comment {
        post_id: post.id,
        user: &abigail,
        body: "Welcome!"
    })
    .await?;
    Ok((taylor, post))
}

#[laravel::test(app = app::testing)]
async fn posts_render_with_their_includes(app: Application) -> laravel::Result<()> {
    let (_, post) = seed().await?;

    let response = app
        .get(format!("/api/posts/{}?include=author,comments.author", post.id))
        .await;
    response
        .assert_ok()
        .assert_header("content-type", "application/vnd.api+json");
    let doc = response.json();

    assert_eq!(doc["data"]["type"], "posts");
    assert_eq!(doc["data"]["attributes"]["title"], "Hello, world");
    assert_eq!(doc["data"]["relationships"]["author"]["data"]["type"], "users");
    let included: Vec<(String, String)> = doc["included"]
        .as_array()
        .unwrap()
        .iter()
        .map(|resource| {
            (
                resource["type"].as_str().unwrap().to_owned(),
                resource["attributes"].to_string(),
            )
        })
        .collect();
    assert_eq!(included.len(), 3, "{included:?}");
    // Nobody's email is shown to a guest.
    assert!(
        included.iter().all(|(_, attributes)| !attributes.contains("email")),
        "{included:?}"
    );
    Ok(())
}

#[laravel::test(app = app::testing)]
async fn posts_are_paginated(app: Application) -> laravel::Result<()> {
    seed().await?;

    let doc = app.get("/api/posts?per_page=10&fields[posts]=title").await.json();
    assert_eq!(doc["data"][0]["attributes"], json!({ "title": "Hello, world" }));
    assert_eq!(
        doc["meta"]["page"],
        json!({ "currentPage": 1, "perPage": 10, "lastPage": 1, "total": 1 })
    );
    assert!(doc["links"]["first"].as_str().unwrap().contains("page=1"));
    Ok(())
}

#[laravel::test(app = app::testing)]
async fn writing_needs_a_token_and_valid_input(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.post("/api/posts")
        .json(json!({ "data": { "type": "posts", "attributes": { "title": "Nope" } } }))
        .await
        .assert_status(401);

    app.post("/api/posts")
        .header("authorization", "Bearer taylor-token")
        .json(json!({ "data": { "type": "posts", "attributes": { "title": "", "status": "draft" } } }))
        .await
        .assert_status(422);

    let response = app
        .post("/api/posts")
        .header("authorization", "Bearer taylor-token")
        .json(json!({
            "data": {
                "type": "posts",
                "attributes": { "title": "Second", "body": "Again.", "status": "draft" },
            },
        }))
        .await;
    response.assert_status(201);
    let doc = response.json();
    assert_eq!(doc["data"]["attributes"]["published_at"], serde_json::Value::Null);
    // `store` loads only the author, so the comments relationship is left out.
    assert_eq!(
        doc["data"]["relationships"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["author"]
    );
    Ok(())
}

#[laravel::test(app = app::testing)]
async fn the_api_is_documented_from_its_code(app: Application) {
    let doc = app.get("/docs/api.json").await.assert_ok().json();

    assert_eq!(doc["info"]["title"], "Blog API");
    let paths: Vec<&String> = doc["paths"].as_object().unwrap().keys().collect();
    assert_eq!(paths, ["/posts", "/posts/{post}", "/feed", "/latest", "/me"]);

    // Routes behind `Authenticate` use the token scheme and can be unauthenticated.
    let store = &doc["paths"]["/posts"]["post"];
    assert_eq!(store["security"], json!([{ "token": [] }]));
    assert!(store["responses"]["401"].is_object());
    assert_eq!(doc["paths"]["/posts"]["get"]["security"], json!([]));
    assert!(doc["components"]["schemas"].get("PostFilters").is_none());

    // `#[model]` route parameters use the model's key.
    let show = &doc["paths"]["/posts/{post}"]["get"];
    assert_eq!(show["parameters"][0]["schema"]["type"], "integer");

    let update = &doc["components"]["schemas"]["UpdatePost"];
    assert!(
        update.get("required").is_none(),
        "every `Sometimes` field is optional: {update}"
    );
    assert_eq!(update["properties"]["title"]["maxLength"], 255);
}

#[laravel::test(app = app::testing)]
async fn the_feed_is_a_cursor_page(app: Application) -> laravel::Result<()> {
    let (taylor, _) = seed().await?;

    // One post: no other pages, so `links` stays, empty.
    let doc = app.get("/api/feed").await.assert_ok().json();
    assert_eq!(doc["links"], json!({}));
    assert_eq!(doc["meta"]["per_page"], 2);
    assert_eq!(doc["meta"]["next_cursor"], serde_json::Value::Null);
    assert!(doc["meta"]["path"].as_str().unwrap().ends_with("/api/feed"));

    for title in ["Two", "Three"] {
        create!(Post {
            user: &taylor,
            title,
            body: "...",
            status: Status::Draft,
            published_at: None::<laravel::time::Timestamp>
        })
        .await?;
    }
    let doc = app.get("/api/feed").await.json();
    assert_eq!(doc["data"].as_array().unwrap().len(), 2);
    let next = doc["links"]["next"].as_str().unwrap().to_owned();
    assert!(doc["meta"]["next_cursor"].is_string());
    let path = next
        .split_once("/api/")
        .map(|(_, rest)| format!("/api/{rest}"))
        .unwrap();
    let doc = app.get(path).await.json();
    assert_eq!(doc["data"][0]["attributes"]["title"], "Hello, world");
    assert!(doc["links"]["prev"].is_string());

    let api = app.get("/docs/api.json").await.json();
    let feed = &api["paths"]["/feed"]["get"];
    assert!(
        feed["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "cursor")
    );
    let schema = &api["components"]["schemas"]["PostResourceCursorPageDocument"];
    assert_eq!(
        schema["properties"]["meta"]["required"],
        json!(["path", "per_page", "next_cursor", "prev_cursor"])
    );
    Ok(())
}

#[laravel::test(app = app::testing)]
async fn relationships_convert_model_relations(_app: Application) -> laravel::Result<()> {
    let (taylor, mut post) = seed().await?;
    let comments: Relationship<Vec<CommentResource>> = Relationship::of(&post.comments);
    assert!(comments.is_not_loaded());

    post.load((Post::user, Post::comments)).await?;
    let comments: Relationship<Vec<CommentResource>> = Relationship::of(&post.comments);
    assert_eq!(comments.as_loaded().map(Vec::len), Some(1));

    // `of_with` converts with the closure, here showing the author their own email.
    let author = Relationship::of_with(&post.user, |user| UserResource::for_viewer(user, Some(taylor.id)));
    assert_eq!(
        author.as_loaded().unwrap().email,
        When::Present("taylor@example.com".to_owned())
    );
    Ok(())
}

#[laravel::test(app = app::testing)]
async fn the_latest_posts_are_a_simple_page(app: Application) -> laravel::Result<()> {
    let (taylor, _) = seed().await?;
    for title in ["Two", "Three"] {
        create!(Post {
            user: &taylor,
            title,
            body: "...",
            status: Status::Draft,
            published_at: None::<laravel::time::Timestamp>
        })
        .await?;
    }

    let doc = app.get("/api/latest").await.assert_ok().json();
    let titles: Vec<&str> = doc["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|post| post["attributes"]["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Three", "Two"]);
    assert_eq!(doc["meta"], json!({ "page": { "currentPage": 1, "perPage": 2 } }));
    assert_eq!(doc["links"]["prev"], serde_json::Value::Null);
    assert!(doc["links"]["first"].as_str().unwrap().ends_with("/api/latest?page=1"));
    assert!(doc["links"]["next"].as_str().unwrap().ends_with("/api/latest?page=2"));

    // The last page has no next page.
    let doc = app.get("/api/latest?page=2").await.assert_ok().json();
    assert_eq!(doc["data"][0]["attributes"]["title"], "Hello, world");
    assert_eq!(doc["links"]["next"], serde_json::Value::Null);
    assert!(doc["links"]["prev"].as_str().unwrap().ends_with("/api/latest?page=1"));

    let api = app.get("/docs/api.json").await.json();
    let latest = &api["paths"]["/latest"]["get"];
    assert_eq!(
        latest["responses"]["200"]["content"]["application/vnd.api+json"]["schema"]["$ref"],
        "#/components/schemas/PostResourceSimplePageDocument"
    );
    assert!(
        latest["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "page")
    );
    let schema = &api["components"]["schemas"]["PostResourceSimplePageDocument"];
    assert_eq!(
        schema["properties"]["meta"]["properties"]["page"]["required"],
        json!(["currentPage", "perPage"])
    );
    assert_eq!(
        schema["properties"]["links"]["required"],
        json!(["first", "prev", "next"])
    );
    Ok(())
}
