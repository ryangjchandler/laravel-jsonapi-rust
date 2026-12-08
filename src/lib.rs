//! # Laravel JSON:API
//!
//! JSON:API resources and automatic OpenAPI documentation for
//! [Laravel Rust](https://laravel.com/rust) applications.
//!
//! - Describe resources with `#[derive(JsonApiResource)]` and return them in a [`JsonApi`]
//!   response, which renders a JSON:API document and honours `include` and `fields[type]`.
//! - Add `#[derive(ToSchema)]` to your input and response types, and `#[operation]` to your
//!   handlers. The handler's argument and return types document its request and responses.
//! - Add the [`Api`] provider to serve the document at `/docs/api.json` and a UI at `/docs/api`.
//!
//! See the README for a guide.

mod api;
mod command;
pub mod describe;
pub mod jsonapi;
pub mod openapi;
pub mod request;
pub mod resource;
#[doc(hidden)]
pub mod rules;
pub mod schema;
mod ui;

pub use crate::api::{Api, Apis, Exposure, Ui, document, schema_of, ui};
pub use crate::describe::{DescribeArgument, DescribeResponse, OperationContext};
#[cfg(feature = "database")]
pub use crate::jsonapi::{CursorPage, ModelRelation};
pub use crate::jsonapi::{
    Document, DocumentKind, DocumentQuery, IntoResource, IntoResources, InvalidInclude, JsonApi, JsonApiResource,
    Primary, Related, Relationship, RelationshipData, Resource, TopLevelSchema, UnknownIncludes, When, when, when_some,
};
pub use crate::request::JsonApiRequest;
pub use crate::resource::{JsonResource, ResourceData, ResourceResponse};
pub use crate::schema::{SchemaGenerator, ToSchema};

/// Derives [`ToSchema`] from a struct's or enum's fields, doc comments, `serde` attributes, and
/// `#[validate(..)]` rules.
pub use laravel_jsonapi_macros::ToSchema;

/// Derives a JSON:API resource: [`Resource`] and [`JsonApiResource`].
///
/// `type` and `id` are reserved by JSON:API, so an attribute with either name doesn't compile
/// unless it opts in with `allow_reserved`:
///
/// ```compile_fail
/// # use laravel_jsonapi::JsonApiResource;
/// #[derive(JsonApiResource)]
/// struct AirportResource {
///     id: u64,
///     #[jsonapi(rename = "type")]
///     kind: String,
/// }
/// ```
///
/// ```
/// # use laravel_jsonapi::JsonApiResource;
/// #[derive(JsonApiResource)]
/// struct AirportResource {
///     id: u64,
///     #[jsonapi(rename = "type", allow_reserved)]
///     kind: String,
/// }
/// ```
///
/// A relationship can't use them, even with `allow_reserved`:
///
/// ```compile_fail
/// # use laravel_jsonapi::{JsonApiResource, Relationship};
/// # #[derive(JsonApiResource)] struct UserResource { id: u64 }
/// #[derive(JsonApiResource)]
/// struct AirportResource {
///     id: u64,
///     #[jsonapi(rename = "type", allow_reserved)]
///     owner: Relationship<UserResource>,
/// }
/// ```
pub use laravel_jsonapi_macros::JsonApiResource;

/// Derives a plain API resource, like Laravel's `JsonResource`: [`JsonResource`], `Serialize`,
/// and [`ToSchema`]. The resource responds as `{"data": {...}}`, leaves out [`When`] fields that
/// are missing, and reads `serde` and `#[schema(..)]` attributes as `ToSchema` does.
///
/// `#[resource(wrap = "user")]` wraps it in another key, and `#[resource(wrap = None)]` doesn't
/// wrap it, like Laravel's `$wrap`:
///
/// ```
/// use laravel_jsonapi::JsonResource;
///
/// #[derive(JsonResource)]
/// #[resource(wrap = None)]
/// pub struct HealthResource {
///     pub ok: bool,
/// }
/// ```
pub use laravel_jsonapi_macros::JsonResource;

/// Documents a handler from its argument and return types, and its doc comment.
pub use laravel_jsonapi_macros::operation;

/// The types and macros most applications use, to import with one line beside
/// `laravel::prelude::*`:
///
/// ```
/// use laravel_jsonapi::prelude::*;
/// ```
///
/// It has the [`Api`] provider and its options, both kinds of resource and their responses,
/// [`ToSchema`], and [`#[operation]`](macro@operation). The traits and types for describing your
/// own extractors and documents stay at the crate root.
pub mod prelude {
    #[cfg(feature = "database")]
    pub use crate::CursorPage;
    pub use crate::openapi::SecurityScheme;
    pub use crate::{
        Api, Apis, Exposure, JsonApi, JsonApiRequest, JsonApiResource, JsonResource, Relationship, ResourceResponse,
        ToSchema, Ui, When, operation, when, when_some,
    };
    /// The marker for `PostResource::make(Created(&post))`, which responds with 201.
    pub use laravel::http::Created;
}

#[doc(hidden)]
pub mod __private {
    pub use crate::describe::OperationEntry;
    pub use crate::describe::probe;
    pub use crate::jsonapi::{CreatedResponse, RelationshipField};
    pub use crate::request::InputRelationship;
    pub use crate::rules;
    pub use inventory;
    pub use laravel::http::{IntoResponse, Response};
    pub use serde;
    pub use serde_json;

    use serde_json::{Map, Value};

    /// Documents an error a handler's body returns with `abort`, described by its message or the
    /// status's reason phrase, such as `Not Found`.
    pub fn aborts(context: &mut crate::OperationContext<'_>, status: u16, message: Option<&str>) {
        let reason = laravel::http::StatusCode::from_u16(status)
            .ok()
            .and_then(|status| status.canonical_reason());
        context.error(status, message.or(reason).unwrap_or("Error"));
    }

    /// Serializes an attribute, or `Null` when it can't be.
    pub fn to_value<T: serde::Serialize + ?Sized>(value: &T) -> Value {
        serde_json::to_value(value).unwrap_or(Value::Null)
    }

    /// Inserts an attribute when it's present.
    pub fn insert_when<T: serde::Serialize>(map: &mut Map<String, Value>, name: &str, value: &crate::When<T>) {
        if let Some(value) = value.as_present() {
            map.insert(name.to_owned(), to_value(value));
        }
    }
}
