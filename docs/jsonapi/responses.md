# Responses

- [Introduction](#introduction)
- [Returning a Resource](#returning-a-resource)
- [Resource Collections](#resource-collections)
- [Created Resources](#created-resources)
- [Top-Level Meta and Links](#top-level-meta-and-links)
- [The JsonApi Response](#the-jsonapi-response)

## Introduction

A handler answers with a JSON:API document: the resource, or a list of resources, as the document's primary `data`, along with any `included` resources, `meta`, and `links`. Responses use the `application/vnd.api+json` content type, and the OpenAPI document describes each one from the handler's return type.

## Returning a Resource

A resource is a response on its own. Build it from a model with `make`, like Laravel's `PostResource::make($post)`:

```rust
/// Show a post
#[operation]
pub async fn show(post: Post) -> PostResource {
    PostResource::make(&post)
}
```

`make` converts the model with your `From<&Post>` implementation, so `PostResource::from(&post)` works too.

## Resource Collections

To return many resources, use the `collection` method. It converts each model and returns a `JsonApi` response:

```rust
/// List posts
#[operation]
pub async fn index() -> laravel::Result<JsonApi<Vec<PostResource>>> {
    let posts = Post::query().with(Post::user).get().await?;

    Ok(PostResource::collection(posts))
}
```

The `collection` method keeps the shape of what you pass it, so a paginator stays a paginator. See [pagination](pagination.md).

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

## Created Resources

When a handler creates a model, it should respond with a `201` status. Wrap the model in `Created`, and `make` returns a `JsonApi<Created<PostResource>>` instead of the resource:

```rust
/// Create a post
#[operation]
pub async fn store(request: JsonApiRequest<PostResource, StorePost>) -> laravel::Result<JsonApi<Created<PostResource>>> {
    let post = create!(Post { ..request.into_inner() }).await?;

    Ok(PostResource::make(Created(&post)))
}
```

The OpenAPI document lists a `201` response for this operation. If you already have the resource, write `JsonApi::new(Created(resource))`. To read the document the client sends, see [requests](requests.md).

## Top-Level Meta and Links

To add top-level members to a document, chain the `meta` and `link` methods onto a `JsonApi` response:

```rust
Ok(PostResource::collection(posts)
    .meta("total_views", 1024)
    .link("self", "https://example.com/api/posts"))
```

## The JsonApi Response

`make(Created(..))` and `collection` return a `JsonApi<D>`, which you may also build yourself with `JsonApi::new(data)`. Its primary data `D` may be:

| Data | `data` |
| --- | --- |
| A resource | The resource object |
| `Option` of a resource | The resource object, or `null` |
| `Vec` of resources | A list of resource objects |
| A paginator of resources | A list, with the page in `meta` and `links` |
| `Created<D>` | The same as `D`, with a `201` status |

For a page type your application builds itself, see [custom documents](../extending.md#custom-documents).
