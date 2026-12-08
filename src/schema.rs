//! Turning Rust types into JSON Schemas.
//!
//! A type that implements [`ToSchema`] describes the JSON it serializes to, or deserializes from.
//! Derive it with `#[derive(ToSchema)]`: the derive reads the struct's fields, their doc comments,
//! their `serde` attributes, and their `#[validate(..)]` rules, so request and response schemas
//! come from the types your handlers already use.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use serde_json::Value;

use crate::openapi::Schema;

/// A type whose JSON form has a schema.
///
/// Implement it with `#[derive(ToSchema)]`. To implement it by hand, return the type's schema
/// from [`schema`](Self::schema), and use [`SchemaGenerator::subschema`] for the types inside it,
/// so named types become shared components.
///
/// ```
/// use laravel_jsonapi::{SchemaGenerator, ToSchema};
/// use laravel_jsonapi::openapi::Schema;
///
/// struct Cents(i64);
///
/// impl ToSchema for Cents {
///     fn schema(_: &mut SchemaGenerator) -> Schema {
///         Schema::integer().description("An amount in cents.")
///     }
/// }
/// ```
pub trait ToSchema {
    /// The name of the component the schema is stored under, such as `StorePost`, or `None` to
    /// write the schema inline wherever the type appears.
    fn schema_name() -> Option<Cow<'static, str>> {
        None
    }

    /// The type's schema.
    fn schema(generator: &mut SchemaGenerator) -> Schema;

    /// Whether a struct field of this type may be left out, as an `Option` or a `Sometimes` may.
    fn optional() -> bool {
        false
    }

    /// Adds the responses that submitting this type as a validated input can produce, such as the
    /// `403` of `#[validate(authorize(..))]`. The derive implements it.
    #[doc(hidden)]
    fn __describe_input(context: &mut crate::OperationContext<'_>) {
        let _ = context;
    }

    /// The fields that a [`JsonApiRequest`](crate::JsonApiRequest) reads from
    /// `data.relationships` whatever its resource, from `#[jsonapi(relationship = SomeResource)]`.
    /// The derive implements it.
    #[doc(hidden)]
    fn __relationships() -> &'static [crate::request::InputRelationship] {
        &[]
    }
}

/// Builds schemas and collects the named ones as components.
#[derive(Debug, Default, Clone)]
pub struct SchemaGenerator {
    components: IndexMap<String, Schema>,
}

impl SchemaGenerator {
    /// An empty generator.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The schema of `T`: a `$ref` to its component for a named type, or its schema inline.
    pub fn subschema<T: ToSchema + ?Sized>(&mut self) -> Schema {
        match T::schema_name() {
            Some(name) => {
                let name = name.into_owned();
                if !self.components.contains_key(&name) {
                    // A placeholder first, so a type that contains itself refers to itself instead of recursing forever.
                    self.components.insert(name.clone(), Schema::default());
                    let schema = T::schema(self);
                    self.components.insert(name.clone(), schema);
                }
                Schema::reference(&name)
            }
            None => T::schema(self),
        }
    }

    /// The schema of `T`, written out even when `T` is a named type. Its own fields still refer
    /// to components.
    pub fn inline<T: ToSchema + ?Sized>(&mut self) -> Schema {
        if let Some(name) = T::schema_name()
            && let Some(schema) = self.components.get(name.as_ref())
            && *schema != Schema::default()
        {
            return schema.clone();
        }
        T::schema(self)
    }

    /// The schema that `schema` refers to, following `$ref`s to components.
    #[must_use]
    pub fn resolve<'a>(&'a self, schema: &'a Schema) -> &'a Schema {
        let mut current = schema;
        for _ in 0..16 {
            let Some(name) = current
                .reference
                .as_deref()
                .and_then(|r| r.strip_prefix("#/components/schemas/"))
            else {
                return current;
            };
            match self.components.get(name) {
                Some(target) => current = target,
                None => return current,
            }
        }
        current
    }

    /// Stores a schema as a component and returns a reference to it.
    pub fn define(&mut self, name: impl Into<String>, schema: Schema) -> Schema {
        let name = name.into();
        let reference = Schema::reference(&name);
        self.components.insert(name, schema);
        reference
    }

    /// Whether a component with this name exists.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.components.contains_key(name)
    }

    /// The collected components.
    #[must_use]
    pub const fn components(&self) -> &IndexMap<String, Schema> {
        &self.components
    }

    /// The collected components, by value.
    #[must_use]
    pub fn into_components(self) -> IndexMap<String, Schema> {
        self.components
    }
}

macro_rules! schema_for {
    ($schema:expr => $($ty:ty),+ $(,)?) => { $(
        impl ToSchema for $ty {
            fn schema(_: &mut SchemaGenerator) -> Schema {
                $schema
            }
        }
    )+ };
}

schema_for!(Schema::boolean() => bool);
schema_for!(Schema::string() => String, str, char, std::path::PathBuf, std::path::Path);
schema_for!(Schema::integer().format("int32") => i8, i16, i32);
schema_for!(Schema::integer().format("int64") => i64, isize, i128);
schema_for!(Schema::integer().format("int32").minimum_zero() => u8, u16, u32);
schema_for!(Schema::integer().format("int64").minimum_zero() => u64, usize, u128);
schema_for!(Schema::number().format("float") => f32);
schema_for!(Schema::number().format("double") => f64);
schema_for!(Schema::any() => Value);
schema_for!(Schema::object() => serde_json::Map<String, Value>);
schema_for!(Schema::null() => ());
schema_for!(Schema::string().format("ipv4") => std::net::Ipv4Addr);
schema_for!(Schema::string().format("ipv6") => std::net::Ipv6Addr);
schema_for!(Schema::string().format("ip") => std::net::IpAddr);

// Laravel's own value types, as they serialize.
schema_for!(Schema::string().format("date-time") => laravel::time::Timestamp, laravel::time::ZonedDateTime);
schema_for!(Schema::string().format("date") => laravel::time::civil::Date);
schema_for!(Schema::string().format("time") => laravel::time::civil::Time);
schema_for!(Schema::string().format("date-time").description("A date and time without a time zone.") => laravel::time::civil::DateTime);
schema_for!(Schema::string().format("duration") => laravel::time::Span, laravel::time::SignedDuration);
schema_for!(Schema::string().format("uuid") => laravel::str::Uuid);
schema_for!(Schema::string().format("ulid") => laravel::str::Ulid);
schema_for!(Schema::string().format("decimal") => laravel::numeric::Decimal);
schema_for!(Schema { write_only: true, ..Schema::string().format("password") } => laravel::hash::Password);

trait MinimumZero {
    fn minimum_zero(self) -> Self;
}

impl MinimumZero for Schema {
    fn minimum_zero(mut self) -> Self {
        self.minimum = Some(0.into());
        self
    }
}

impl<T: ToSchema + ?Sized> ToSchema for &T {
    fn schema_name() -> Option<Cow<'static, str>> {
        T::schema_name()
    }
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        T::schema(generator)
    }
    fn optional() -> bool {
        T::optional()
    }
}

macro_rules! transparent {
    ($($ty:ident),+) => { $(
        impl<T: ToSchema + ?Sized> ToSchema for $ty<T> {
            fn schema_name() -> Option<Cow<'static, str>> {
                T::schema_name()
            }
            fn schema(generator: &mut SchemaGenerator) -> Schema {
                T::schema(generator)
            }
            fn optional() -> bool {
                T::optional()
            }
        }
    )+ };
}

transparent!(Box, Arc);

impl<T: ToSchema + ToOwned + ?Sized> ToSchema for Cow<'_, T> {
    fn schema_name() -> Option<Cow<'static, str>> {
        T::schema_name()
    }
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        T::schema(generator)
    }
}

impl<T: ToSchema> ToSchema for Option<T> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        generator.subschema::<T>().nullable()
    }
    fn optional() -> bool {
        true
    }
}

impl<T: ToSchema> ToSchema for laravel::validation::Sometimes<T> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        generator.subschema::<T>()
    }
    fn optional() -> bool {
        true
    }
}

macro_rules! list {
    ($unique:expr => $($ty:ident),+) => { $(
        impl<T: ToSchema> ToSchema for $ty<T> {
            fn schema(generator: &mut SchemaGenerator) -> Schema {
                Schema { unique_items: $unique, ..Schema::array(generator.subschema::<T>()) }
            }
        }
    )+ };
}

list!(false => Vec, VecDeque);
list!(true => BTreeSet);
use std::collections::VecDeque;

impl<T: ToSchema> ToSchema for [T] {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::array(generator.subschema::<T>())
    }
}

impl<T: ToSchema, const N: usize> ToSchema for [T; N] {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Schema {
            min_items: Some(N as u64),
            max_items: Some(N as u64),
            ..Schema::array(generator.subschema::<T>())
        }
    }
}

impl<T: ToSchema, S> ToSchema for HashSet<T, S> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Schema {
            unique_items: true,
            ..Schema::array(generator.subschema::<T>())
        }
    }
}

impl<T: ToSchema, S> ToSchema for IndexSet<T, S> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Schema {
            unique_items: true,
            ..Schema::array(generator.subschema::<T>())
        }
    }
}

impl<K, V: ToSchema, S> ToSchema for HashMap<K, V, S> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::map(generator.subschema::<V>())
    }
}

impl<K, V: ToSchema> ToSchema for BTreeMap<K, V> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::map(generator.subschema::<V>())
    }
}

impl<K, V: ToSchema, S> ToSchema for IndexMap<K, V, S> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::map(generator.subschema::<V>())
    }
}

macro_rules! tuple {
    ($($name:ident),+) => {
        impl<$($name: ToSchema),+> ToSchema for ($($name,)+) {
            fn schema(generator: &mut SchemaGenerator) -> Schema {
                let items = vec![$(generator.subschema::<$name>()),+];
                Schema {
                    min_items: Some(items.len() as u64),
                    max_items: Some(items.len() as u64),
                    prefix_items: items,
                    ..Schema::of_type("array")
                }
            }
        }
    };
}

tuple!(A);
tuple!(A, B);
tuple!(A, B, C);
tuple!(A, B, C, D);
tuple!(A, B, C, D, E);
tuple!(A, B, C, D, E, F);

/// A paginator serializes as its page of items under `data`, beside its page numbers and URLs.
impl<T: ToSchema> ToSchema for laravel::pagination::Paginator<T> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        let url = || Schema::string().format("uri");
        let link = Schema::object()
            .property("url", url().nullable(), true)
            .property("label", Schema::string(), true)
            .property("page", Schema::integer().nullable(), false)
            .property("active", Schema::boolean(), true);
        Schema::object()
            .property("current_page", Schema::integer(), true)
            .property("data", Schema::array(generator.subschema::<T>()), true)
            .property("first_page_url", url(), true)
            .property("from", Schema::integer().nullable(), true)
            .property("last_page", Schema::integer(), true)
            .property("last_page_url", url(), true)
            .property("links", Schema::array(link), true)
            .property("next_page_url", url().nullable(), true)
            .property("path", Schema::string(), true)
            .property("per_page", Schema::integer(), true)
            .property("prev_page_url", url().nullable(), true)
            .property("to", Schema::integer().nullable(), true)
            .property("total", Schema::integer(), true)
    }
}

impl<T: ToSchema> ToSchema for laravel::pagination::SimplePaginator<T> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        let url = || Schema::string().format("uri");
        Schema::object()
            .property("current_page", Schema::integer(), true)
            .property("current_page_url", url(), true)
            .property("data", Schema::array(generator.subschema::<T>()), true)
            .property("first_page_url", url(), true)
            .property("from", Schema::integer().nullable(), true)
            .property("next_page_url", url().nullable(), true)
            .property("path", Schema::string(), true)
            .property("per_page", Schema::integer(), true)
            .property("prev_page_url", url().nullable(), true)
            .property("to", Schema::integer().nullable(), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Node;

    impl ToSchema for Node {
        fn schema_name() -> Option<Cow<'static, str>> {
            Some("Node".into())
        }
        fn schema(generator: &mut SchemaGenerator) -> Schema {
            Schema::object().property("children", generator.subschema::<Vec<Node>>(), true)
        }
    }

    #[test]
    fn a_type_that_contains_itself_refers_to_its_component() {
        let mut generator = SchemaGenerator::new();
        let schema = generator.subschema::<Option<Node>>();

        assert_eq!(
            serde_json::to_value(&schema).unwrap(),
            serde_json::json!({ "anyOf": [{ "$ref": "#/components/schemas/Node" }, { "type": "null" }] })
        );
        assert_eq!(
            serde_json::to_value(&generator.components()["Node"]).unwrap(),
            serde_json::json!({
                "type": "object",
                "properties": { "children": { "type": "array", "items": { "$ref": "#/components/schemas/Node" } } },
                "required": ["children"],
            })
        );
    }

    #[test]
    fn nullable_scalars_use_a_type_list() {
        let mut generator = SchemaGenerator::new();
        assert_eq!(
            serde_json::to_value(generator.subschema::<Option<u32>>()).unwrap(),
            serde_json::json!({ "type": ["integer", "null"], "format": "int32", "minimum": 0 })
        );
    }
}
