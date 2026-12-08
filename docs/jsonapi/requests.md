# Requests

- [Introduction](#introduction)
- [Reading Request Documents](#reading-request-documents)
- [Errors](#errors)
- [Relationships in Requests](#relationships-in-requests)
    - [Relationships Not on the Resource](#relationships-not-on-the-resource)
    - [Relationship Errors](#relationship-errors)

## Introduction

JSON:API clients send a document when they create or update a resource, with the attributes inside `data`:

```json
{
  "data": {
    "type": "posts",
    "attributes": { "title": "Hello, world", "body": "..." }
  }
}
```

## Reading Request Documents

To read a request document, take a `JsonApiRequest` argument instead of `Valid`. Its first type is the resource, and its second is the input the attributes are validated as:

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

## Errors

When the request is invalid, the response is a JSON:API error document:

| Problem | Status | Pointer |
| --- | --- | --- |
| No `data` object, no `type`, or an `id` that isn't a string | `400` | `/data`, `/data/type`, or `/data/id` |
| A `type` other than the resource's | `409` | `/data/type` |
| An attribute that fails validation | `422` | The attribute, such as `/data/attributes/title` |

The OpenAPI document describes the request body as a JSON:API document of the resource's type, with the input's schema as its attributes, and lists each of these error responses.

## Relationships in Requests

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

### Relationships Not on the Resource

To read a relationship the resource doesn't have, such as one that only exists while creating it, mark the field with the resource it relates to. A `Vec` field is to-many:

```rust
/// Who should review the comment.
#[jsonapi(relationship = UserResource)]
pub reviewer: Option<i64>,
```

### Relationship Errors

A related resource of another type is a `409` that points at it, such as `/data/relationships/tags/data/1/type`. Malformed linkage is a `400`, and an ID that fails validation is a `422` that points at the relationship, such as `/data/relationships/post/data`. The OpenAPI document lists these fields under `relationships`, with each related type, instead of under `attributes`.
