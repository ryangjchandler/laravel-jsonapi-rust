# Operations

- [Introduction](#introduction)
- [Documenting Handlers](#documenting-handlers)
- [Requests](#requests)
- [Responses](#responses)
- [Authentication and Authorization](#authentication-and-authorization)
- [Summaries and Descriptions](#summaries-and-descriptions)
- [Operation Options](#operation-options)
    - [Deprecating Operations](#deprecating-operations)
    - [Documenting Query Strings](#documenting-query-strings)
- [Limitations](#limitations)

## Introduction

Each route in your API becomes an operation in the OpenAPI document. The crate documents an operation from its handler's signature: each argument says what it reads from the request, and the return type says what the handler responds with.

## Documenting Handlers

To document a handler, add the `#[operation]` attribute:

```rust
/// Create a post
///
/// The authenticated user becomes the post's author.
#[operation]
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StorePost>,
) -> laravel::Result<JsonApi<Created<PostResource>>> {
    // ...
}
```

This handler is documented with the `StorePost` request body, a `201` response with the `PostResource` document, `401` and `422` responses, and the security scheme.

Routes whose handler has no `#[operation]` attribute are still listed, with their path parameters and a generic `200` response.

> [!NOTE]
> Rust has no runtime reflection, so the attribute is how a handler's types reach the document. It registers a description of the handler under its path, which is matched to the route table when the document is generated. Types that don't describe themselves add nothing, so the attribute is safe on every handler.

## Requests

Each argument adds what it reads from the request:

| Argument | Documents |
| --- | --- |
| `Valid<T>`, `ValidRequest<T>`, `Json<T>` | A JSON request body from `T`, and a `422` response |
| `Query<T>` | Query parameters from `T`'s fields, and a `422` response |
| `Params<T>` | Path parameter schemas from `T`'s fields |
| A `#[model]` or `RouteModel` argument, `Bound<T>` | The path parameter's key type, and a `404` response |

Other arguments, such as `Session`, `Inject<T>`, or `Request`, add nothing.

## Responses

The return type adds the success response, with its schema. A `laravel::Result<T>` is documented as `T`:

| Return Type | Documents |
| --- | --- |
| A `JsonApiResource`, `JsonApi<D>` | `200` with the document's schema, the `include` and `fields[type]` query parameters, and a `400` response |
| `JsonApi<Created<D>>` | The same, with a `201` status |
| A `JsonResource`, `ResourceResponse<D>` | `200` with the body's schema |
| `ResourceResponse<Created<D>>` | The same, with a `201` status |
| A paginated response | The `page` or `cursor` query parameter |
| `Json<T>`, `Created<T>` | `200` or `201` with `T`'s schema |
| `NoContent` | `204` |
| `Redirect` | `302` |
| `String` | `200` with `text/plain` |

## Authentication and Authorization

The crate documents a `401` response and your [security scheme](configuration.md#security-schemes) for every route that requires authentication:

- a route behind the `Authenticate` middleware
- a handler with an `Authenticated<User>` argument
- a handler with a `Valid<T>` argument, where `T` has `#[validate(authenticated)]`

It documents a `403` response for every route that can refuse an authenticated user:

- a route behind the `RequireVerifiedEmail` middleware
- a handler with a `Valid<T>` argument, where `T` has `#[validate(authorize(..))]`
- a handler with `#[operation(authorizes)]`, for one that checks itself, such as with `abort_unless(.., 403)`

## Summaries and Descriptions

The first paragraph of a handler's doc comment becomes the operation's summary, and the rest becomes its description. Without a doc comment, the summary comes from the function's name: `index` becomes "List", `store` becomes "Create", and `mark_as_read` becomes "Mark as read".

## Operation Options

The `#[operation]` attribute accepts options for anything the signature can't say:

```rust
#[operation(tag = "Writing", summary = "Create a post", operation_id = "createPost")]
#[operation(hidden)]               // leave the route out of the document
#[operation(deprecated)]           // mark the operation as deprecated
#[operation(query = PostFilters)]  // document a query the handler parses itself
#[operation(authorizes)]           // the handler can answer `403`
```

### Deprecating Operations

Rust's own `#[deprecated]` attribute also deprecates the operation, and its note is added to the description:

```rust
/// Show a post
#[operation]
#[deprecated(note = "Use `GET /posts/{post}` instead.")]
pub async fn legacy_show(post: Post) -> laravel::Result<PostResource> {
    // ...
}
```

> [!WARNING]
> Routing a deprecated handler warns, as calling any deprecated function does. Add `#[allow(deprecated)]` to your routes function.

### Documenting Query Strings

When a handler reads the query string by hand instead of through an extractor, the `query` option documents it. It takes a type that derives `ToSchema` and lists its fields as query parameters:

```rust
#[derive(ToSchema)]
pub struct PostFilters {
    /// Only posts with this status.
    #[serde(rename = "filter[status]")]
    pub status: Option<Status>,
}
```

The option may be repeated, and `#[serde(rename = "...")]` names a parameter.

## Limitations

- A response type is read from the signature. A handler that returns `Response` or `impl IntoResponse` gets a generic `200`. Return a concrete type, or [describe your own response](extending.md#custom-extractors-and-responses).
- Errors returned with `?` or `abort` aren't traced through the handler's body. Add their responses with [`transform_operations`](configuration.md#customizing-the-document).
- Closures in route files have no path to register under, so they get only their path parameters and a generic response.
- JSON:API request documents (`{"data": {"type", "attributes"}}`) aren't parsed yet. Request bodies are plain JSON, as Laravel's validation expects.
