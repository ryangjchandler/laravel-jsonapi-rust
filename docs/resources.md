# JSON:API resources

A resource is a struct that derives `JsonApiResource`. This is the Rust counterpart of Laravel PHP's `JsonApiResource` class:

- The `id` field (or the field marked `#[jsonapi(id)]`) becomes the resource `id`, rendered as a string.
- `Relationship<T>` fields become `relationships`.
- Every other field is an attribute.

```rust
use laravel_jsonapi::{JsonApiResource, Relationship, When};

/// A blog post.
#[derive(JsonApiResource)]
#[jsonapi(type = "posts", links = PostResource::links)]
pub struct PostResource {
    pub id: i64,
    /// The post's title.
    pub title: String,
    pub status: Status,
    pub published_at: Option<Timestamp>,
    /// Shown only to the author, like Laravel's `when`.
    pub draft_notes: When<String>,
    pub author: Relationship<UserResource>,
    pub comments: Relationship<Vec<CommentResource>>,
}
```

If you leave out `type`, it is the struct name without `Resource`, pluralised and in kebab case: `BlogCategoryResource` becomes `blog-categories`.

Container options:

| Option | Meaning |
| --- | --- |
| `type = "posts"` | The resource `type` |
| `name = "Post"` | The schema component name (defaults to the struct name) |
| `rename_all = "camelCase"` | Rename attributes, like serde's `rename_all` |
| `links = path::to::fn` | `fn(&Self) -> serde_json::Map<String, Value>` for the resource's `links` |
| `meta = path::to::fn` | `fn(&Self) -> impl Serialize` for the resource's `meta` |

Field options are `#[jsonapi(id)]`, `#[jsonapi(rename = "...")]`, `#[jsonapi(skip)]`, `#[jsonapi(relationship)]`, and `#[jsonapi(attribute)]`. Use `#[jsonapi(attribute)]` to treat a field named `id` as an attribute.

## Building resources from models

Implement `From` for your model, then map collections with `collection` (like `PostResource::collection($posts)`) or a paginator's `map`.

`Relationship::when_loaded` plays the role of Laravel's `whenLoaded`. A relationship that wasn't eager-loaded is left out of the document instead of triggering a query:

```rust
impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            // ...
            author: Relationship::when_loaded(post.user.try_loaded().map(UserResource::from)),
            comments: Relationship::when_loaded(
                post.comments.try_loaded().map(CommentResource::collection),
            ),
        }
    }
}
```

## Responses

Return a `JsonApi<D>`. `D` may be:

- a resource
- an `Option` of a resource (`data: null` when `None`)
- a `Vec` of resources
- a `laravel::pagination::Paginator` of resources, which adds `meta.page` and `first`, `last`, `prev`, and `next` links

```rust
pub async fn index() -> laravel::Result<JsonApi<Paginator<PostResource>>> {
    let posts = Post::query().with(Post::user).paginate(15).await?;
    Ok(JsonApi::new(posts.map(PostResource::from)))
}

pub async fn store(/* ... */) -> laravel::Result<JsonApi<PostResource, 201>> {
    Ok(JsonApi::created(resource))
}
```

Add top-level members with `.meta("key", value)` and `.link("self", url)`. Responses use `Content-Type: application/vnd.api+json`.

Every response honours the request's query string:

- `?include=author,comments.author` adds the related resources to `included`, deduplicated by type and ID, up to 3 levels deep. An unknown path is a `400` JSON:API error document.
- `?fields[posts]=title,author` keeps only those attributes and relationships of each `posts` resource.
