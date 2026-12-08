//! JSON:API request documents: [`JsonApiRequest`] reads `{"data": {"type", "id", "attributes"}}`
//! and validates its attributes as [`Valid`](laravel::validation::Valid) validates a plain body.

use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexMap;
use laravel::axum::body::Body;
use laravel::axum::extract::FromRequest;
use laravel::http::IntoResponse as _;
use laravel::validation::{ValidatesRequest, ValidationError};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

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
    T: DeserializeOwned + ValidatesRequest + Send,
{
    type Rejection = laravel::http::Response;

    async fn from_request(
        request: laravel::axum::http::Request<Body>,
        state: &S,
    ) -> Result<Self, laravel::http::Response> {
        let mut request = laravel::http::Request::from_request(request, state)
            .await
            .map_err(laravel::http::IntoResponse::into_response)?;

        // The attributes become the whole input, so validation reads them as a plain body would,
        // and nothing else in the document or the query string stands in for an attribute.
        let found = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&found);
        request.transform_input(move |input| {
            if let Some(data) = input.remove("data") {
                input.clear();
                if let Some(Value::Object(attributes)) = data.get("attributes") {
                    input.extend(attributes.clone());
                }
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(data);
            }
        });
        let data = found.lock().unwrap_or_else(PoisonError::into_inner).take();
        let id = resource_identity(data.as_ref(), R::TYPE)?;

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
                        let pointer = format!("/data/attributes/{}", pointer(path));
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

/// Checks the document's `data` and returns its `id`.
fn resource_identity(data: Option<&Value>, expected: &str) -> Result<Option<String>, laravel::http::Response> {
    let error = |status: u16, title: &str, detail: String, pointer: &str| {
        json_api_response(
            status,
            &json!({
                "errors": [{
                    "status": status.to_string(),
                    "title": title,
                    "detail": detail,
                    "source": { "pointer": pointer },
                }],
            }),
        )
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
    path.split('.')
        .map(|segment| segment.replace('~', "~0").replace('/', "~1"))
        .collect::<Vec<_>>()
        .join("/")
}

impl<R: JsonApiResource, T: ToSchema + ValidatesRequest> DescribeArgument for JsonApiRequest<R, T> {
    fn describe(context: &mut OperationContext<'_>) {
        let attributes = context.generator.subschema::<T>();
        let data = Schema::object()
            .property("type", Schema::constant(R::TYPE), true)
            .property(
                "id",
                Schema::string().description("The resource's ID, for an update or a client-generated ID."),
                false,
            )
            .property("attributes", attributes, true);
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
