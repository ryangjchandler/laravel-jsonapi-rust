# Schemas

- [Introduction](#introduction)
- [Deriving Schemas](#deriving-schemas)
    - [Doc Comments](#doc-comments)
    - [Serde Attributes](#serde-attributes)
    - [Optional Fields](#optional-fields)
- [Validation Rules](#validation-rules)
- [Customizing Schemas](#customizing-schemas)
- [Built-In Types](#built-in-types)

## Introduction

Every request body, query string, and response in the OpenAPI document has a JSON Schema. You never write these by hand: they come from the Rust types your handlers read and return, through the `ToSchema` trait.

Resources implement `ToSchema` through their derives. For your other types, such as the input a handler validates, derive it yourself.

## Deriving Schemas

Derive `ToSchema` on the types your handlers read, such as the input a `Valid<T>` argument validates:

```rust
/// A new blog post.
#[laravel::input(fills = Post)]
#[derive(ToSchema)]
pub struct StorePost {
    /// The post's title.
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required)]
    pub body: String,
    pub status: Status,
}
```

Named types become shared entries under `components/schemas`, referenced with `$ref`. Recursive types work too.

### Doc Comments

Doc comments on the type, its fields, and its enum variants become descriptions.

### Serde Attributes

The derive reads the same `serde` attributes that shape your JSON, so the schema always matches it: `rename`, `rename_all`, `skip`, `default`, `flatten`, `transparent`, and every enum tagging style (external, `tag`, `tag` with `content`, and `untagged`).

### Optional Fields

`Option<T>` fields are nullable and optional, and `Sometimes<T>` fields are optional. Fields with `#[serde(default)]`, or a `#[default]` query value, are optional too.

## Validation Rules

Your `#[validate(..)]` rules become JSON Schema keywords where there's an equivalent. Rules without one are added to the field's description, so clients can still read them:

| Rule | Schema |
| --- | --- |
| `required`, `filled`, `present`, `accepted` | `required` (except on `Sometimes` fields) |
| `max_length`, `min_length` | `maxLength` and `minLength`, or `maxItems` and `minItems` on lists |
| `min_items`, `max_items`, `distinct` | `minItems`, `maxItems`, `uniqueItems` |
| `min_value`, `max_value`, `multiple_of` | `minimum`, `maximum`, `multipleOf` |
| `between(a, b)` | A length, item count, or value range, depending on the type |
| `email`, `url`, `uuid`, `ulid`, `ip`, `ipv4`, `ipv6`, `date`, `datetime` | `format` |
| `regex("...")`, `digits(n)`, `ascii`, `hex_color` | `pattern` |
| `one_of(...)` | `enum` |
| `password` | `format: password` and `writeOnly` |
| `each(...)` | The rules apply to each list item or map value |
| `unique`, `exists`, `confirmed`, `alpha_dash`, ... | Added to the description |

> [!NOTE]
> Rules from a dynamic `rules` hook and custom rule objects aren't documented.

## Customizing Schemas

You may override any part of a schema with the `#[schema(..)]` attribute, on a field or on the type itself:

```rust
#[derive(ToSchema)]
#[schema(name = "NewPost")]          // the component's name; `inline` writes it in place
pub struct StorePost {
    #[schema(description = "Overrides the doc comment", format = "markdown", example = "# Hello")]
    pub body: String,
    #[schema(value_type = String)]   // document the field as another type
    pub slug: Slug,
    #[schema(skip)]
    pub internal: bool,
}
```

## Built-In Types

Schemas are built in for the standard scalars, strings, collections, maps, tuples, `serde_json::Value`, the paginators, and Laravel Rust's value types: `Timestamp`, `civil::Date`, `Uuid`, `Ulid`, `Decimal`, `Password`, and `Sometimes`.

To document a type you can't derive on, [implement `ToSchema` by hand](extending.md#custom-schemas).
