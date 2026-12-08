# JSON:API Resources

- [Introduction](#introduction)
- [Writing Resources](#writing-resources)
- [Resource Types](#resource-types)
- [Attributes](#attributes)
    - [Conditional Attributes](#conditional-attributes)
    - [Reserved Names](#reserved-names)
- [Resource Links and Meta](#resource-links-and-meta)

## Introduction

JSON:API resources follow the [JSON:API specification](https://jsonapi.org): each resource has a `type`, an `id`, `attributes`, and `relationships`, and clients may ask for related resources with `include` and for fewer fields with `fields`. They are the Rust counterpart of Laravel's `JsonApiResource` class.

If your API answers with plain JSON, use [API resources](../api-resources.md) instead.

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
- `Relationship` fields become `relationships`, which the [relationships](relationships.md) documentation describes.
- Every other field is an attribute.

Doc comments on the struct and its fields become descriptions in the OpenAPI document. To return a resource from a handler, see [responses](responses.md).

## Resource Types

If you leave out `type`, it's the struct's name without `Resource`, pluralised and in kebab case. For example, `BlogCategoryResource` becomes `blog-categories`. The `#[jsonapi(..)]` attribute on the struct accepts these options:

| Option | Description |
| --- | --- |
| `type = "posts"` | The resource's `type` |
| `name = "Post"` | The schema component's name, which defaults to the struct's name |
| `rename_all = "camelCase"` | Renames attributes, like `serde`'s `rename_all` |
| `links = path::to::fn` | The resource's [links](#resource-links-and-meta) |
| `meta = path::to::fn` | The resource's [meta](#resource-links-and-meta) |

## Attributes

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

When the condition is false, the attribute is left out of the resource entirely. `when_some(option)` does the same for an `Option`, like Laravel's `whenNotNull`. Both functions are in the prelude. In the OpenAPI document, a `When` attribute is optional.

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

## Resource Links and Meta

A resource object may have its own `links` and `meta`. Name a function for each on the struct. The `links` function returns a map of link names to URLs, and the `meta` function returns anything that serializes:

```rust
#[derive(JsonApiResource)]
#[jsonapi(type = "posts", links = PostResource::links)]
pub struct PostResource {
    pub id: i64,
    pub title: String,
}

impl PostResource {
    fn links(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut links = serde_json::Map::new();
        links.insert("self".into(), laravel::url::to(&format!("/api/posts/{}", self.id)).into());
        links
    }
}
```

The OpenAPI document describes `links` as a map of URLs and `meta` as an object. For the document's own top-level `meta` and `links`, see [top-level meta and links](responses.md#top-level-meta-and-links).
