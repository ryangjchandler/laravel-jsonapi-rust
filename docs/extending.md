# Extending

- [Introduction](#introduction)
- [Custom Schemas](#custom-schemas)
- [Custom Extractors and Responses](#custom-extractors-and-responses)
- [Custom Documents](#custom-documents)

## Introduction

The crate documents Laravel Rust's own types out of the box. When your application has types of its own, such as an extractor, a response, or a value type from another crate, you may teach the crate how to document them by implementing a trait. These traits live at the crate's root, outside the prelude.

## Custom Schemas

To document a type you can't derive `ToSchema` on, implement the trait by hand:

```rust
use laravel_jsonapi::openapi::Schema;
use laravel_jsonapi::{SchemaGenerator, ToSchema};

impl ToSchema for Cents {
    fn schema(_: &mut SchemaGenerator) -> Schema {
        Schema::integer().description("An amount in cents.")
    }
}
```

## Custom Extractors and Responses

An extractor documents itself by implementing `DescribeArgument`, and a response by implementing `DescribeResponse`. Both receive the operation being documented, and may add parameters, request bodies, and responses to it:

```rust
use laravel_jsonapi::openapi::{Parameter, ParameterLocation, Schema};
use laravel_jsonapi::{DescribeArgument, OperationContext};

impl DescribeArgument for CurrentTeam {
    fn describe(context: &mut OperationContext<'_>) {
        context.operation.set_parameter(
            Parameter::new("X-Team", ParameterLocation::Header, Schema::string()).required(true),
        );
        context.error(403, "Not a member of the team");
    }
}
```

## Custom Documents

When your application paginates in its own way, implement `Document` for its page type, so a `JsonApi` response can hold it. The `top_level` method adds the `meta` and `links` at runtime, and these methods document them:

| Method | Description |
| --- | --- |
| `schema_suffix()` | Names the schema component, such as `Page` in `PostResourcePageDocument`. Give each type its own suffix. |
| `top_level_schema(generator)` | Returns a `TopLevelSchema` with the schemas of `meta` and `links`, and whether each is required |
| `describe(context)` | Adds what the document reads from the request, such as a `page` query parameter |
| `keep_empty_links()`, `keep_empty_meta()` | Keep `"links": {}` and `"meta": {}` when they're empty |

The crate's own `Paginator` and `CursorPage` documents are built with these methods, so their source is a working example. For [plain resources](api-resources.md), implement `ResourceData` in the same way.
