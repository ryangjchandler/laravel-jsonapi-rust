# Configuration

- [Introduction](#introduction)
- [Document Information](#document-information)
- [Choosing Routes](#choosing-routes)
- [Servers and Security](#servers-and-security)
    - [Security Schemes](#security-schemes)
    - [Tags](#tags)
- [The Documentation UI](#the-documentation-ui)
    - [Exposing the Documentation](#exposing-the-documentation)
    - [Search Engines and Crawlers](#search-engines-and-crawlers)
- [Customizing the Document](#customizing-the-document)
- [Multiple API Documents](#multiple-api-documents)
- [Generating the Document in Rust](#generating-the-document-in-rust)

## Introduction

Everything is configured on the `Api` provider that you register in your application's `src/app.rs` file. Each option is a method that returns the provider, so you may chain as many as you need:

```rust
providers.add(
    Api::new()
        .title("Blog API")
        .version("2.0.0")
        .security("token", SecurityScheme::bearer())
        .ui(Ui::Scalar),
);
```

## Document Information

The `title`, `version`, and `description` methods fill in the document's `info` section. The title defaults to your application's name followed by "API", and the version defaults to `1.0.0`. The description may contain Markdown:

```rust
Api::new()
    .title("Blog API")
    .version("2.0.0")
    .description("Read and write the posts on our blog.")
```

## Choosing Routes

By default, every route under `/api` is documented, and each path in the document is relative to it. You may document a different prefix using the `api_path` method:

```rust
Api::new().api_path("/api/v1")
```

For finer control, the `routes` method accepts a closure that decides which routes to document:

```rust
Api::new().routes(|route| route.uri.starts_with("/api") && !route.uri.contains("internal"))
```

## Servers and Security

The `server` method adds a server, with its URL and a description, that the documentation UI sends requests to:

```rust
Api::new().server("https://api.example.com", "Production")
```

### Security Schemes

The `security` method registers a security scheme. Routes that require authentication, such as those behind the `Authenticate` middleware or with an `Authenticated<User>` argument, are documented with it:

```rust
Api::new().security("token", SecurityScheme::bearer())
```

Besides `bearer`, you may use `SecurityScheme::api_key_header("X-Api-Key")` or `SecurityScheme::basic()`. To require the scheme on every operation, call `secure_all`:

```rust
Api::new()
    .security("token", SecurityScheme::bearer())
    .secure_all()
```

### Tags

Operations are grouped by tag. To give a tag a description, use the `tag` method:

```rust
Api::new().tag("Posts", "Reading and writing posts.")
```

## The Documentation UI

The documentation UI is served at `/docs/api`, and the OpenAPI document at `/docs/api.json`. You may change either path:

```rust
Api::new()
    .ui_path("/docs")
    .json_path("/openapi.json")
```

The UI is rendered by [Stoplight Elements](https://stoplight.io/open-source/elements) unless you choose another. Each one is loaded from a CDN, so there's nothing else to install:

```rust
Api::new().ui(Ui::Scalar) // Ui::Stoplight (default), Ui::Scalar, or Ui::SwaggerUi
```

To protect the documentation routes, wrap them in middleware:

```rust
Api::new().middleware(RequireBasicAuth)
```

### Exposing the Documentation

By default, the documentation routes are served in every environment except production. You may change this using the `expose` method:

```rust
Api::new().expose(Exposure::Always) // Exposure::NonProduction (default), Always, or Never
```

> [!NOTE]
> The `api:export` command works in every environment, whatever you choose here.

To serve the document from your own route instead, use `Exposure::Never` and return `Api::new().generate_for(...)` from a handler you register yourself.

### Search Engines and Crawlers

The documentation UI is built in the browser, so the page also contains a summary of the document in plain HTML: the title and description, then each tag with its operations, their full URLs, summaries, descriptions, and parameters. The page hides the summary while the UI loads, and shows it again if the UI's script fails to load. Search engines and crawlers that don't run JavaScript, such as GPTBot and ClaudeBot, read the summary.

The page's `<meta name="description">` is your API's description as plain text, cut to about 160 characters, and a `<link rel="alternate" type="application/json">` points to the OpenAPI document. When the documentation is served from more than one host, set a canonical URL:

```rust
Api::new().canonical_url("https://example.com/docs")
```

## Customizing the Document

When the generated document isn't quite what you need, you may change it before it's served. The `transform_operations` method receives each route and its operation:

```rust
Api::new().transform_operations(|route, operation| {
    if route.uri.contains("/admin/") {
        operation.tags = vec!["Admin".into()];
    }
})
```

The `transform` method receives the whole document:

```rust
Api::new().transform(|document| {
    document.info.description = Some("Generated by laravel-jsonapi".into());
})
```

The provider also sets the response [format](resources.md#response-format) with `format`, and turns off [wrapping](api-resources.md#data-wrapping) for plain resources with `without_wrapping`. Both apply to the whole application.

## Multiple API Documents

To document more than one API, such as `/api/v1` and `/api/v2`, or a public and an internal API, register `Apis` instead of `Api`:

```rust
use laravel_jsonapi::prelude::*;

providers.add(
    Apis::new()
        .with(Api::new().title("Blog API"))
        .with(Api::named("admin").title("Admin API").api_path("/api/admin")),
);
```

Each document has its own options, routes, and documentation UI:

| Document | UI | OpenAPI Document | Export |
| --- | --- | --- | --- |
| `Api::new()` | `/docs/api` | `/docs/api.json` | `laravel api:export` |
| `Api::named("admin")` | `/docs/api/admin` | `/docs/api/admin.json` | `laravel api:export --api admin` |

Running `api:export` without the `--api` option writes the first document. You may change a document's paths with `ui_path` and `json_path`.

A document leaves out the routes of another document whose API path is nested under its own. In the example above, the routes under `/api/admin` are only in the admin document, even though they're also under `/api`. A document with a `routes` filter documents exactly the routes its filter accepts.

> [!WARNING]
> The response `format` applies to the whole application, so set it on one document only.

## Generating the Document in Rust

You may also generate the document in Rust. For example, a test can guard your API's contract by comparing the document with a committed copy:

```rust
#[laravel::test]
async fn the_api_contract_is_stable(app: Application) {
    let document = Api::new().generate_for(app.routes(), app.config());

    assert_eq!(document.to_json(), include_str!("../openapi.json").trim_end());
}
```
