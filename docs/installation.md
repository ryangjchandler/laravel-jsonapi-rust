# Installation

```toml
[dependencies]
laravel-jsonapi = "0.0.5"
```

Enable the `database` feature for `CursorPage` and `Relationship::of`, which need `laravel-rust`'s database support.

Register the provider in `src/app.rs`:

```rust
use laravel_jsonapi::Api;
use laravel_jsonapi::openapi::SecurityScheme;

Application::configure()
    .with_providers(|providers| {
        providers.add(
            Api::new()
                .title("Blog API")
                .version("1.0.0")
                .security("token", SecurityScheme::bearer()),
        );
    })
```

Then open:

| URL | What |
| --- | --- |
| `/docs/api` | The documentation UI (Stoplight Elements by default) |
| `/docs/api.json` | The OpenAPI document |

To write the document to a file, for CI or client generation, use:

```shell
laravel api:export --path openapi.json
laravel api:export --stdout
```

Next, [describe your resources](resources.md) and [document your handlers](operations.md).
