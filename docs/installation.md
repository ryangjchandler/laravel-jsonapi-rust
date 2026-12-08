# Installation

- [Introduction](#introduction)
- [Installing the Crate](#installing-the-crate)
- [Registering the Provider](#registering-the-provider)
- [Viewing Your Documentation](#viewing-your-documentation)
- [Exporting the Document](#exporting-the-document)

## Introduction

Laravel JSON:API is a single crate that you add to an existing [Laravel Rust](https://laravel.com/rust) application. Once its provider is registered, your application serves an OpenAPI document and a documentation UI for every route under `/api`, without any further setup.

## Installing the Crate

To get started, add the crate to your application's `Cargo.toml`:

```toml
[dependencies]
laravel-jsonapi = "0.0.6"
```

If your application uses Laravel Rust's database support, you should also enable the `database` feature. It adds cursor pagination through `CursorPage` and lets `Relationship::of` read your models' relations:

```toml
[dependencies]
laravel-jsonapi = { version = "0.0.6", features = ["database"] }
```

## Registering the Provider

Next, register the `Api` provider in your application's `src/app.rs` file. The provider takes the title and version of your API, along with the security schemes your routes use:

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

The prelude imports `Api`, `SecurityScheme`, both kinds of resource and their responses, `Created`, `ToSchema`, and the `#[operation]` attribute. Every example in this documentation assumes it has been imported beside `laravel::prelude::*`.

> [!NOTE]
> Every option the provider accepts is described in the [configuration](configuration.md) documentation.

## Viewing Your Documentation

Once the provider is registered, start your application and visit `/docs/api` in your browser. You will see your API's documentation, rendered by Stoplight Elements. The OpenAPI document behind it is served at `/docs/api.json`:

| URL | Description |
| --- | --- |
| `/docs/api` | The documentation UI |
| `/docs/api.json` | The OpenAPI document |

> [!WARNING]
> By default, these routes aren't served in production. To change that, see [exposing the documentation](configuration.md#exposing-the-documentation).

## Exporting the Document

You may also write the OpenAPI document to a file using the `api:export` command, which is useful for generating API clients or checking the document into version control. The command works in every environment:

```shell
laravel api:export --path openapi.json
```

To print the document instead, pass the `--stdout` option:

```shell
laravel api:export --stdout
```

Next, learn how to [write your first resource](api-resources.md).
