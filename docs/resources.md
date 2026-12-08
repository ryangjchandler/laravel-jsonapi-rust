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
- [Request Documents](#request-documents)
    - [Relationships in Requests](#relationships-in-requests)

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
draft_notes: when(post.is_draft(), || post.notes.clone()),
```

When the condition is false, the attribute is left out of the resource entirely. `when_some(option)` does the same for an `Option`, like Laravel's `whenNotNull`. Both functions are in the prelude.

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

Some APIs, such as those built with Laravel PHP's `timacdonald/json-api` package, apply `fields` to attributes only and keep every relationship. To do the same, call `keep_relationships_in_sparse_fields` on the response:

```rust
Ok(PostResource::collection(posts).keep_relationships_in_sparse_fields())
```

To render the document for a query other than the request's, such as one the handler parsed itself, pass it with `with_query`.

## Request Documents

JSON:API clients send a document when they create or update a resource, with the attributes inside `data`:

```json
{
  "data": {
    "type": "posts",
    "attributes": { "title": "Hello, world", "body": "..." }
  }
}
```

To read one, take a `JsonApiRequest` argument instead of `Valid`. Its first type is the resource, and its second is the input the attributes are validated as:

```rust
/// Create a post
#[operation]
pub async fn store(
    Authenticated(user): Authenticated<User>,
    request: JsonApiRequest<PostResource, StorePost>,
) -> laravel::Result<JsonApi<Created<PostResource>>> {
    let input = request.into_inner();
    let post = create!(Post { user: &user, ..input }).await?;

    Ok(PostResource::make(Created(&post)))
}
```

The attributes are validated exactly as `Valid<StorePost>` validates a plain JSON body, with the input's `authorize` check and `#[validate(..)]` rules. Only `data.attributes` is read, so a key elsewhere in the document or in the query string can't stand in for an attribute. A `JsonApiRequest` dereferences to the input, and its `id` field holds the `data.id` the client sent, if any.

When the request is invalid, the response is a JSON:API error document:

| Problem | Status | Pointer |
| --- | --- | --- |
| No `data` object, no `type`, or an `id` that isn't a string | `400` | `/data`, `/data/type`, or `/data/id` |
| A `type` other than the resource's | `409` | `/data/type` |
| An attribute that fails validation | `422` | The attribute, such as `/data/attributes/title` |

The OpenAPI document describes the request body as a JSON:API document of the resource's type, with the input's schema as its attributes, and lists each of these error responses.

### Relationships in Requests

A client sets a resource's relationships in `data.relationships`, by naming the related resources:

```json
{
  "data": {
    "type": "comments",
    "attributes": { "body": "Nice post!" },
    "relationships": {
      "post": { "data": { "type": "posts", "id": "1" } },
      "tags": { "data": [{ "type": "tags", "id": "3" }, { "type": "tags", "id": "4" }] }
    }
  }
}
```

Relationships are read automatically. When the input has a field with the name of one of the resource's relationships, the field receives the related resource's ID, or a `Vec` of IDs for a to-many relationship. Given these relationships on `CommentResource`:

```rust
#[derive(JsonApiResource)]
pub struct CommentResource {
    pub id: i64,
    pub body: String,
    pub post: Relationship<PostResource>,
    pub tags: Relationship<Vec<TagResource>>,
}
```

A `JsonApiRequest<CommentResource, StoreComment>` reads `post` and `tags` from `data.relationships`, and checks that each related resource is a `posts` or `tags` resource:

```rust
#[laravel::input]
#[derive(ToSchema)]
#[validate(authenticated)]
pub struct StoreComment {
    #[validate(required)]
    pub body: String,
    /// The post the comment is on.
    #[validate(required, exists("posts", "id"))]
    pub post: i64,
    #[serde(default)]
    pub tags: Vec<i64>,
}
```

JSON:API IDs are strings, and they're decoded into the field's type, so `"1"` fills an `i64`. The field's rules then run as they do for any other field, so `exists` checks the related record. A relationship's field is read only from `relationships`, never from `attributes`. When the field's Rust name differs from the relationship's, name it with `#[serde(rename = "post")]`.

To read a relationship the resource doesn't have, such as one that only exists while creating it, mark the field with the resource it relates to. A `Vec` field is to-many:

```rust
/// Who should review the comment.
#[jsonapi(relationship = UserResource)]
pub reviewer: Option<i64>,
```

A related resource of another type is a `409` that points at it, such as `/data/relationships/tags/data/1/type`. Malformed linkage is a `400`, and an ID that fails validation is a `422` that points at the relationship, such as `/data/relationships/post/data`. The OpenAPI document lists these fields under `relationships`, with each related type, instead of under `attributes`.
