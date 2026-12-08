# Relationships

- [Introduction](#introduction)
- [Defining Relationships](#defining-relationships)
- [Loading Relationships](#loading-relationships)
    - [Converting Related Models](#converting-related-models)
    - [Relationships Without a Relation](#relationships-without-a-relation)
- [Including Related Resources](#including-related-resources)

## Introduction

A JSON:API resource names its related resources in `relationships`, and clients may ask for the related resources themselves with `include`. A resource's relationships are fields of the `Relationship` type, which are usually filled from your model's relations.

## Defining Relationships

A `Relationship<UserResource>` field holds one related resource, and a `Relationship<Vec<CommentResource>>` field holds many. A `Relationship<Option<UserResource>>` holds one that may be missing, which renders as `"data": null`:

```rust
#[derive(JsonApiResource)]
#[jsonapi(type = "posts")]
pub struct PostResource {
    pub id: i64,
    pub title: String,
    /// Who wrote the post.
    pub author: Relationship<UserResource>,
    pub comments: Relationship<Vec<CommentResource>>,
}
```

Each relationship renders as a resource identifier, or a list of them:

```json
"relationships": {
  "author": { "data": { "type": "users", "id": "1" } },
  "comments": { "data": [{ "type": "comments", "id": "7" }] }
}
```

The OpenAPI document describes each relationship with the related resource's type, and uses the field's doc comment as its description.

## Loading Relationships

`Relationship::of` plays the role of Laravel's `whenLoaded`. Pass it a model's relation, and it converts each loaded model with the related resource's `From` implementation:

```rust
impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            author: Relationship::of(&post.user),         // Relationship<UserResource>
            comments: Relationship::of(&post.comments),   // Relationship<Vec<CommentResource>>
        }
    }
}
```

A relation that wasn't eager-loaded is left out of the resource, instead of running a query. Load the relations you need in your handler:

```rust
let posts = Post::query().with(Post::user).paginate(15).await?;
```

`Relationship::of` works with every Laravel Rust relation. `BelongsTo`, `HasOne`, `HasOneThrough`, `MorphOne`, and `MorphTo` give one resource, while `HasMany`, `HasManyThrough`, `MorphMany`, `BelongsToMany`, `MorphToMany`, and `MorphedByMany` give a `Vec`.

> [!NOTE]
> `Relationship::of` needs the crate's `database` feature.

### Converting Related Models

When the related resource needs more than the model, convert it with your own closure using `of_with`:

```rust
author: Relationship::of_with(&post.user, |user| UserResource::for_viewer(user, viewer)),
```

### Relationships Without a Relation

For data that doesn't come from a relation, set the relationship yourself. `Relationship::loaded(resource)` always renders it, and `Relationship::when_loaded(option)` renders it when the `Option` is `Some` and leaves it out when it's `None`.

## Including Related Resources

When a request asks for a relationship with `include`, its related resources are added to the document's `included` member. See [includes and sparse fieldsets](includes-and-fields.md).

To let clients set a resource's relationships when they create or update it, see [relationships in requests](requests.md#relationships-in-requests).
