# Includes and Sparse Fieldsets

- [Introduction](#introduction)
- [Including Related Resources](#including-related-resources)
    - [Unknown Includes](#unknown-includes)
- [Sparse Fieldsets](#sparse-fieldsets)
    - [Keeping Relationships](#keeping-relationships)
- [Rendering for Another Query](#rendering-for-another-query)

## Introduction

JSON:API lets clients shape the document they receive with the query string: `include` asks for related resources, and `fields` asks for fewer attributes and relationships. Every JSON:API response honours both, and the OpenAPI document lists the values each operation accepts.

## Including Related Resources

`?include=author,comments.author` adds the related resources to the document's `included` member. Each related resource appears once, however many resources relate to it, and paths may be up to 3 levels deep:

```json
{
  "data": {
    "type": "posts",
    "id": "1",
    "attributes": { "title": "Hello, world" },
    "relationships": {
      "author": { "data": { "type": "users", "id": "1" } }
    }
  },
  "included": [
    { "type": "users", "id": "1", "attributes": { "name": "Taylor" } }
  ]
}
```

A relationship can only be included when it was [loaded](relationships.md#loading-relationships), so eager-load the relations a client may ask for. In the OpenAPI document, the `include` parameter lists every path the resource allows.

### Unknown Includes

An `include` path that isn't a relationship is answered with a `400` JSON:API error document. To drop unknown paths instead, call `ignore_unknown_includes` on the response:

```rust
Ok(PostResource::collection(posts).ignore_unknown_includes())
```

## Sparse Fieldsets

`?fields[posts]=title,author` keeps only those attributes and relationships of each `posts` resource, in `data` and in `included`. The OpenAPI document lists a `fields[...]` parameter for the resource's type and each type it may include.

### Keeping Relationships

Some APIs, such as those built with Laravel PHP's `timacdonald/json-api` package, apply `fields` to attributes only and keep every relationship. To do the same, call `keep_relationships_in_sparse_fields` on the response:

```rust
Ok(PostResource::collection(posts).keep_relationships_in_sparse_fields())
```

## Rendering for Another Query

A response reads `include` and `fields` from the request's query string. To render for another query, such as one the handler builds or parses itself, pass it with `with_query`:

```rust
use laravel_jsonapi::DocumentQuery;

Ok(JsonApi::new(PostResource::make(&post)).with_query(DocumentQuery::parse("include=author")))
```
