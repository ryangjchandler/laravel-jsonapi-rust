# Schemas from types

Derive `ToSchema` on the types your handlers read and return. The derive understands:

- **Doc comments** on the type, fields, and enum variants, which become descriptions.
- **`serde`**: `rename`, `rename_all`, `skip`, `default`, `flatten`, `transparent`, and every enum tagging style (external, `tag`, `tag` and `content`, `untagged`).
- **Optionality**: `Option<T>` is nullable and optional. `Sometimes<T>` is optional. Fields with `serde(default)` or a `#[default]` query value are optional.
- **`#[validate(..)]` rules**, mapped to JSON Schema where there is an equivalent:

| Rule | Schema |
| --- | --- |
| `required`, `filled`, `present`, `accepted` | `required` (except on `Sometimes` fields) |
| `max_length`, `min_length` | `maxLength`/`minLength`, or `maxItems`/`minItems` on lists |
| `min_items`, `max_items`, `distinct` | `minItems`, `maxItems`, `uniqueItems` |
| `min_value`, `max_value`, `multiple_of` | `minimum`, `maximum`, `multipleOf` |
| `between(a, b)` | length, item count, or value range, depending on the type |
| `email`, `url`, `uuid`, `ulid`, `ip`, `ipv4`, `ipv6`, `date`, `datetime` | `format` |
| `regex("...")`, `digits(n)`, `ascii`, `hex_color` | `pattern` |
| `one_of(...)` | `enum` |
| `password` | `format: password`, `writeOnly` |
| `each(...)` | the rules apply to each list item or map value |
| `unique`, `exists`, `confirmed`, `alpha_dash`, ... | added to the description |

Override any of this with `#[schema(...)]` on a field or type:

```rust
#[derive(ToSchema)]
#[schema(name = "NewPost")]          // component name; `inline` writes it in place
pub struct StorePost {
    #[schema(description = "Overrides the doc comment", format = "markdown", example = "# Hello")]
    pub body: String,
    #[schema(value_type = String)]   // document as another type
    pub slug: Slug,
    #[schema(skip)]
    pub internal: bool,
}
```

Schemas are built in for the standard scalars, strings, collections, maps, tuples, `serde_json::Value`, and Laravel's value types (`Timestamp`, `civil::Date`, `Uuid`, `Ulid`, `Decimal`, `Password`, and `Sometimes`). The paginators are also covered. To document a type you can't derive on, implement `ToSchema` by hand:

```rust
impl ToSchema for Cents {
    fn schema(_: &mut SchemaGenerator) -> Schema {
        Schema::integer().description("An amount in cents.")
    }
}
```

Named types become shared `components/schemas` entries referenced with `$ref`. Recursive types work.
