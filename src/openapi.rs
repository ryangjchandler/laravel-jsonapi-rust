//! The OpenAPI 3.1 document model.
//!
//! [`OpenApi`] is what the generator builds and what [document transformers](crate::api::Api::transform)
//! receive, so you can change any part of the generated document in Rust before it's served or
//! written to disk. Every type serializes to the JSON shape the OpenAPI specification defines.

use indexmap::IndexMap;
use serde::Serialize;
use serde_json::Value;

/// An OpenAPI document.
#[derive(Debug, Clone, Serialize)]
pub struct OpenApi {
    pub openapi: String,
    pub info: Info,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<Server>,
    pub paths: IndexMap<String, PathItem>,
    #[serde(skip_serializing_if = "Components::is_empty")]
    pub components: Components,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub security: Vec<SecurityRequirement>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Tag>,
}

impl OpenApi {
    /// An empty document with the given title and version.
    #[must_use]
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            openapi: "3.1.0".to_owned(),
            info: Info {
                title: title.into(),
                version: version.into(),
                description: None,
            },
            servers: Vec::new(),
            paths: IndexMap::new(),
            components: Components::default(),
            security: Vec::new(),
            tags: Vec::new(),
        }
    }

    /// The document as pretty-printed JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("an OpenAPI document always serializes")
    }

    /// Every operation in the document, with its path and method.
    pub fn operations_mut(&mut self) -> impl Iterator<Item = (&str, &str, &mut Operation)> {
        self.paths.iter_mut().flat_map(|(path, item)| {
            item.operations
                .iter_mut()
                .map(move |(method, op)| (path.as_str(), method.as_str(), op))
        })
    }
}

/// The API's title, version, and description.
#[derive(Debug, Clone, Serialize)]
pub struct Info {
    pub title: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A server the API is available on.
#[derive(Debug, Clone, Serialize)]
pub struct Server {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A tag that groups operations.
#[derive(Debug, Clone, Serialize)]
pub struct Tag {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// The operations of one path, keyed by lowercase HTTP method.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PathItem {
    #[serde(flatten)]
    pub operations: IndexMap<String, Operation>,
}

/// One HTTP method on one path.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_body: Option<RequestBody>,
    pub responses: IndexMap<String, Response>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security: Option<Vec<SecurityRequirement>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deprecated: bool,
}

impl Operation {
    /// Adds a parameter, replacing the one with the same name and location.
    pub fn set_parameter(&mut self, parameter: Parameter) {
        match self
            .parameters
            .iter_mut()
            .find(|existing| existing.name == parameter.name && existing.location == parameter.location)
        {
            Some(existing) => *existing = parameter,
            None => self.parameters.push(parameter),
        }
    }

    /// Adds a response unless the operation already has one for this status.
    pub fn add_response(&mut self, status: impl Into<String>, response: Response) {
        self.responses.entry(status.into()).or_insert(response);
    }
}

/// Where a parameter goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ParameterLocation {
    Path,
    Query,
    Header,
    Cookie,
}

/// A path, query, header, or cookie parameter.
#[derive(Debug, Clone, Serialize)]
pub struct Parameter {
    pub name: String,
    #[serde(rename = "in")]
    pub location: ParameterLocation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    pub schema: Schema,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deprecated: bool,
}

impl Parameter {
    /// A parameter with this name, location, and schema.
    #[must_use]
    pub fn new(name: impl Into<String>, location: ParameterLocation, schema: Schema) -> Self {
        let mut schema = schema;
        let description = schema.description.take();
        Self {
            name: name.into(),
            required: location == ParameterLocation::Path,
            location,
            description,
            schema,
            deprecated: false,
        }
    }

    /// Marks the parameter required.
    #[must_use]
    pub const fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Sets the description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// A request body.
#[derive(Debug, Clone, Serialize)]
pub struct RequestBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub required: bool,
    pub content: IndexMap<String, MediaType>,
}

/// A response.
#[derive(Debug, Clone, Serialize)]
pub struct Response {
    pub description: String,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub headers: IndexMap<String, Header>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub content: IndexMap<String, MediaType>,
}

impl Response {
    /// A response without a body.
    #[must_use]
    pub fn new(description: impl Into<String>) -> Self {
        Self {
            description: description.into(),
            headers: IndexMap::new(),
            content: IndexMap::new(),
        }
    }

    /// A response with a body of this content type.
    #[must_use]
    pub fn with_content(mut self, content_type: impl Into<String>, schema: Schema) -> Self {
        self.content.insert(content_type.into(), MediaType::new(schema));
        self
    }
}

/// A response header.
#[derive(Debug, Clone, Serialize)]
pub struct Header {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub schema: Schema,
}

/// A body of one content type.
#[derive(Debug, Clone, Serialize)]
pub struct MediaType {
    pub schema: Schema,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<Value>,
}

impl MediaType {
    /// A body with this schema.
    #[must_use]
    pub const fn new(schema: Schema) -> Self {
        Self { schema, example: None }
    }
}

/// Reusable schemas and security schemes.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Components {
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub schemas: IndexMap<String, Schema>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub security_schemes: IndexMap<String, SecurityScheme>,
}

impl Components {
    fn is_empty(&self) -> bool {
        self.schemas.is_empty() && self.security_schemes.is_empty()
    }
}

/// The schemes a request must satisfy, keyed by scheme name, with the scopes each needs.
pub type SecurityRequirement = IndexMap<String, Vec<String>>;

/// How clients authenticate.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityScheme {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bearer_format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "in", skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl SecurityScheme {
    /// An `Authorization: Bearer <token>` header.
    #[must_use]
    pub fn bearer() -> Self {
        Self {
            kind: "http".to_owned(),
            scheme: Some("bearer".to_owned()),
            bearer_format: None,
            name: None,
            location: None,
            description: None,
        }
    }

    /// An API key in the named header.
    #[must_use]
    pub fn api_key_header(header: impl Into<String>) -> Self {
        Self {
            kind: "apiKey".to_owned(),
            scheme: None,
            bearer_format: None,
            name: Some(header.into()),
            location: Some("header".to_owned()),
            description: None,
        }
    }

    /// HTTP basic authentication.
    #[must_use]
    pub fn basic() -> Self {
        Self {
            scheme: Some("basic".to_owned()),
            ..Self::bearer()
        }
    }

    /// Sets the description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// A JSON Schema (2020-12, as OpenAPI 3.1 uses it).
///
/// Build one with the constructors, such as [`Schema::string`] and [`Schema::object`], and the
/// builder methods, such as [`Schema::format`] and [`Schema::property`].
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schema {
    #[serde(rename = "$ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<SchemaType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(rename = "enum", skip_serializing_if = "Option::is_none")]
    pub enumeration: Option<Vec<Value>>,
    #[serde(rename = "const", skip_serializing_if = "Option::is_none")]
    pub constant: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Value>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub properties: IndexMap<String, Schema>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub required: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_properties: Option<Box<Schema>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<Schema>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prefix_items: Vec<Schema>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub one_of: Vec<Schema>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<Schema>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub all_of: Vec<Schema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum: Option<serde_json::Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum: Option<serde_json::Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple_of: Option<serde_json::Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_items: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_items: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unique_items: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deprecated: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub write_only: bool,
}

/// A schema's `type`: one name, or several, such as `["string", "null"]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SchemaType {
    Single(String),
    Multiple(Vec<String>),
}

impl Schema {
    /// A schema of one JSON type, such as `"string"`.
    #[must_use]
    pub fn of_type(kind: &str) -> Self {
        Self {
            kind: Some(SchemaType::Single(kind.to_owned())),
            ..Self::default()
        }
    }

    /// Any value.
    #[must_use]
    pub fn any() -> Self {
        Self::default()
    }

    /// A string.
    #[must_use]
    pub fn string() -> Self {
        Self::of_type("string")
    }

    /// An integer.
    #[must_use]
    pub fn integer() -> Self {
        Self::of_type("integer")
    }

    /// A number.
    #[must_use]
    pub fn number() -> Self {
        Self::of_type("number")
    }

    /// A boolean.
    #[must_use]
    pub fn boolean() -> Self {
        Self::of_type("boolean")
    }

    /// `null`.
    #[must_use]
    pub fn null() -> Self {
        Self::of_type("null")
    }

    /// An object without declared properties.
    #[must_use]
    pub fn object() -> Self {
        Self::of_type("object")
    }

    /// A list of `items`.
    #[must_use]
    pub fn array(items: Self) -> Self {
        Self {
            items: Some(Box::new(items)),
            ..Self::of_type("array")
        }
    }

    /// An object whose values all match `values`.
    #[must_use]
    pub fn map(values: Self) -> Self {
        Self {
            additional_properties: Some(Box::new(values)),
            ..Self::of_type("object")
        }
    }

    /// A reference to the component schema `name`.
    #[must_use]
    pub fn reference(name: &str) -> Self {
        Self {
            reference: Some(format!("#/components/schemas/{name}")),
            ..Self::default()
        }
    }

    /// One of these string values.
    #[must_use]
    pub fn string_enum<I: IntoIterator<Item = S>, S: Into<String>>(values: I) -> Self {
        Self {
            enumeration: Some(values.into_iter().map(|value| Value::String(value.into())).collect()),
            ..Self::string()
        }
    }

    /// Exactly this value.
    #[must_use]
    pub fn constant(value: impl Into<Value>) -> Self {
        let value = value.into();
        let kind = match &value {
            Value::String(_) => "string",
            Value::Number(number) if number.is_f64() => "number",
            Value::Number(_) => "integer",
            Value::Bool(_) => "boolean",
            Value::Null => "null",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        Self {
            constant: Some(value),
            ..Self::of_type(kind)
        }
    }

    /// Sets the format, such as `date-time`.
    #[must_use]
    pub fn format(mut self, format: impl Into<String>) -> Self {
        self.format = Some(format.into());
        self
    }

    /// Sets the description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds an example value.
    #[must_use]
    pub fn example(mut self, example: impl Into<Value>) -> Self {
        self.examples.push(example.into());
        self
    }

    /// Adds a property, required or not.
    #[must_use]
    pub fn property(mut self, name: impl Into<String>, schema: Self, required: bool) -> Self {
        let name = name.into();
        if required && !self.required.contains(&name) {
            self.required.push(name.clone());
        }
        self.properties.insert(name, schema);
        self
    }

    /// Whether the schema only refers to a component.
    #[must_use]
    pub fn is_reference(&self) -> bool {
        self.reference.is_some()
    }

    /// Whether the schema allows `null`.
    #[must_use]
    pub fn is_nullable(&self) -> bool {
        match &self.kind {
            Some(SchemaType::Single(kind)) => kind == "null",
            Some(SchemaType::Multiple(kinds)) => kinds.iter().any(|kind| kind == "null"),
            None => self.any_of.iter().chain(&self.one_of).any(Self::is_nullable),
        }
    }

    /// The schema, also allowing `null`.
    #[must_use]
    pub fn nullable(mut self) -> Self {
        if self.is_nullable() {
            return self;
        }
        match self.kind.take() {
            Some(SchemaType::Single(kind)) if self.reference.is_none() => {
                self.kind = Some(SchemaType::Multiple(vec![kind, "null".to_owned()]));
                if let Some(values) = &mut self.enumeration {
                    values.push(Value::Null);
                }
                self
            }
            Some(SchemaType::Multiple(mut kinds)) => {
                kinds.push("null".to_owned());
                self.kind = Some(SchemaType::Multiple(kinds));
                self
            }
            kind => {
                self.kind = kind;
                if self == Self::default() {
                    // Any value already allows null.
                    return self;
                }
                let description = self.description.take();
                Self {
                    any_of: vec![self, Self::null()],
                    description,
                    ..Self::default()
                }
            }
        }
    }
}
