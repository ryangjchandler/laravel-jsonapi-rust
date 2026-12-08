//! Plain API resources, the Rust counterpart of Laravel's `JsonResource`: a struct that derives
//! [`JsonResource`](macro@crate::JsonResource) renders as `{"data": {...}}`, and a collection of
//! them as `{"data": [...]}`, with Laravel's `links` and `meta` for a paginator.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::describe::{DescribeResponse, OperationContext};
use crate::encoding::Encoding;
use crate::openapi::{Parameter, ParameterLocation, Response, Schema};
use crate::schema::{SchemaGenerator, ToSchema};

/// A plain API resource. Derive it with [`#[derive(JsonResource)]`](macro@crate::JsonResource).
pub trait JsonResource: Serialize + ToSchema + Send {
    /// The key the resource is wrapped in, from `#[resource(wrap = "..")]` or
    /// `#[resource(wrap = None)]`. `None` follows [`without_wrapping`]. The derive implements it.
    #[doc(hidden)]
    fn __wrap() -> Option<Option<&'static str>> {
        None
    }
}

static WITHOUT_WRAPPING: AtomicBool = AtomicBool::new(false);

/// Stops wrapping every resource in `data`, like Laravel's `JsonResource::withoutWrapping()`.
/// Call it once when the application starts, or use [`Api::without_wrapping`](crate::Api::without_wrapping).
///
/// A response that has more than its data, such as a paginator's `links` and `meta` or keys added
/// with [`ResourceResponse::additional`], is still wrapped in `data`, as Laravel does. A resource's
/// own `#[resource(wrap = "..")]` takes precedence.
pub fn without_wrapping() {
    WITHOUT_WRAPPING.store(true, Ordering::Relaxed);
}

/// The key a resource is wrapped in, or `None` when it isn't wrapped.
fn wrapper<R: JsonResource>() -> Option<&'static str> {
    R::__wrap().unwrap_or_else(|| (!WITHOUT_WRAPPING.load(Ordering::Relaxed)).then_some("data"))
}

/// What a [`ResourceResponse`] can hold: one resource, or a `Vec` or paginator of them.
pub trait ResourceData: Send {
    /// The resource the data holds.
    type Resource: JsonResource;

    /// The data: the resource, or an array of them.
    fn data(&self) -> Value;

    /// The data's schema.
    fn data_schema(generator: &mut SchemaGenerator) -> Schema;

    /// Keys beside the data, such as a paginator's `links` and `meta`.
    fn extra(&self) -> Map<String, Value> {
        Map::new()
    }

    /// The schemas of the keys [`extra`](Self::extra) adds.
    fn extra_schema(generator: &mut SchemaGenerator) -> Vec<(&'static str, Schema)> {
        let _ = generator;
        Vec::new()
    }

    /// What the body's schema component is called after the resource's, such as `Page`.
    fn schema_suffix() -> &'static str {
        ""
    }

    /// Adds what the data reads from the request, such as the `page` parameter.
    fn describe(context: &mut OperationContext<'_>) {
        let _ = context;
    }

    /// The response status. [`Created`](laravel::http::Created) makes it `201`.
    const STATUS: u16 = 200;
}

/// The data `D` with status `201 Created`, as `ResourceResponse<Created<PostResource>>`.
impl<D: ResourceData> ResourceData for laravel::http::Created<D> {
    type Resource = D::Resource;
    const STATUS: u16 = 201;

    fn data(&self) -> Value {
        self.0.data()
    }

    fn data_schema(generator: &mut SchemaGenerator) -> Schema {
        D::data_schema(generator)
    }

    fn extra(&self) -> Map<String, Value> {
        self.0.extra()
    }

    fn extra_schema(generator: &mut SchemaGenerator) -> Vec<(&'static str, Schema)> {
        D::extra_schema(generator)
    }

    fn schema_suffix() -> &'static str {
        D::schema_suffix()
    }

    fn describe(context: &mut OperationContext<'_>) {
        D::describe(context);
    }
}

impl<R: JsonResource> ResourceData for R {
    type Resource = R;

    fn data(&self) -> Value {
        crate::__private::to_value(self)
    }

    fn data_schema(generator: &mut SchemaGenerator) -> Schema {
        generator.subschema::<R>()
    }
}

impl<R: JsonResource> ResourceData for Vec<R> {
    type Resource = R;

    fn data(&self) -> Value {
        crate::__private::to_value(self)
    }

    fn data_schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::array(generator.subschema::<R>())
    }

    fn schema_suffix() -> &'static str {
        "Collection"
    }
}

/// Splits a serialized paginator into its items and Laravel's resource collection `links`, from
/// its `*_page_url` fields, and `meta`, the rest, as Laravel's `PaginatedResourceResponse` does.
fn paginated(page: Value) -> (Value, Map<String, Value>) {
    let Value::Object(mut page) = page else {
        return (Value::Array(Vec::new()), Map::new());
    };
    let data = page.remove("data").unwrap_or(Value::Array(Vec::new()));
    let mut links = Map::new();
    for (name, field) in [
        ("first", "first_page_url"),
        ("last", "last_page_url"),
        ("prev", "prev_page_url"),
        ("next", "next_page_url"),
    ] {
        links.insert(name.to_owned(), page.remove(field).unwrap_or(Value::Null));
    }
    let mut extra = Map::new();
    extra.insert("links".to_owned(), Value::Object(links));
    extra.insert("meta".to_owned(), Value::Object(page));
    (data, extra)
}

fn links_schema(has_first: bool) -> Schema {
    let url = || Schema::string().format("uri");
    Schema::object()
        .property("first", if has_first { url() } else { url().nullable() }, true)
        .property("last", url().nullable(), true)
        .property("prev", url().nullable(), true)
        .property("next", url().nullable(), true)
}

fn page_parameter(context: &mut OperationContext<'_>) {
    context.operation.set_parameter(
        Parameter::new("page", ParameterLocation::Query, Schema::integer().example(1))
            .description("The page number, starting at 1."),
    );
}

impl<R: JsonResource> ResourceData for laravel::pagination::Paginator<R> {
    type Resource = R;

    fn data(&self) -> Value {
        crate::__private::to_value(self.items())
    }

    fn data_schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::array(generator.subschema::<R>())
    }

    fn extra(&self) -> Map<String, Value> {
        paginated(crate::__private::to_value(self)).1
    }

    fn extra_schema(_: &mut SchemaGenerator) -> Vec<(&'static str, Schema)> {
        let link = Schema::object()
            .property("url", Schema::string().format("uri").nullable(), true)
            .property("label", Schema::string(), true)
            .property("page", Schema::integer().nullable(), false)
            .property("active", Schema::boolean(), true);
        let meta = Schema::object()
            .property("current_page", Schema::integer(), true)
            .property("from", Schema::integer().nullable(), true)
            .property("last_page", Schema::integer(), true)
            .property("links", Schema::array(link), true)
            .property("path", Schema::string(), true)
            .property("per_page", Schema::integer(), true)
            .property("to", Schema::integer().nullable(), true)
            .property("total", Schema::integer(), true);
        vec![("links", links_schema(true)), ("meta", meta)]
    }

    fn schema_suffix() -> &'static str {
        "Page"
    }

    fn describe(context: &mut OperationContext<'_>) {
        page_parameter(context);
    }
}

impl<R: JsonResource> ResourceData for laravel::pagination::SimplePaginator<R> {
    type Resource = R;

    fn data(&self) -> Value {
        crate::__private::to_value(self.items())
    }

    fn data_schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::array(generator.subschema::<R>())
    }

    fn extra(&self) -> Map<String, Value> {
        paginated(crate::__private::to_value(self)).1
    }

    fn extra_schema(_: &mut SchemaGenerator) -> Vec<(&'static str, Schema)> {
        let meta = Schema::object()
            .property("current_page", Schema::integer(), true)
            .property("current_page_url", Schema::string().format("uri"), true)
            .property("from", Schema::integer().nullable(), true)
            .property("path", Schema::string(), true)
            .property("per_page", Schema::integer(), true)
            .property("to", Schema::integer().nullable(), true);
        vec![("links", links_schema(true)), ("meta", meta)]
    }

    fn schema_suffix() -> &'static str {
        "SimplePage"
    }

    fn describe(context: &mut OperationContext<'_>) {
        page_parameter(context);
    }
}

#[cfg(feature = "database")]
impl<R: JsonResource> ResourceData for crate::CursorPage<R> {
    type Resource = R;

    fn data(&self) -> Value {
        crate::__private::to_value(self.items())
    }

    fn data_schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::array(generator.subschema::<R>())
    }

    fn extra(&self) -> Map<String, Value> {
        let mut links = Map::new();
        for name in ["first", "last", "prev", "next"] {
            links.insert(name.to_owned(), self.links().get(name).cloned().unwrap_or(Value::Null));
        }
        let mut extra = Map::new();
        extra.insert("links".to_owned(), Value::Object(links));
        extra.insert("meta".to_owned(), Value::Object(self.meta().clone()));
        extra
    }

    fn extra_schema(_: &mut SchemaGenerator) -> Vec<(&'static str, Schema)> {
        let meta = Schema::object()
            .property("path", Schema::string(), true)
            .property("per_page", Schema::integer(), true)
            .property("next_cursor", Schema::string().nullable(), true)
            .property("prev_cursor", Schema::string().nullable(), true);
        vec![("links", links_schema(false)), ("meta", meta)]
    }

    fn schema_suffix() -> &'static str {
        "CursorPage"
    }

    fn describe(context: &mut OperationContext<'_>) {
        context.operation.set_parameter(
            Parameter::new("cursor", ParameterLocation::Query, Schema::string())
                .description("The cursor of the page to fetch, from `meta.next_cursor` or `meta.prev_cursor`."),
        );
    }
}

/// A response of one resource, or a `Vec` or paginator of them, wrapped in `data` as Laravel
/// wraps a `JsonResource`. Its status is `200`, or `201` for data wrapped in
/// [`Created`](laravel::http::Created).
///
/// A resource is a response on its own, so a handler can return `PostResource`. Use
/// `ResourceResponse` for another status or to add top-level keys:
///
/// ```
/// use laravel::http::Created;
/// use laravel_jsonapi::{JsonResource, ResourceResponse};
///
/// #[derive(JsonResource)]
/// pub struct PostResource {
///     pub id: u64,
///     pub title: String,
/// }
///
/// async fn store() -> ResourceResponse<Created<PostResource>> {
///     ResourceResponse::new(Created(PostResource { id: 1, title: "Hello".into() }))
///         .additional("message", "The post was created.")
/// }
/// ```
#[derive(Debug, Clone)]
pub struct ResourceResponse<D> {
    data: D,
    additional: Map<String, Value>,
    encoding: Option<Encoding>,
}

impl<D> ResourceResponse<D> {
    /// A `200` response, or `201` for data wrapped in [`Created`](laravel::http::Created).
    pub fn new(data: D) -> Self {
        Self {
            data,
            additional: Map::new(),
            encoding: None,
        }
    }
}

impl<D> ResourceResponse<D> {
    /// Adds a top-level key beside `data`, like Laravel's `additional`. A key the body already
    /// has, such as `meta`, is merged into when both are objects and replaced otherwise.
    #[must_use]
    pub fn additional(mut self, key: impl Into<String>, value: impl Serialize) -> Self {
        self.additional.insert(key.into(), crate::__private::to_value(&value));
        self
    }

    /// How the JSON is written. Defaults to the encoding of the [`Format`](crate::Format) that
    /// [`Api::format`](crate::Api::format) sets.
    #[must_use]
    pub const fn encoding(mut self, encoding: Encoding) -> Self {
        self.encoding = Some(encoding);
        self
    }

    /// The data the response holds.
    pub fn into_inner(self) -> D {
        self.data
    }
}

impl<D: ResourceData> ResourceResponse<D> {
    /// The response body: the data wrapped in the resource's key, then the paginator's keys and
    /// the `additional` ones. Data that isn't wrapped is the whole body, unless there are other
    /// keys, which wrap it in `data` anyway, as Laravel does.
    pub fn body(&self) -> Value {
        let extra = self.data.extra();
        let key = match wrapper::<D::Resource>() {
            Some(key) => key,
            None if extra.is_empty() && self.additional.is_empty() => return self.data.data(),
            None => "data",
        };
        let mut body = Map::new();
        body.insert(key.to_owned(), self.data.data());
        body.extend(extra);
        for (key, value) in &self.additional {
            match (body.get_mut(key), value) {
                (Some(Value::Object(existing)), Value::Object(extra)) => {
                    existing.extend(extra.iter().map(|(key, value)| (key.clone(), value.clone())));
                }
                _ => {
                    body.insert(key.clone(), value.clone());
                }
            }
        }
        Value::Object(body)
    }
}

impl<D: ResourceData> laravel::http::IntoResponse for ResourceResponse<D> {
    fn into_response(self) -> laravel::http::Response {
        let status = laravel::http::StatusCode::from_u16(D::STATUS).unwrap_or(laravel::http::StatusCode::OK);
        let encoding = self.encoding.unwrap_or_else(|| crate::format::default().encoding);
        let body = crate::encoding::to_vec(&self.body(), encoding);
        (
            status,
            [(laravel::http::header::CONTENT_TYPE, "application/json")],
            body,
        )
            .into_response()
    }
}

impl<D: ResourceData> DescribeResponse for ResourceResponse<D> {
    fn describe(context: &mut OperationContext<'_>) {
        let resource = D::Resource::schema_name().unwrap_or(Cow::Borrowed("Resource"));
        let name = format!("{resource}{}Response", D::schema_suffix());
        let extra = D::extra_schema(context.generator);
        let key = wrapper::<D::Resource>().or_else(|| (!extra.is_empty()).then_some("data"));
        let schema = match key {
            // An unwrapped body is the data itself, so it needs no component of its own.
            None => D::data_schema(context.generator),
            Some(_) if context.generator.has(&name) => Schema::reference(&name),
            Some(key) => {
                let mut schema = Schema::object().property(key, D::data_schema(context.generator), true);
                for (name, extra) in extra {
                    schema = schema.property(name, extra, true);
                }
                context.generator.define(name, schema)
            }
        };
        let description = match D::STATUS {
            201 => "Created",
            _ => "Successful response",
        };
        context.response(
            D::STATUS,
            Response::new(description).with_content("application/json", schema),
        );
        D::describe(context);
    }
}
