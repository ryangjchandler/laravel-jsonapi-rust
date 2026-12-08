# JSON:API resources

A resource is a struct that derives `JsonApiResource`. This is the Rust counterpart of Laravel PHP's `JsonApiResource` class:

- The `id` field (or the field marked `#[jsonapi(id)]`) becomes the resource `id`, rendered as a string.
- `Relationship<T>` fields become `relationships`.
- Every other field is an attribute.

```rust
use laravel_jsonapi::prelude::*;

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

Field options are `#[jsonapi(id)]`, `#[jsonapi(rename = "...")]`, `#[jsonapi(skip)]`, `#[jsonapi(relationship)]`, `#[jsonapi(attribute)]`, and `#[jsonapi(allow_reserved)]`. Use `#[jsonapi(attribute, rename = "...")]` to treat a field named `id` as an attribute.

`type` and `id` are reserved by JSON:API, so an attribute or relationship with either name is a compile error. Rename the field with `#[jsonapi(rename = "...")]`. When clients already read an attribute with one of these names, such as an API you're porting from PHP, keep it with `allow_reserved`:

```rust
/// The type of the airport.
#[jsonapi(rename = "type", allow_reserved)]
pub kind: AirportType,

#[jsonapi(attribute, allow_reserved)] // a field named `id` as an `id` attribute
pub id: u64,
```

The attribute renders inside `attributes`, next to the resource object's own `type` and `id`, and the schema lists it. Relationships can't use the reserved names, even with `allow_reserved`.

## Building resources from models

Implement `From<&Post>` for your resource. Build one resource with `PostResource::from(&post)`, and many with `PostResource::collection(posts)`, like Laravel's `PostResource::collection($posts)`. `collection` returns the `JsonApi` response, so a handler can return it as is or chain `.meta(..)` and `.link(..)` onto it; `.into_inner()` gives the resources. It keeps the shape of what you pass it:

| Models | Resources |
| --- | --- |
| `Paginator<Post>` | `Paginator<PostResource>` |
| `SimplePaginator<Post>` | `SimplePaginator<PostResource>` |
| `CursorPaginator<Post>` | `CursorPage<PostResource>` (with the `database` feature) |
| `Vec<Post>`, `&Vec<Post>`, `&[Post]` | `Vec<PostResource>` |

For an iterator, map it yourself: `posts.iter().map(PostResource::from).collect()`.

`Relationship::of` plays the role of Laravel's `whenLoaded`. Pass it a model's relation, and it converts each loaded model with the resource's `From` implementation. A relation that wasn't eager-loaded is left out of the document instead of triggering a query:

```rust
impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            // ...
            author: Relationship::of(&post.user),         // Relationship<UserResource>
            comments: Relationship::of(&post.comments),   // Relationship<Vec<CommentResource>>
        }
    }
}
```

It works with every laravel-rust relation: `BelongsTo`, `HasOne`, `HasOneThrough`, `MorphOne`, and `MorphTo` give one resource, and `HasMany`, `HasManyThrough`, `MorphMany`, `BelongsToMany`, `MorphToMany`, and `MorphedByMany` give a `Vec`. It needs the crate's `database` feature.

When a resource needs more than the model, convert with your own closure using `of_with`:

```rust
author: Relationship::of_with(&post.user, |user| UserResource::for_viewer(user, viewer)),
```

For data that doesn't come from a relation, `Relationship::when_loaded(option)` takes an `Option` directly.

## Responses

A resource is a response on its own, a JSON:API document with the resource as its primary data:

```rust
pub async fn show(post: Post) -> PostResource {
    PostResource::from(&post)
}
```

For anything more, return a `JsonApi<D>`. `D` may be:

- a resource
- an `Option` of a resource (`data: null` when `None`)
- a `Vec` of resources
- a `laravel::pagination::Paginator` of resources, which adds `meta.page` and `first`, `last`, `prev`, and `next` links
- a `SimplePaginator` of resources, which adds `meta.page` with `currentPage` and `perPage`, and `first`, `prev`, and `next` links
- a `CursorPage` of resources, built from a `CursorPaginator`, which adds `meta.path`, `meta.per_page`, `meta.next_cursor`, `meta.prev_cursor`, and `prev` and `next` links. It needs the crate's `database` feature.
- a type of your own that implements `Document` (see [Your own documents](#your-own-documents))

```rust
pub async fn index() -> laravel::Result<JsonApi<Paginator<PostResource>>> {
    let posts = Post::query().with(Post::user).paginate(15).await?;
    Ok(PostResource::collection(posts))
}

pub async fn store(/* ... */) -> laravel::Result<JsonApi<PostResource, 201>> {
    Ok(JsonApi::created(resource))
}
```

Add top-level members with `.meta("key", value)` and `.link("self", url)`, which also need `JsonApi`. Responses use `Content-Type: application/vnd.api+json`.

Every response honours the request's query string:

- `?include=author,comments.author` adds the related resources to `included`, deduplicated by type and ID, up to 3 levels deep. An unknown path is a `400` JSON:API error document, unless the response calls `.ignore_unknown_includes()`, which drops unknown paths instead.
- `?fields[posts]=title,author` keeps only those attributes and relationships of each `posts` resource. With `.sparse_fields_attributes_only()`, it keeps every relationship.

To render for a query other than the request's, such as one the handler parsed itself, pass it with `.with_query(query)`.

## Response format

Every response starts from a `Format`, which is plain JSON:API written by `serde_json` until you change it. When you port an API from Laravel PHP and clients compare responses byte for byte, `Format::php()` matches one built with timacdonald/json-api. Set it once on the provider:

```rust
Api::new().format(Format::php())
```

`Format::php()` turns on all of these, and each one can also be set on its own, such as `Format::new().included_last(true)` or `Format::php().sparse_fields_attributes_only(false)`:

- `encoding(Encoding::Php)` matches PHP's `json_encode`: it escapes `/` and non-ASCII characters and writes floats as PHP does.
- `id_before_type` writes each resource object's `id` before its `type`, in `data` and `included`.
- `included_last` writes `included` after `links` and `meta` instead of right after `data`.
- `empty_links_as_array` writes empty `links` that a document keeps, such as a `CursorPage` without cursors, as `[]` instead of `{}`. The OpenAPI document still describes `links` as an object.
- `sparse_fields_attributes_only` applies `fields[type]` to attributes only, so every relationship stays in the resource object. By default, as the JSON:API specification says, `fields[type]` also leaves out the relationships it doesn't list.

A response can override the default with `.format(Format::new())`, or turn on one setting with `.encoding(..)`, `.id_before_type()`, `.included_last()`, `.empty_links_as_array()`, or `.sparse_fields_attributes_only()`. Without the `Api` provider, set the default with `laravel_jsonapi::format::set_default(..)` when the application starts.

## Your own documents

Implement `Document` for a page type your application paginates itself. `top_level` adds the runtime `meta` and `links`, and the schema hooks document them:

- `schema_suffix()` names the schema component, such as `Page` in `PostResourcePageDocument`. Give each type its own suffix.
- `top_level_schema(generator)` returns a `TopLevelSchema` with the schemas of `meta` and `links` and whether each is required.
- `describe(context)` adds what the document reads from the request, such as a `page` query parameter.
- `keep_empty_links()` and `keep_empty_meta()` keep `"links": {}` and `"meta": {}` when they're empty.

`Paginator` and `CursorPage` are implemented with these hooks, so their source is a working example.

