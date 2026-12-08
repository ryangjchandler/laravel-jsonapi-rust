//! JSON:API request documents: [`JsonApiRequest`] reads
//! `{"data": {"type", "id", "attributes", "relationships"}}` and validates its attributes and
//! relationships as [`Valid`](laravel::validation::Valid) validates a plain body.

use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexMap;
use laravel::axum::body::Body;
use laravel::axum::extract::FromRequest;
use laravel::http::IntoResponse as _;
use laravel::validation::{ValidatesRequest, ValidationError};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::describe::{DescribeArgument, OperationContext};
use crate::jsonapi::{JsonApiResource, MEDIA_TYPE, json_api_response};
use crate::openapi::{MediaType, RequestBody, Schema};
use crate::schema::ToSchema;

/// A JSON:API request document for a resource `R`, whose `attributes` are validated as `T`.
///
/// The request's `data.type` must be `R`'s type, or the request fails with a `409 Conflict`. Then
/// `data.attributes` is validated as [`Valid<T>`](laravel::validation::Valid) validates a plain
/// JSON body, with `T`'s `authorize` and rules. Invalid attributes fail with a `422` JSON:API
/// error document whose errors point at each attribute, such as `/data/attributes/title`.
///
/// A field of `T` with the name of one of `R`'s relationships is read from `data.relationships`
/// instead: the ID of a to-one relationship, or the IDs of a to-many one. Each related resource
/// must have the relationship's type. Mark a field `#[jsonapi(relationship = UserResource)]` to
/// read a relationship that `R` doesn't have, or to choose its type; a `Vec` field is to-many.
///
/// ```no_run
/// use laravel_jsonapi::prelude::*;
/// # #[derive(JsonApiResource)]
/// # #[jsonapi(type = "posts")]
/// # pub struct PostResource { pub id: u64, pub title: String }
///
/// #[laravel::input]
/// #[derive(ToSchema)]
/// #[validate(anyone)]
/// pub struct StorePost {
///     #[validate(required, max_length(255))]
///     pub title: String,
/// }
///
/// async fn store(request: JsonApiRequest<PostResource, StorePost>) -> PostResource {
///     PostResource { id: 1, title: request.attributes.title }
/// }
/// ```
#[derive(Debug)]
pub struct JsonApiRequest<R, T> {
    /// The `data.id` the client sent, such as for an update or a client-generated ID.
    pub id: Option<String>,
    /// The validated `data.attributes`.
    pub attributes: T,
    resource: PhantomData<fn() -> R>,
}

impl<R, T> JsonApiRequest<R, T> {
    /// The validated attributes, by value.
    pub fn into_inner(self) -> T {
        self.attributes
    }
}

impl<R, T> std::ops::Deref for JsonApiRequest<R, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.attributes
    }
}

impl<R, T> std::ops::DerefMut for JsonApiRequest<R, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.attributes
    }
}

impl<S, R, T> FromRequest<S> for JsonApiRequest<R, T>
where
    S: Send + Sync,
    R: JsonApiResource,
    T: DeserializeOwned + ValidatesRequest + ToSchema + Send,
{
    type Rejection = laravel::http::Response;

    async fn from_request(
        request: laravel::axum::http::Request<Body>,
        state: &S,
    ) -> Result<Self, laravel::http::Response> {
        let mut request = laravel::http::Request::from_request(request, state)
            .await
            .map_err(laravel::http::IntoResponse::into_response)?;

        // The attributes and relationships become the whole input, so validation reads them as
        // a plain body would, and nothing else in the document or the query string stands in for
        // a field.
        let declared = relationships::<R, T>();
        let fields = declared.clone();
        let found = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&found);
        request.transform_input(move |input| {
            if let Some(data) = input.remove("data") {
                let problem = read_fields(&data, &fields, input);
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some((data, problem));
            }
        });
        let (data, problem) = found.lock().unwrap_or_else(PoisonError::into_inner).take().unzip();
        let id = resource_identity(data.as_ref(), R::TYPE)?;
        if let Some(Some(problem)) = problem {
            return Err(problem.response());
        }

        match request.validate::<T>().await {
            Ok(attributes) => Ok(Self {
                id,
                attributes,
                resource: PhantomData,
            }),
            Err(ValidationError::Invalid(invalid)) => {
                let errors: Vec<Value> = invalid
                    .errors()
                    .iter()
                    .flat_map(|(path, messages)| {
                        let pointer = field_pointer(path, &declared);
                        messages.iter().map(move |message| {
                            json!({
                                "status": "422",
                                "title": "Invalid attribute",
                                "detail": message,
                                "source": { "pointer": pointer },
                            })
                        })
                    })
                    .collect();
                Err(json_api_response(422, &json!({ "errors": errors })))
            }
            Err(ValidationError::Failed(error)) => Err(error.into_response()),
        }
    }
}

/// A field of a request's input that `JsonApiRequest` reads from `data.relationships`.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct InputRelationship {
    /// The relationship's name, which is also the input field's.
    pub name: &'static str,
    /// The type each related resource must have.
    pub kind: &'static str,
    /// Whether the relationship is to-many, which a `Vec` field is.
    pub many: bool,
}

/// The relationships a request reads: the input's own, then the resource's that the input
/// doesn't override.
fn relationships<R: JsonApiResource, T: ToSchema>() -> Vec<InputRelationship> {
    let mut list = T::__relationships().to_vec();
    for relationship in R::__relationships() {
        if !list.iter().any(|own| own.name == relationship.name) {
            list.push(*relationship);
        }
    }
    list
}

/// What's wrong with a request document, as a JSON:API error.
#[derive(Debug)]
struct Problem {
    status: u16,
    title: &'static str,
    detail: String,
    pointer: String,
}

impl Problem {
    fn invalid(detail: String, pointer: String) -> Self {
        Self {
            status: 400,
            title: "Invalid document",
            detail,
            pointer,
        }
    }

    fn response(&self) -> laravel::http::Response {
        json_api_response(
            self.status,
            &json!({
                "errors": [{
                    "status": self.status.to_string(),
                    "title": self.title,
                    "detail": self.detail,
                    "source": { "pointer": self.pointer },
                }],
            }),
        )
    }
}

/// Replaces `input` with `data`'s attributes and its declared relationships' IDs.
fn read_fields(data: &Value, declared: &[InputRelationship], input: &mut Map<String, Value>) -> Option<Problem> {
    input.clear();
    if let Some(Value::Object(attributes)) = data.get("attributes") {
        input.extend(attributes.clone());
    }
    // A relationship's field comes only from `relationships`.
    for relationship in declared {
        input.remove(relationship.name);
    }
    let Some(Value::Object(relationships)) = data.get("relationships") else {
        return None;
    };
    for relationship in declared {
        if let Some(object) = relationships.get(relationship.name) {
            match linkage(object, relationship) {
                Ok(ids) => {
                    input.insert(relationship.name.to_owned(), ids);
                }
                Err(problem) => return Some(problem),
            }
        }
    }
    None
}

/// The ID, or the IDs, that a relationship object such as `{"data": {"type", "id"}}` names.
fn linkage(object: &Value, relationship: &InputRelationship) -> Result<Value, Problem> {
    let name = relationship.name;
    let identifier = |value: &Value, pointer: String| -> Result<Value, Problem> {
        let Value::Object(identifier) = value else {
            return Err(Problem::invalid(
                format!("`{name}` must name a resource with `type` and `id`."),
                pointer,
            ));
        };
        match identifier.get("type") {
            Some(Value::String(kind)) if kind == relationship.kind => {}
            Some(Value::String(kind)) => {
                return Err(Problem {
                    status: 409,
                    title: "Conflict",
                    detail: format!("`{name}` must be `{}`, not `{kind}`.", relationship.kind),
                    pointer: format!("{pointer}/type"),
                });
            }
            _ => {
                return Err(Problem::invalid(
                    format!("`{name}` must name a resource `type`."),
                    format!("{pointer}/type"),
                ));
            }
        }
        match identifier.get("id") {
            Some(Value::String(id)) => Ok(Value::String(id.clone())),
            _ => Err(Problem::invalid(
                format!("`{name}` must name a resource `id` as a string."),
                format!("{pointer}/id"),
            )),
        }
    };
    let pointer = format!("/data/relationships/{}/data", escape(name));
    match (object.get("data"), relationship.many) {
        (Some(Value::Array(items)), true) => items
            .iter()
            .enumerate()
            .map(|(index, item)| identifier(item, format!("{pointer}/{index}")))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        (Some(Value::Null), false) => Ok(Value::Null),
        (Some(item @ Value::Object(_)), false) => identifier(item, pointer),
        (_, true) => Err(Problem::invalid(
            format!("`{name}` must have a `data` array of resources."),
            pointer,
        )),
        (_, false) => Err(Problem::invalid(
            format!("`{name}` must have a `data` resource or `null`."),
            pointer,
        )),
    }
}

/// Where a field that failed validation is in the document, such as `/data/attributes/title`,
/// or `/data/relationships/tags/data/1` for the second ID of a to-many relationship.
fn field_pointer(path: &str, declared: &[InputRelationship]) -> String {
    let (first, rest) = path
        .split_once('.')
        .map_or((path, None), |(first, rest)| (first, Some(rest)));
    match declared.iter().find(|relationship| relationship.name == first) {
        Some(relationship) => {
            let mut pointer = format!("/data/relationships/{}/data", escape(first));
            if relationship.many
                && let Some(rest) = rest
            {
                pointer = format!("{pointer}/{}", self::pointer(rest));
            }
            pointer
        }
        None => format!("/data/attributes/{}", pointer(path)),
    }
}

/// Checks the document's `data` and returns its `id`.
fn resource_identity(data: Option<&Value>, expected: &str) -> Result<Option<String>, laravel::http::Response> {
    let error = |status: u16, title: &'static str, detail: String, pointer: &str| {
        Problem {
            status,
            title,
            detail,
            pointer: pointer.to_owned(),
        }
        .response()
    };
    let Some(Value::Object(data)) = data else {
        return Err(error(
            400,
            "Invalid document",
            "The request must have a `data` object.".to_owned(),
            "/data",
        ));
    };
    match data.get("type") {
        Some(Value::String(kind)) if kind == expected => {}
        Some(Value::String(kind)) => {
            return Err(error(
                409,
                "Conflict",
                format!("The resource type `{kind}` isn't `{expected}`."),
                "/data/type",
            ));
        }
        _ => {
            return Err(error(
                400,
                "Invalid document",
                "The resource object must have a `type`.".to_owned(),
                "/data/type",
            ));
        }
    }
    match data.get("id") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) => Ok(Some(id.clone())),
        Some(_) => Err(error(
            400,
            "Invalid document",
            "The resource object's `id` must be a string.".to_owned(),
            "/data/id",
        )),
    }
}

/// A validation path, such as `tags.0`, as JSON Pointer segments, such as `tags/0`.
fn pointer(path: &str) -> String {
    path.split('.').map(escape).collect::<Vec<_>>().join("/")
}

/// Escapes a JSON Pointer segment.
fn escape(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

impl<R: JsonApiResource, T: ToSchema + ValidatesRequest> DescribeArgument for JsonApiRequest<R, T> {
    fn describe(context: &mut OperationContext<'_>) {
        // Only the relationships the input has a field for are part of the request.
        let mut attributes = context.generator.inline::<T>();
        let declared: Vec<InputRelationship> = relationships::<R, T>()
            .into_iter()
            .filter(|relationship| attributes.properties.contains_key(relationship.name))
            .collect();
        let mut data = Schema::object()
            .property("type", Schema::constant(R::TYPE), true)
            .property(
                "id",
                Schema::string().description("The resource's ID, for an update or a client-generated ID."),
                false,
            );
        if declared.is_empty() {
            data = data.property("attributes", context.generator.subschema::<T>(), true);
        } else {
            // The relationship fields move from the attributes to `relationships`.
            let mut relationships = Schema::object();
            for relationship in &declared {
                let field = attributes.properties.shift_remove(relationship.name);
                let required = attributes.required.contains(&relationship.name.to_owned());
                attributes.required.retain(|name| name != relationship.name);
                let identifier = Schema::object()
                    .property("type", Schema::constant(relationship.kind), true)
                    .property("id", Schema::string(), true);
                let linkage = if relationship.many {
                    Schema::array(identifier)
                } else {
                    identifier
                };
                let mut object = Schema::object().property("data", linkage, true);
                object.description = field.and_then(|field| field.description);
                relationships = relationships.property(relationship.name, object, required);
            }
            let required = !relationships.required.is_empty();
            data = data
                .property("attributes", attributes, true)
                .property("relationships", relationships, required);
        }
        let document = Schema::object().property("data", data, true);
        if context.operation.request_body.is_none() {
            let mut content = IndexMap::new();
            content.insert(MEDIA_TYPE.to_owned(), MediaType::new(document));
            context.operation.request_body = Some(RequestBody {
                description: None,
                required: true,
                content,
            });
        }
        T::__describe_input(context);
        context.error_document(400, "Invalid document");
        context.error_document(409, "The resource type doesn't match");
        context.error_document(422, "Validation error");
    }
}
