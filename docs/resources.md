# JSON:API Resources

- [Introduction](#introduction)
- [Writing Resources](#writing-resources)
    - [Resource Types](#resource-types)
    - [Attributes](#attributes)
    - [Conditional Attributes](#conditional-attributes)
    - [Reserved Names](#reserved-names)
- [Relationships](#relationships)
- [Returning Resources](#returning-resources)
    - [Resource Collections](#resource-collections)
    - [Created Resources](#created-resources)
    - [Top-Level Meta and Links](#top-level-meta-and-links)
- [Pagination](#pagination)
- [Includes and Sparse Fieldsets](#includes-and-sparse-fieldsets)
- [Response Format](#response-format)

## Introduction

JSON:API resources follow the [JSON:API specification](https://jsonapi.org): each resource has a `type`, an `id`, `attributes`, and `relationships`, and clients may ask for related resources with `include` and for fewer fields with `fields`. They are the Rust counterpart of Laravel's `JsonApiResource` class.

If your API answers with plain JSON, use [API resources](api-resources.md) instead.

## Writing Resources

A resource is a struct that derives `JsonApiResource`. Implement `From<&Model>` to build it from your model:

```rust
use laravel_jsonapi::prelude::*;

/// A blog post.
#[derive(JsonApiResource)]
#[jsonapi(type = "posts")]
pub struct PostResource {
    pub id: i64,
    /// The post's title.
    pub title: String,
    pub status: Status,
    pub published_at: Option<Timestamp>,
    pub author: Relationship<UserResource>,
    pub comments: Relationship<Vec<CommentResource>>,
}

impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            status: post.status,
            published_at: post.published_at,
            author: Relationship::of(&post.user),
            comments: Relationship::of(&post.comments),
        }
    }
}
```

The fields of the struct become the parts of the resource object:

- The `id` field, or the field marked `#[jsonapi(id)]`, becomes the resource's `id`, rendered as a string.
- `Relationship` fields become `relationships`.
- Every other field is an attribute.

Doc comments on the struct and its fields become descriptions in the OpenAPI document.

### Resource Types

If you leave out `type`, it's the struct's name without `Resource`, pluralised and in kebab case. For example, `BlogCategoryResource` becomes `blog-categories`. The `#[jsonapi(..)]` attribute on the struct accepts these options:

| Option | Description |
| --- | --- |
| `type = "posts"` | The resource's `type` |
| `name = "Post"` | The schema component's name, which defaults to the struct's name |
| `rename_all = "camelCase"` | Renames attributes, like `serde`'s `rename_all` |
| `links = path::to::fn` | A `fn(&Self) -> serde_json::Map<String, Value>` that returns the resource's `links` |
| `meta = path::to::fn` | A `fn(&Self) -> impl Serialize` that returns the resource's `meta` |

### Attributes

Each field may also carry a `#[jsonapi(..)]` attribute:

| Option | Description |
| --- | --- |
| `id` | Use this field as the resource's `id` |
| `rename = "..."` | Rename the attribute or relationship |
| `skip` | Leave the field out of the resource |
| `relationship` | Treat the field as a relationship |
| `attribute` | Treat the field as an attribute, such as a field named `id` |
| `allow_reserved` | Allow a [reserved name](#reserved-names) |

### Conditional Attributes

Sometimes you only want to include an attribute when a condition is met, like Laravel's `when` method. Give the field the `When` type:

```rust
/// Shown only to the author.
pub draft_notes: When<String>,
```

```rust
draft_notes: When::when(post.is_draft(), || post.notes.clone()),
```

When the condition is false, the attribute is left out of the resource entirely. `When::when_some(option)` does the same for an `Option`, like Laravel's `whenNotNull`.

### Reserved Names

JSON:API reserves `type` and `id`, so an attribute or relationship with either name is a compile error. Rename the field with `#[jsonapi(rename = "...")]`.

When clients already read an attribute with one of these names, such as in an API you're porting from PHP, you may keep it with `allow_reserved`:

```rust
/// The type of the airport.
#[jsonapi(rename = "type", allow_reserved)]
pub kind: AirportType,

#[jsonapi(attribute, allow_reserved)] // a field named `id`, as an `id` attribute
pub id: u64,
```

The attribute renders inside `attributes`, next to the resource object's own `type` and `id`, and the schema lists it. Relationships can't use the reserved names, even with `allow_reserved`.

## Relationships

A `Relationship<UserResource>` field holds one related resource, and a `Relationship<Vec<CommentResource>>` field holds many. `Relationship::of` plays the role of Laravel's `whenLoaded`: pass it a model's relation, and it converts each loaded model with the related resource's `From` implementation:

```rust
author: Relationship::of(&post.user),         // Relationship<UserResource>
comments: Relationship::of(&post.comments),   // Relationship<Vec<CommentResource>>
```

A relation that wasn't eager-loaded is left out of the resource, instead of running a query. Load the relations you need in your handler:

```rust
let posts = Post::query().with(Post::user).paginate(15).await?;
```

`Relationship::of` works with every Laravel Rust relation. `BelongsTo`, `HasOne`, `HasOneThrough`, `MorphOne`, and `MorphTo` give one resource, while `HasMany`, `HasManyThrough`, `MorphMany`, `BelongsToMany`, `MorphToMany`, and `MorphedByMany` give a `Vec`.

> [!NOTE]
> `Relationship::of` needs the crate's `database` feature.

When the related resource needs more than the model, convert it with your own closure using `of_with`:

```rust
author: Relationship::of_with(&post.user, |user| UserResource::for_viewer(user, viewer)),
```

For data that doesn't come from a relation, `Relationship::when_loaded(option)` takes an `Option` directly.

## Returning Resources

A resource is a response on its own: a JSON:API document with the resource as its primary data. Build it from a model with `make`, like Laravel's `PostResource::make($post)`:

```rust
/// Show a post
#[operation]
pub async fn show(post: Post) -> PostResource {
    PostResource::make(&post)
}
```

Responses use the `application/vnd.api+json` content type.

### Resource Collections

To return many resources, use the `collection` method. It converts each model with your `From` implementation and returns a `JsonApi` response:

```rust
/// List posts
#[operation]
pub async fn index() -> laravel::Result<JsonApi<Vec<PostResource>>> {
    let posts = Post::query().with(Post::user).get().await?;

    Ok(PostResource::collection(posts))
}
```

The `collection` method keeps the shape of what you pass it:

| Models | Resources |
| --- | --- |
| `Vec<Post>`, `&Vec<Post>`, `&[Post]` | `Vec<PostResource>` |
| `Paginator<Post>` | `Paginator<PostResource>` |
| `SimplePaginator<Post>` | `SimplePaginator<PostResource>` |
| `CursorPaginator<Post>` | `CursorPage<PostResource>` |

To take the resources back out of the response, call `into_inner`. For an iterator, map it yourself, then pass the result to `JsonApi::new`:

```rust
JsonApi::new(posts.iter().map(PostResource::from).collect::<Vec<_>>())
```

A `JsonApi` response may also hold an `Option` of a resource, which renders `"data": null` when it's `None`, or a document type of your own (see [custom documents](extending.md#custom-documents)).

### Created Resources

When a handler creates a model, it should respond with a `201` status. Wrap the model in `Created`, and `make` returns a `JsonApi<Created<PostResource>>` instead of the resource:

```rust
/// Create a post
#[operation]
pub async fn store(Valid(input): Valid<StorePost>) -> laravel::Result<JsonApi<Created<PostResource>>> {
    let post = create!(Post { ..input }).await?;

    Ok(PostResource::make(Created(&post)))
}
```

The OpenAPI document lists a `201` response for this operation. If you already have the resource, write `JsonApi::new(Created(resource))`.

### Top-Level Meta and Links

To add top-level members to a document, chain the `meta` and `link` methods onto a `JsonApi` response:

```rust
Ok(PostResource::collection(posts)
    .meta("total_views", 1024)
    .link("self", "https://example.com/api/posts"))
```

## Pagination

You may pass any of Laravel Rust's paginators to the `collection` method. The document gets the paginator's state in `meta` and `links`, and the operation is documented with the paginator's query parameter:

```rust
/// List posts
#[operation]
pub async fn index() -> laravel::Result<JsonApi<Paginator<PostResource>>> {
    let posts = Post::query().with(Post::user).paginate(15).await?;

    Ok(PostResource::collection(posts))
}
```

| Paginator | Meta | Links | Parameter |
| --- | --- | --- | --- |
| `Paginator` | `meta.page` | `first`, `last`, `prev`, `next` | `page` |
| `SimplePaginator` | `meta.page`, with `currentPage` and `perPage` | `first`, `prev`, `next` | `page` |
| `CursorPage` | `path`, `per_page`, `next_cursor`, `prev_cursor` | `prev`, `next` | `cursor` |

> [!NOTE]
> `CursorPage`, built from a `CursorPaginator`, needs the crate's `database` feature.

## Includes and Sparse Fieldsets

Every response honours the request's query string, as the JSON:API specification describes:

- `?include=author,comments.author` adds the related resources to `included`, deduplicated by type and ID, up to 3 levels deep.
- `?fields[posts]=title,author` keeps only those attributes and relationships of each `posts` resource.

An unknown `include` path is answered with a `400` JSON:API error document. To drop unknown paths instead, call `ignore_unknown_includes` on the response:

```rust
Ok(PostResource::collection(posts).ignore_unknown_includes())
```

To keep every relationship when the request asks for sparse fieldsets, call `sparse_fields_attributes_only`. To render the document for a query other than the request's, such as one the handler parsed itself, pass it with `with_query`.

## Response Format

Every response starts from a `Format`, which is plain JSON:API written by `serde_json` until you change it. When you port an API from Laravel PHP and clients compare responses byte for byte, `Format::php()` matches responses built with `timacdonald/json-api`. Set it once on the provider:

```rust
Api::new().format(Format::php())
```

`Format::php()` turns on each of these settings. You may also set them one at a time, such as `Format::new().included_last(true)` or `Format::php().sparse_fields_attributes_only(false)`:

| Setting | Description |
| --- | --- |
| `encoding(Encoding::Php)` | Encode JSON as PHP's `json_encode` does: escape `/` and non-ASCII characters, and write floats as PHP does |
| `id_before_type` | Write each resource object's `id` before its `type`, in `data` and `included` |
| `included_last` | Write `included` after `links` and `meta`, instead of right after `data` |
| `empty_links_as_array` | Write empty `links` that a document keeps, such as a `CursorPage` without cursors, as `[]` instead of `{}` |
| `sparse_fields_attributes_only` | Apply `fields[type]` to attributes only, so every relationship stays in the resource object |

A single response may override the default with `.format(Format::new())`, or turn on one setting with `.encoding(..)`, `.id_before_type()`, `.included_last()`, `.empty_links_as_array()`, or `.sparse_fields_attributes_only()`.

> [!NOTE]
> The OpenAPI document always describes `links` as an object, even with `empty_links_as_array`. Without the `Api` provider, set the default format with `laravel_jsonapi::format::set_default(..)` when your application starts.
