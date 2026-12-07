//! What the `ToSchema` derive does with each `#[validate(..)]` rule.
//!
//! The derive calls one function per rule it understands, with the field's schema. Rules that
//! depend on the type, such as `between`, look at the schema's type to decide whether they limit
//! a length, a count, or a value. Rules without a schema equivalent, such as `unique`, are left
//! out.

use serde_json::{Number, Value};

use crate::openapi::{Schema, SchemaType};

/// The part of `schema` that rules apply to: the non-null branch of a nullable `anyOf`.
fn target(schema: &mut Schema) -> &mut Schema {
    if schema.kind.is_none()
        && schema.reference.is_none()
        && let Some(index) = schema.any_of.iter().position(|branch| !branch.is_nullable())
    {
        return &mut schema.any_of[index];
    }
    schema
}

fn kind_of(schema: &Schema) -> Option<&str> {
    match schema.kind.as_ref()? {
        SchemaType::Single(kind) => Some(kind),
        SchemaType::Multiple(kinds) => kinds.iter().map(String::as_str).find(|kind| *kind != "null"),
    }
}

fn number(value: f64) -> Option<Number> {
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        #[expect(clippy::cast_possible_truncation, reason = "checked to be a whole number in range")]
        Some(Number::from(value as i64))
    } else {
        Number::from_f64(value)
    }
}

/// `max_length(n)`.
pub fn max_length(schema: &mut Schema, max: u64) {
    let schema = target(schema);
    match kind_of(schema) {
        Some("array") => schema.max_items = Some(max),
        _ => schema.max_length = Some(max),
    }
}

/// `min_length(n)`.
pub fn min_length(schema: &mut Schema, min: u64) {
    let schema = target(schema);
    match kind_of(schema) {
        Some("array") => schema.min_items = Some(min),
        _ => schema.min_length = Some(min),
    }
}

/// `min_items(n)`.
pub fn min_items(schema: &mut Schema, min: u64) {
    target(schema).min_items = Some(min);
}

/// `max_items(n)`.
pub fn max_items(schema: &mut Schema, max: u64) {
    target(schema).max_items = Some(max);
}

/// `min_value(n)`.
pub fn min_value(schema: &mut Schema, min: f64) {
    target(schema).minimum = number(min);
}

/// `max_value(n)`.
pub fn max_value(schema: &mut Schema, max: f64) {
    target(schema).maximum = number(max);
}

/// `multiple_of(n)`.
pub fn multiple_of(schema: &mut Schema, by: f64) {
    target(schema).multiple_of = number(by);
}

/// `between(min, max)`: a length for text, a count for lists, and a value for numbers.
pub fn between(schema: &mut Schema, min: f64, max: f64) {
    let schema = target(schema);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "lengths are small whole numbers"
    )]
    match kind_of(schema) {
        Some("string") => {
            schema.min_length = Some(min as u64);
            schema.max_length = Some(max as u64);
        }
        Some("array") => {
            schema.min_items = Some(min as u64);
            schema.max_items = Some(max as u64);
        }
        _ => {
            schema.minimum = number(min);
            schema.maximum = number(max);
        }
    }
}

/// A rule that only sets the format, such as `email`.
pub fn format(schema: &mut Schema, format: &str) {
    target(schema).format = Some(format.to_owned());
}

/// A rule that only sets a pattern, such as `regex("^[a-z]+$")`.
pub fn pattern(schema: &mut Schema, pattern: &str) {
    target(schema).pattern = Some(pattern.to_owned());
}

/// `digits(n)`.
pub fn digits(schema: &mut Schema, count: u64) {
    pattern(schema, &format!("^[0-9]{{{count}}}$"));
}

/// `one_of(..)`.
pub fn one_of(schema: &mut Schema, values: &[&str]) {
    let nullable = schema.is_nullable();
    let schema = target(schema);
    let mut values: Vec<Value> = values.iter().map(|value| Value::String((*value).to_owned())).collect();
    if nullable && schema.kind.is_some() {
        values.push(Value::Null);
    }
    schema.enumeration = Some(values);
}

/// `distinct`.
pub fn distinct(schema: &mut Schema) {
    target(schema).unique_items = true;
}

/// `password(..)`: a write-only password, at least `min` characters long when given.
pub fn password(schema: &mut Schema, min: Option<u64>) {
    let schema = target(schema);
    schema.format = Some("password".to_owned());
    schema.write_only = true;
    if let Some(min) = min {
        schema.min_length = Some(min);
    }
}

/// `accepted`: one of the values Laravel accepts as "yes".
pub fn accepted(schema: &mut Schema) {
    describe(schema, "Must be accepted (`yes`, `on`, `1`, or `true`).");
}

/// A rule that only explains itself, such as `exists`.
pub fn describe(schema: &mut Schema, text: &str) {
    let schema = target(schema);
    schema.description = Some(match schema.description.take() {
        Some(existing) if !existing.is_empty() => format!("{existing}\n\n{text}"),
        _ => text.to_owned(),
    });
}

/// `each(..)`: the rules in the closure apply to every item of a list or map.
pub fn each(schema: &mut Schema, apply: impl FnOnce(&mut Schema)) {
    let schema = target(schema);
    if let Some(items) = schema.items.as_deref_mut() {
        apply(items);
    } else if let Some(values) = schema.additional_properties.as_deref_mut() {
        apply(values);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn between_limits_whatever_the_type_measures() {
        let mut text = Schema::string().nullable();
        between(&mut text, 2.0, 5.0);
        let mut list = Schema::array(Schema::string());
        between(&mut list, 1.0, 3.0);
        let mut amount = Schema::number();
        between(&mut amount, 0.5, 10.0);

        assert_eq!(
            serde_json::to_value([text, list, amount]).unwrap(),
            json!([
                { "type": ["string", "null"], "minLength": 2, "maxLength": 5 },
                { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 3 },
                { "type": "number", "minimum": 0.5, "maximum": 10 },
            ])
        );
    }

    #[test]
    fn one_of_keeps_null_for_a_nullable_field() {
        let mut schema = Schema::string().nullable();
        one_of(&mut schema, &["draft", "published"]);
        assert_eq!(
            serde_json::to_value(schema).unwrap(),
            json!({ "type": ["string", "null"], "enum": ["draft", "published", null] })
        );
    }
}
