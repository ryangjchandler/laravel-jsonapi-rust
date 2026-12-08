//! How a handler's argument and return types describe its operation.
//!
//! `#[laravel_jsonapi::operation]` calls [`DescribeArgument::describe`] for each argument type
//! and [`DescribeResponse::describe`] for the return type. A type that doesn't implement them,
//! such as `Session` or `Inject<T>`, adds nothing, so every handler can carry the attribute.
//!
//! Implement these traits for your own extractors and response types to document them too.

use std::marker::PhantomData;

use indexmap::IndexMap;

use crate::openapi::{
    MediaType, Operation, Parameter, ParameterLocation, RequestBody, Response, Schema, SecurityRequirement,
};
use crate::schema::{SchemaGenerator, ToSchema};

/// The operation being described, with the generator its schemas go into.
pub struct OperationContext<'a> {
    /// The operation.
    pub operation: &'a mut Operation,
    /// The generator that collects component schemas.
    pub generator: &'a mut SchemaGenerator,
    /// Whether some part of the handler requires an authenticated user.
    pub authenticated: bool,
    pub(crate) json_api_includes: Vec<String>,
}

impl<'a> OperationContext<'a> {
    #[doc(hidden)]
    pub fn new(operation: &'a mut Operation, generator: &'a mut SchemaGenerator) -> Self {
        Self {
            operation,
            generator,
            authenticated: false,
            json_api_includes: Vec::new(),
        }
    }

    /// Sets the JSON request body, unless the operation already has one.
    pub fn json_body(&mut self, schema: Schema) {
        if self.operation.request_body.is_none() {
            let mut content = IndexMap::new();
            content.insert("application/json".to_owned(), MediaType::new(schema));
            self.operation.request_body = Some(RequestBody {
                description: None,
                required: true,
                content,
            });
        }
    }

    /// Adds a response unless the operation already has one for the status.
    pub fn response(&mut self, status: u16, response: Response) {
        self.operation.add_response(status.to_string(), response);
    }

    /// Adds the `422` response that failed validation returns.
    pub fn validation_error(&mut self) {
        let schema = self.generator.define("ValidationError", validation_error_schema());
        self.response(
            422,
            Response::new("Validation error").with_content("application/json", schema),
        );
    }

    /// Adds an error response with Laravel's `{"message": ".."}` body.
    pub fn error(&mut self, status: u16, description: &str) {
        let schema = self.generator.define(
            "Error",
            Schema::object().property("message", Schema::string().description("What went wrong."), true),
        );
        self.response(
            status,
            Response::new(description).with_content("application/json", schema),
        );
    }

    /// Marks the operation as requiring an authenticated user, which adds a `401` response and
    /// the configured security scheme.
    pub fn requires_authentication(&mut self) {
        self.authenticated = true;
    }

    /// Adds or replaces a path parameter.
    pub fn path_parameter(&mut self, name: &str, schema: Schema) {
        self.operation
            .set_parameter(Parameter::new(name, ParameterLocation::Path, schema));
    }

    /// Adds every property of an object schema as a parameter in `location`.
    pub fn parameters_from(&mut self, schema: &Schema, location: ParameterLocation) {
        let resolved = self.generator.resolve(schema).clone();
        for (name, property) in &resolved.properties {
            let required = location == ParameterLocation::Path || resolved.required.contains(name);
            let parameter = Parameter::new(name.clone(), location, property.clone()).required(required);
            self.operation.set_parameter(parameter);
        }
    }

    /// Requires these security schemes, replacing the defaults.
    pub fn security(&mut self, requirements: Vec<SecurityRequirement>) {
        self.operation.security = Some(requirements);
    }
}

/// The `{"message", "errors"}` body of a failed validation.
fn validation_error_schema() -> Schema {
    Schema::object()
        .property(
            "message",
            Schema::string()
                .description("The first error, with a count of the rest.")
                .example("The title field is required. (and 1 more error)"),
            true,
        )
        .property(
            "errors",
            Schema::map(Schema::array(Schema::string()))
                .description("Each invalid field's messages, keyed by the field's dotted path.")
                .example(serde_json::json!({ "title": ["The title field is required."] })),
            true,
        )
}

/// A handler argument that documents part of the request, such as `Valid<T>`.
pub trait DescribeArgument {
    /// Adds what the argument reads from the request to the operation.
    fn describe(context: &mut OperationContext<'_>);
}

/// A handler return type that documents its responses, such as `Json<T>`.
pub trait DescribeResponse {
    /// Adds the responses this type returns to the operation.
    fn describe(context: &mut OperationContext<'_>);
}

impl<T: ToSchema + laravel::validation::ValidatesRequest> DescribeArgument for laravel::validation::Valid<T> {
    fn describe(context: &mut OperationContext<'_>) {
        let schema = context.generator.subschema::<T>();
        context.json_body(schema);
        T::__describe_input(context);
        context.validation_error();
    }
}

impl<T: ToSchema + laravel::validation::ValidatesRequest> DescribeArgument for laravel::validation::ValidRequest<T> {
    fn describe(context: &mut OperationContext<'_>) {
        <laravel::validation::Valid<T> as DescribeArgument>::describe(context);
    }
}

impl<T: ToSchema> DescribeArgument for laravel::http::Json<T> {
    fn describe(context: &mut OperationContext<'_>) {
        let schema = context.generator.subschema::<T>();
        context.json_body(schema);
        context.validation_error();
    }
}

impl<T: ToSchema + laravel::http::QueryInput> DescribeArgument for laravel::http::Query<T> {
    fn describe(context: &mut OperationContext<'_>) {
        // Inline: the fields become parameters, so a component would go unused.
        let schema = context.generator.inline::<T>();
        context.parameters_from(&schema, ParameterLocation::Query);
        context.validation_error();
    }
}

impl<T: ToSchema> DescribeArgument for laravel::routing::Params<T> {
    fn describe(context: &mut OperationContext<'_>) {
        let schema = context.generator.inline::<T>();
        context.parameters_from(&schema, ParameterLocation::Path);
    }
}

/// A record a hand-written [`RouteModel`](laravel::routing::RouteModel) finds.
impl<T> DescribeArgument for laravel::routing::Bound<T>
where
    T: laravel::routing::RouteModel,
    T::Key: ToSchema,
{
    fn describe(context: &mut OperationContext<'_>) {
        let schema = context.generator.subschema::<T::Key>();
        route_model(context, T::PARAMETER, schema);
    }
}

/// Gives the route model's parameter its key's schema, and adds the `404` it responds with.
fn route_model(context: &mut OperationContext<'_>, parameter: &str, schema: Schema) {
    let has_parameter = context
        .operation
        .parameters
        .iter()
        .any(|existing| existing.name == parameter);
    if has_parameter {
        context.path_parameter(parameter, schema);
    }
    context.error(404, "Not found");
}

impl<U> DescribeArgument for laravel::auth::Authenticated<U> {
    fn describe(context: &mut OperationContext<'_>) {
        context.requires_authentication();
    }
}

impl<T: ToSchema> DescribeResponse for laravel::http::Json<T> {
    fn describe(context: &mut OperationContext<'_>) {
        let schema = context.generator.subschema::<T>();
        context.response(
            200,
            Response::new("Successful response").with_content("application/json", schema),
        );
    }
}

impl<T: ToSchema> DescribeResponse for laravel::http::Created<T> {
    fn describe(context: &mut OperationContext<'_>) {
        let schema = context.generator.subschema::<T>();
        context.response(201, Response::new("Created").with_content("application/json", schema));
    }
}

impl DescribeResponse for laravel::http::NoContent {
    fn describe(context: &mut OperationContext<'_>) {
        context.response(204, Response::new("No content"));
    }
}

impl DescribeResponse for laravel::http::Redirect {
    fn describe(context: &mut OperationContext<'_>) {
        context.response(302, Response::new("Redirect"));
    }
}

impl DescribeResponse for () {
    fn describe(context: &mut OperationContext<'_>) {
        context.response(200, Response::new("Successful response"));
    }
}

macro_rules! text_response {
    ($($ty:ty),+) => { $(
        impl DescribeResponse for $ty {
            fn describe(context: &mut OperationContext<'_>) {
                context.response(200, Response::new("Successful response").with_content("text/plain", Schema::string()));
            }
        }
    )+ };
}

text_response!(String, &'static str);

impl DescribeResponse for laravel::http::Response {
    fn describe(context: &mut OperationContext<'_>) {
        fallback_response(context);
    }
}

/// `laravel::Result<T>` documents `T`'s responses.
impl<T: DescribeResponse, E> DescribeResponse for Result<T, E> {
    fn describe(context: &mut OperationContext<'_>) {
        T::describe(context);
    }
}

fn fallback_response(context: &mut OperationContext<'_>) {
    context.response(200, Response::new("Successful response"));
}

#[doc(hidden)]
pub mod probe {
    //! Autoref specialization: each level's trait applies only when its bound holds, and method
    //! resolution picks the most specific level, so types without a description fall back to
    //! adding nothing instead of failing to compile.

    use super::{DescribeArgument, DescribeResponse, OperationContext, PhantomData, fallback_response};
    use crate::openapi::Schema;
    use crate::schema::ToSchema;

    pub struct Probe<T: ?Sized>(PhantomData<fn() -> Box<T>>);

    impl<T: ?Sized> Probe<T> {
        #[must_use]
        pub const fn new() -> Self {
            Self(PhantomData)
        }
    }

    impl<T: ?Sized> Default for Probe<T> {
        fn default() -> Self {
            Self::new()
        }
    }

    pub trait ArgumentDescribed {
        fn describe_argument(&self, context: &mut OperationContext<'_>);
    }

    impl<T: DescribeArgument> ArgumentDescribed for &&&Probe<T> {
        fn describe_argument(&self, context: &mut OperationContext<'_>) {
            T::describe(context);
        }
    }

    pub trait ArgumentModelWithKey {
        fn describe_argument(&self, context: &mut OperationContext<'_>);
    }

    /// A route model, found by a key whose schema is known.
    impl<T> ArgumentModelWithKey for &&Probe<T>
    where
        T: laravel::routing::RouteModel,
        T::Key: ToSchema,
    {
        fn describe_argument(&self, context: &mut OperationContext<'_>) {
            let schema = context.generator.subschema::<T::Key>();
            super::route_model(context, T::PARAMETER, schema);
        }
    }

    pub trait ArgumentModel {
        fn describe_argument(&self, context: &mut OperationContext<'_>);
    }

    impl<T: laravel::routing::RouteModel> ArgumentModel for &Probe<T> {
        fn describe_argument(&self, context: &mut OperationContext<'_>) {
            super::route_model(context, T::PARAMETER, Schema::string());
        }
    }

    pub trait ArgumentIgnored {
        fn describe_argument(&self, context: &mut OperationContext<'_>);
    }

    impl<T: ?Sized> ArgumentIgnored for Probe<T> {
        fn describe_argument(&self, _: &mut OperationContext<'_>) {}
    }

    pub trait ResponseDescribed {
        fn describe_response(&self, context: &mut OperationContext<'_>);
    }

    impl<T: DescribeResponse> ResponseDescribed for &Probe<T> {
        fn describe_response(&self, context: &mut OperationContext<'_>) {
            T::describe(context);
        }
    }

    pub trait ResponseUnknown {
        fn describe_response(&self, context: &mut OperationContext<'_>);
    }

    impl<T: ?Sized> ResponseUnknown for Probe<T> {
        fn describe_response(&self, context: &mut OperationContext<'_>) {
            fallback_response(context);
        }
    }

    /// For return types that can't be named, such as `impl IntoResponse`.
    pub fn unknown_response(context: &mut OperationContext<'_>) {
        fallback_response(context);
    }
}

/// What `#[operation]` registers for a handler.
#[doc(hidden)]
pub struct OperationEntry {
    /// The handler's path, as `route:list` shows it.
    pub handler: &'static str,
    pub describe: fn(&mut OperationContext<'_>),
    pub summary: Option<&'static str>,
    pub description: Option<&'static str>,
    pub tags: &'static [&'static str],
    pub operation_id: Option<&'static str>,
    pub deprecated: bool,
    pub hidden: bool,
}

inventory::collect!(OperationEntry);

/// The registered description of the handler with this path.
pub(crate) fn entry(handler: &str) -> Option<&'static OperationEntry> {
    inventory::iter::<OperationEntry>
        .into_iter()
        .find(|entry| entry.handler == handler)
}
