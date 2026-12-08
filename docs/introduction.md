# Introduction

- [Overview](#overview)
- [Defining a Resource](#defining-a-resource)
- [Returning a Resource](#returning-a-resource)
- [The Generated Documentation](#the-generated-documentation)
- [Next Steps](#next-steps)

## Overview

Laravel JSON:API gives [Laravel Rust](https://laravel.com/rust) applications two things:

- **API resources.** You describe each resource as a Rust struct, and the crate turns it into a response. Resources may be plain JSON, like Laravel's `JsonResource`, or follow the [JSON:API specification](https://jsonapi.org), with relationships, `include`, sparse fieldsets, and pagination.
- **An OpenAPI document that stays in sync.** The crate reads your routes, your handlers' argument and return types, your validation rules, and your doc comments. From them, it generates an OpenAPI 3.1 document and serves a documentation UI. You never write a schema by hand.

## Defining a Resource

A JSON:API resource is a struct that derives `JsonApiResource`. The `id` field becomes the resource's `id`, `Relationship` fields become relationships, and every other field is an attribute:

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

## Returning a Resource

A resource is a response on its own, so your handler may simply return it. Add the `#[operation]` attribute so the handler is documented:

```rust
/// Show a post
#[operation]
pub async fn show(mut post: Post) -> laravel::Result<PostResource> {
    post.load(Post::user).await?;

    Ok(PostResource::make(&post))
}
```

A request to `GET /api/posts/1?include=author&fields[posts]=title,status,author` will receive the following response:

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

## The Generated Documentation

The OpenAPI document describes the same operation, using nothing but the handler's signature and doc comment:

- the `post` path parameter
- the `include` and `fields[...]` query parameters
- a `200` response with the `PostResource` schema, using your doc comments as descriptions
- a `400` response for an unknown `include`
- a `404` response, because the post is bound from the route

## Next Steps

Now that you've seen the basics, you're ready to [install the crate](installation.md). After that, you may want to read about:

- [API resources](api-resources.md), for APIs that answer with plain JSON.
- [JSON:API resources](jsonapi/resources.md), with [relationships](jsonapi/relationships.md), [`include` and sparse fieldsets](jsonapi/includes-and-fields.md), [pagination](jsonapi/pagination.md), and [request documents](jsonapi/requests.md).
- [Schemas](schemas.md), which `#[derive(ToSchema)]` builds from `serde` attributes, validation rules, and doc comments.
- [Operations](operations.md): request bodies, parameters, responses, and security from a handler's signature.

For a complete application, see the [blog example](https://github.com/ryangjchandler/laravel-jsonapi-rust/tree/main/examples/blog).
