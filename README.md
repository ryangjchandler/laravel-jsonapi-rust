# Laravel JSON:API for Rust

JSON:API resources and automatic OpenAPI documentation for [Laravel Rust](https://laravel.com/rust) applications.

You don't write schemas by hand. The OpenAPI 3.1 document comes from your routes, your handlers' argument and return types, your `#[validate(..)]` rules, and your doc comments.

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

This handler is documented with the `StorePost` request body, a `201` JSON:API document of `PostResource`, `401` and `422` responses, the bearer security scheme, and `include` and `fields[...]` query parameters.

## Features

- **JSON:API resources** with relationships, conditional attributes, pagination, `include`, sparse fieldsets, and validated request documents.
- **Schemas from types** with `#[derive(ToSchema)]`, which reads `serde` attributes, validation rules, and doc comments.
- **Operations from signatures**: request bodies, query and path parameters, responses, and error responses.
- **A built-in docs UI** at `/docs/api`, the document at `/docs/api.json`, and an `api:export` command.

## Quick start

```toml
[dependencies]
laravel-jsonapi = "0.0.8"
```

```rust
use laravel_jsonapi::prelude::*;

Application::configure()
    .with_providers(|providers| {
        providers.add(Api::new().title("Blog API"));
    })
```

Then open `/docs/api` in your application.

## Documentation

- [Table of contents](docs/README.md)
- [Introduction](docs/introduction.md)
- [Installation](docs/installation.md)
- [Configuration](docs/configuration.md)
- [API Resources](docs/api-resources.md)
- [Schemas](docs/schemas.md)
- [Operations](docs/operations.md)
- [JSON:API Resources](docs/jsonapi/resources.md)
- [Extending](docs/extending.md)

## Example

[`examples/blog`](examples/blog) is a small API on SQLite with users, posts, comments, token authentication, and tests:

```shell
cd examples/blog
cp .env.example .env
cargo run -- key:generate
cargo run -- migrate
cargo run -- serve          # then open http://127.0.0.1:8000/docs/api
```

## License

MIT. See [LICENSE.md](LICENSE.md).
