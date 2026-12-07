# Introduction

Laravel JSON:API gives [Laravel Rust](https://laravel.com/rust) applications two things:

- **JSON:API resources.** You describe each resource as a Rust struct. Responses follow the [JSON:API specification](https://jsonapi.org), with relationships, `include`, sparse fieldsets, and pagination.
- **An OpenAPI document that stays in sync.** The crate reads your routes, your handlers' argument and return types, your validation rules, and your doc comments. From them it generates an OpenAPI 3.1 document and serves a documentation UI. You don't write schemas by hand.

## A resource

A resource is a struct that derives `JsonApiResource`. The `id` field becomes the resource's `id`, `Relationship` fields become relationships, and every other field is an attribute:

```rust
#[derive(JsonApiResource)]
pub struct PostResource {
    pub id: i64,
    /// The post's title.
    pub title: String,
    pub status: Status,
    /// Who wrote the post.
    pub author: Relationship<UserResource>,
}

impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            status: post.status,
            author: Relationship::of(&post.user),
        }
    }
}
```

## A handler

Return the resource wrapped in `JsonApi`, and add `#[operation]` so the handler is documented:

```rust
/// Show a post
#[operation]
pub async fn show(mut post: Post) -> laravel::Result<JsonApi<PostResource>> {
    post.load(Post::user).await?;

    Ok(JsonApi::new(PostResource::from(&post)))
}
```

`GET /api/posts/1?include=author&fields[posts]=title,status,author` responds with:

```json
{
  "data": {
    "type": "posts",
    "id": "1",
    "attributes": {
      "title": "Hello, world",
      "status": "published"
    },
    "relationships": {
      "author": {
        "data": { "type": "users", "id": "1" }
      }
    }
  },
  "included": [
    {
      "type": "users",
      "id": "1",
      "attributes": { "name": "Taylor" }
    }
  ]
}
```

The OpenAPI document describes the same operation:

- the `post` path parameter
- the `include` and `fields[...]` query parameters
- a `200` response with the `PostResource` schema, including the doc comments as descriptions
- a `400` response for an unknown `include`
- a `404` response, because the post is bound from the route

## What's included

- **Resources:** conditional attributes with `When`, relationships that are only rendered when they were loaded, and `PostResource::collection` for paginators. [Read more](resources.md).
- **Schemas from types:** `#[derive(ToSchema)]` reads `serde` attributes, `#[validate(..)]` rules, and doc comments. [Read more](schemas.md).
- **Operations from signatures:** request bodies, query and path parameters, success and error responses, and security. [Read more](operations.md).
- **A documentation UI:** Stoplight Elements, Scalar, or Swagger UI at `/docs/api`, the document at `/docs/api.json`, and an `api:export` command. [Read more](configuration.md).

For a complete application, see the [blog example](https://github.com/ryangjchandler/laravel-jsonapi-rust/tree/main/examples/blog).

Next, [install the crate](installation.md).
