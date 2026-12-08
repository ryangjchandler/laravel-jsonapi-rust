# Documenting handlers

Add `#[operation]` to a handler. Each argument and the return type contribute what they know:

| Type | Adds |
| --- | --- |
| `Valid<T>`, `ValidRequest<T>`, `Json<T>` | JSON request body, `422` |
| `Valid<T>` where `T` has `#[validate(authenticated)]` / `#[validate(authorize(..))]` | `401` and the security scheme / `403` |
| `Query<T>` | query parameters from `T`'s fields, `422` |
| `Params<T>` | path parameter schemas from `T`'s fields |
| a `#[model]` / `RouteModel` argument, `Bound<T>` | the path parameter's key type, `404` |
| `Authenticated<U>` | `401`, the security scheme |
| `JsonApi<D, S>`, a `JsonApiResource` | status `S` (`200` for a resource) with the document schema, `include`, `fields[type]`, `page`, `400` |
| `Json<T>` / `Created<T>` / `NoContent` / `Redirect` / `String` | `200` / `201` / `204` / `302` / `200 text/plain` |

Other arguments, such as `Session`, `Inject<T>`, or `Request`, are ignored. Routes behind the `Authenticate` middleware also count as authenticated, and routes behind `RequireVerifiedEmail` get a `403`.

The attribute takes options:

```rust
#[operation(tag = "Writing", summary = "Create a post", operation_id = "createPost", deprecated)]
#[operation(hidden)] // leave the route out of the document
#[operation(query = PostFilters)] // document a query the handler parses itself
#[operation(authorizes)] // the handler can answer `403`, such as with `abort_unless(.., 403)`
```

Rust's own `#[deprecated]` also deprecates the operation, and its note is added to the description:

```rust
/// Show a post
#[operation]
#[deprecated(note = "Use `GET /posts/{post}` instead.")]
pub async fn legacy_show(post: Post) -> laravel::Result<PostResource> {
    // ...
}
```

Routing a deprecated handler warns as calling any deprecated function does; add `#[allow(deprecated)]` to the routes function.

`query = T` takes a type that derives `ToSchema` and lists its fields as query parameters. Use it when the handler reads the query string by hand instead of through an extractor. It can repeat, and `#[serde(rename = "filter[status]")]` names a parameter.

Without options, the first paragraph of the doc comment is the summary and the rest is the description. Without a doc comment, the summary comes from the function name: `index` becomes "List", `store` becomes "Create", and `mark_as_read` becomes "Mark as read".

Routes whose handler has no `#[operation]` are still listed, with their path parameters and a generic `200`.

## Your own extractors and responses

Implement `DescribeArgument` or `DescribeResponse`:

```rust
impl DescribeArgument for CurrentTeam {
    fn describe(context: &mut OperationContext<'_>) {
        context.operation.set_parameter(
            Parameter::new("X-Team", ParameterLocation::Header, Schema::string()).required(true),
        );
        context.error(403, "Not a member of the team");
    }
}
```

## How it works

Rust has no runtime reflection, so handlers carry `#[operation]`. It expands to a function that asks each argument type and the return type to describe itself, and registers that function with [`inventory`](https://docs.rs/inventory) under the handler's path. At generation time, each route's handler name from the route table is matched to its registered description.

Autoref specialization lets types without a description add nothing instead of failing to compile. That's why every handler can carry the attribute.

## Limitations

- A response type is read from the signature. A handler that returns `Response` or `impl IntoResponse` gets a generic `200`. Return a concrete type, or implement `DescribeResponse` for your own.
- Errors returned with `?` or `abort` aren't traced through the handler body. Add responses with `transform_operations` when you need them.
- Rules from a dynamic `rules` hook and custom rule objects aren't documented.
- Closures in route files have no path to register under, so they get only path parameters and a generic response.
- JSON:API request documents (`{"data": {"type", "attributes"}}`) aren't parsed yet. Request bodies are plain JSON, as Laravel's validation expects.
