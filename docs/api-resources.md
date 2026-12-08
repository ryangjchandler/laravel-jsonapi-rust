# API resources

A plain API resource is the Rust counterpart of Laravel's `JsonResource`: a struct that describes what a model looks like to clients, without the JSON:API document shape. Use it when your API answers with plain JSON. For JSON:API, see [JSON:API resources](resources.md).

```rust
use laravel_jsonapi::{JsonResource, When};

/// A blog post.
#[derive(JsonResource)]
#[serde(rename_all = "camelCase")]
pub struct PostResource {
    pub id: i64,
    /// The post's title.
    pub title: String,
    pub published_at: Option<Timestamp>,
    /// Shown only to the author, like Laravel's `when`.
    pub draft_notes: When<String>,
}

impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            published_at: post.published_at,
            draft_notes: When::when(post.is_draft(), || post.notes.clone()),
        }
    }
}
```

The derive implements `Serialize` and `ToSchema`, so don't derive them yourself. It reads `serde`'s `rename`, `rename_all`, and `skip`, and `#[schema(..)]` attributes, as [`ToSchema`](schemas.md) does. A `When` field that's missing is left out of the response and is optional in the schema. Doc comments become descriptions.

## Responses

A resource is a response on its own:

```rust
/// Show a post
#[operation]
pub async fn show(post: Post) -> PostResource {
    PostResource::from(&post)
}
```

```json
{ "data": { "id": 1, "title": "Hello, world", "publishedAt": "2026-12-08T10:00:00Z" } }
```

For a collection, another status, or extra top-level keys, return a `ResourceResponse`. `PostResource::collection` converts models with your `From` implementation and keeps the shape of what you pass it:

```rust
/// List posts
#[operation]
pub async fn index() -> laravel::Result<ResourceResponse<Paginator<PostResource>>> {
    let posts = Post::query().paginate(15).await?;

    Ok(ResourceResponse::new(PostResource::collection(posts)))
}

/// Create a post
#[operation]
pub async fn store(Valid(input): Valid<StorePost>) -> laravel::Result<ResourceResponse<PostResource, 201>> {
    let post = create!(Post { ..input }).await?;

    Ok(ResourceResponse::created(PostResource::from(&post)).additional("message", "The post was created."))
}
```

| Data | Body |
| --- | --- |
| `PostResource` | `{"data": {...}}` |
| `Vec<PostResource>` | `{"data": [...]}` |
| `Paginator<PostResource>`, `SimplePaginator<PostResource>` | `data`, `links` (`first`, `last`, `prev`, `next`), and `meta` with the page numbers, as Laravel's paginated resource collections answer |
| `CursorPage<PostResource>` (with the `database` feature) | `data`, `links`, and `meta` with the cursors |

`additional` adds a top-level key, like Laravel's `additional`. Adding `meta` to a paginated response merges into its `meta`.

The OpenAPI document gets each body as a component, such as `PostResourceResponse` or `PostResourcePageResponse`, and paginated responses get the `page` or `cursor` query parameter.

Responses use the encoding of the format set with `Api::format`, so `Format::php()` writes JSON as PHP's `json_encode` does. Change one response's encoding with `.encoding(Encoding::Php)`.

## Wrapping

Like Laravel, resources are wrapped in `data`. To answer with the resource itself, turn wrapping off for the whole application, like `JsonResource::withoutWrapping()`:

```rust
providers.add(Api::new().without_wrapping());
```

Or choose a resource's key, like Laravel's `$wrap`:

```rust
#[derive(JsonResource)]
#[resource(wrap = "user")]        // {"user": {...}}
pub struct UserResource { /* ... */ }

#[derive(JsonResource)]
#[resource(wrap = None)]          // {...}
pub struct HealthResource { /* ... */ }
```

A resource's own setting wins over the application's. As in Laravel, a response that has more than its data is still wrapped, in `data` when the resource has no key of its own: paginated responses, which need `links` and `meta`, and responses with `additional` keys. The OpenAPI document follows the same rules, except for `additional`, which it can't see.

