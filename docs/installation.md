# Installation

```toml
[dependencies]
laravel-jsonapi = "0.0.6"
```

Enable the `database` feature for `CursorPage` and `Relationship::of`, which need `laravel-rust`'s database support.

Register the provider in `src/app.rs`:

```rust
use laravel_jsonapi::prelude::*;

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

`laravel_jsonapi::prelude::*` imports `Api`, `SecurityScheme`, both kinds of resource and their responses, `ToSchema`, and `#[operation]`. The examples in these guides assume it, beside `laravel::prelude::*`.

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
