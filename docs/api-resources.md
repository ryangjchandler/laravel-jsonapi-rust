# API Resources

- [Introduction](#introduction)
- [Writing Resources](#writing-resources)
    - [Conditional Attributes](#conditional-attributes)
- [Returning Resources](#returning-resources)
    - [Resource Collections](#resource-collections)
    - [Created Resources](#created-resources)
    - [Adding Top-Level Keys](#adding-top-level-keys)
- [Pagination](#pagination)
- [Data Wrapping](#data-wrapping)
- [Encoding](#encoding)

## Introduction

When building an API, you need a layer between your models and the JSON your API returns. API resources are that layer: a struct that describes what a model looks like to clients, the Rust counterpart of Laravel's `JsonResource`.

Plain API resources answer with plain JSON. If your API follows the JSON:API specification, use [JSON:API resources](resources.md) instead.

## Writing Resources

A resource is a struct that derives `JsonResource`. Implement `From<&Model>` to build it from your model:

```rust
use laravel_jsonapi::prelude::*;

/// A blog post.
#[derive(JsonResource)]
#[serde(rename_all = "camelCase")]
pub struct PostResource {
    pub id: i64,
    /// The post's title.
    pub title: String,
    pub published_at: Option<Timestamp>,
}

impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            published_at: post.published_at,
        }
    }
}
```

The derive implements `Serialize` and `ToSchema` for you, so don't derive them yourself. It reads `serde`'s `rename`, `rename_all`, and `skip`, and the `#[schema(..)]` attributes described in the [schemas](schemas.md) documentation. Doc comments become descriptions in the OpenAPI document.

### Conditional Attributes

Sometimes you only want to include an attribute when a condition is met, like Laravel's `when` method. Give the field the `When` type:

```rust
#[derive(JsonResource)]
pub struct PostResource {
    pub id: i64,
    /// Shown only to the author.
    pub draft_notes: When<String>,
}

impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            draft_notes: When::when(post.is_draft(), || post.notes.clone()),
        }
    }
}
```

When the condition is false, the attribute is left out of the response entirely. `When::when_some(option)` does the same for an `Option`, like Laravel's `whenNotNull`. In the OpenAPI document, a `When` field is optional.

## Returning Resources

A resource is a response on its own, so a handler may return it directly. Build it from a model with `make`, like Laravel's `PostResource::make($post)`:

```rust
/// Show a post
#[operation]
pub async fn show(post: Post) -> PostResource {
    PostResource::make(&post)
}
```

```json
{ "data": { "id": 1, "title": "Hello, world", "publishedAt": "2026-12-08T10:00:00Z" } }
```

### Resource Collections

To return many resources, use the `collection` method. It converts each model with your `From` implementation and returns a `ResourceResponse`:

```rust
/// List posts
#[operation]
pub async fn index() -> laravel::Result<ResourceResponse<Vec<PostResource>>> {
    let posts = Post::query().get().await?;

    Ok(PostResource::collection(posts))
}
```

The `collection` method accepts a `Vec`, a slice, or any of Laravel Rust's paginators, and keeps the shape of what you pass it. To take the resources back out of the response, call `into_inner`.

### Created Resources

When a handler creates a model, it should respond with a `201` status. Wrap the model in `Created`, and `make` returns a `ResourceResponse<Created<PostResource>>` instead of the resource:

```rust
/// Create a post
#[operation]
pub async fn store(Valid(input): Valid<StorePost>) -> laravel::Result<ResourceResponse<Created<PostResource>>> {
    let post = create!(Post { ..input }).await?;

    Ok(PostResource::make(Created(&post)))
}
```

The OpenAPI document lists a `201` response for this operation. If you already have the resource, write `ResourceResponse::new(Created(resource))`.

### Adding Top-Level Keys

To add a key beside `data`, use the `additional` method, like Laravel's `additional`:

```rust
Ok(PostResource::make(Created(&post)).additional("message", "The post was created."))
```

```json
{ "data": { "id": 1, "title": "Hello, world" }, "message": "The post was created." }
```

## Pagination

You may pass a paginator to the `collection` method. The response includes `links` and `meta` with the paginator's state, as Laravel's paginated resource collections do, and the operation is documented with a `page` query parameter:

```rust
/// List posts
#[operation]
pub async fn index() -> laravel::Result<ResourceResponse<Paginator<PostResource>>> {
    let posts = Post::query().paginate(15).await?;

    Ok(PostResource::collection(posts))
}
```

| Data | Body |
| --- | --- |
| `PostResource` | `{"data": {...}}` |
| `Vec<PostResource>` | `{"data": [...]}` |
| `Paginator<PostResource>`, `SimplePaginator<PostResource>` | `data`, `links` (`first`, `last`, `prev`, `next`), and `meta` with the page numbers |
| `CursorPage<PostResource>` | `data`, `links`, and `meta` with the cursors, documented with a `cursor` query parameter |

> [!NOTE]
> `CursorPage`, built from a `CursorPaginator`, needs the crate's `database` feature.

Adding `meta` with `additional` merges into the paginator's `meta`. In the OpenAPI document, each body becomes a component, such as `PostResourceResponse` or `PostResourcePageResponse`.

## Data Wrapping

By default, your resource is wrapped in a `data` key. To return the resource itself, you may turn wrapping off for the whole application, like Laravel's `JsonResource::withoutWrapping()`:

```rust
providers.add(Api::new().without_wrapping());
```

You may also choose a resource's key, like Laravel's `$wrap` property, or turn wrapping off for one resource:

```rust
#[derive(JsonResource)]
#[resource(wrap = "user")]        // {"user": {...}}
pub struct UserResource { /* ... */ }

#[derive(JsonResource)]
#[resource(wrap = None)]          // {...}
pub struct HealthResource { /* ... */ }
```

A resource's own setting wins over the application's.

> [!NOTE]
> As in Laravel, a response that has more than its data is always wrapped, in `data` when the resource has no key of its own. This includes paginated responses, which need `links` and `meta`, and responses with `additional` keys. The OpenAPI document follows the same rules, except for `additional`, which it can't see.

## Encoding

Responses are encoded as the [format](resources.md#response-format) set with `Api::format` says, so `Format::php()` writes JSON as PHP's `json_encode` does. To change one response's encoding, call `encoding`:

```rust
Ok(PostResource::collection(posts).encoding(Encoding::Php))
```
