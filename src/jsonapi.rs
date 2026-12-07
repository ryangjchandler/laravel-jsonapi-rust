//! JSON:API resources and responses.
//!
//! A resource is a struct that derives [`JsonApiResource`](macro@crate::JsonApiResource): one
//! field is its `id`, relationship fields hold [`Relationship`]s to other resources, and every
//! other field is an attribute. Return resources from handlers in a [`JsonApi`] response, which
//! renders a [JSON:API document](https://jsonapi.org/format/#document-structure) and honours the
//! request's `include` and `fields[type]` query parameters.

use std::collections::HashMap;

use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::describe::{DescribeResponse, OperationContext};
use crate::openapi::{Parameter, ParameterLocation, Response, Schema};
use crate::schema::{SchemaGenerator, ToSchema};

/// The media type of JSON:API documents.
pub const MEDIA_TYPE: &str = "application/vnd.api+json";

/// How deep `include` paths may go, such as `comments.author.posts`.
pub const MAX_INCLUDE_DEPTH: usize = 3;

/// A resource object, as rendering reads it. `#[derive(JsonApiResource)]` implements it.
pub trait Resource: Send + Sync {
    /// The resource's `type`, such as `posts`.
    fn resource_type(&self) -> &'static str;

    /// The resource's `id`.
    fn resource_id(&self) -> String;

    /// The resource's attributes, without the ones a conditional field left out.
    fn resource_attributes(&self) -> Map<String, Value>;

    /// The resource's relationships, by name.
    fn resource_relationships(&self) -> Vec<(&'static str, &dyn Related)>;

    /// The resource's `links`, such as `self`.
    fn resource_links(&self) -> Option<Map<String, Value>> {
        None
    }

    /// The resource's `meta`.
    fn resource_meta(&self) -> Option<Value> {
        None
    }
}

/// A resource type with a schema. `#[derive(JsonApiResource)]` implements it.
pub trait JsonApiResource: Resource + Sized {
    /// The resource's `type`, such as `posts`.
    const TYPE: &'static str;

    /// The schema of the resource object.
    fn object_schema(generator: &mut SchemaGenerator) -> Schema;

    /// The component the resource object's schema is stored under.
    fn schema_name() -> &'static str;

    /// The relationship paths a request may include, up to `depth` levels deep.
    fn include_paths(depth: usize) -> Vec<String>;

    /// Adds the schema of each resource type reachable through relationships to `out`.
    fn collect_related(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>);

    /// The attribute names, for documenting sparse fieldsets.
    fn field_names() -> Vec<&'static str>;

    /// Converts each item into this resource, like Laravel's `PostResource::collection($posts)`.
    fn collection<M>(items: impl IntoIterator<Item = M>) -> Vec<Self>
    where
        Self: From<M>,
    {
        items.into_iter().map(Self::from).collect()
    }

    /// The reference to the resource object's component, defining it on first use.
    fn reference(generator: &mut SchemaGenerator) -> Schema {
        if !generator.has(Self::schema_name()) {
            generator.define(Self::schema_name(), Schema::default());
            let schema = Self::object_schema(generator);
            generator.define(Self::schema_name(), schema);
        }
        Schema::reference(Self::schema_name())
    }
}

/// A relationship as rendering reads it: its linkage, and the resources it holds.
pub trait Related: Send + Sync {
    /// The relationship's `data`, or `None` when the relationship isn't loaded.
    fn linkage(&self) -> Option<Value>;

    /// The related resources, for `included`.
    fn resources(&self) -> Vec<&dyn Resource>;
}

/// What a relationship may hold: one resource, an optional resource, or a list of resources.
pub trait RelationshipData: Send + Sync {
    /// The resource identifier object, or list of them.
    fn linkage(&self) -> Value;

    /// The related resources.
    fn resources(&self) -> Vec<&dyn Resource>;

    /// The schema of the relationship's `data`.
    fn data_schema(generator: &mut SchemaGenerator) -> Schema
    where
        Self: Sized;

    /// The include paths below this relationship.
    fn nested_include_paths(depth: usize) -> Vec<String>
    where
        Self: Sized;

    /// Adds the related resource type's schema, and the ones reachable from it, to `out`.
    fn collect_nested(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>)
    where
        Self: Sized;
}

fn identifier(resource: &dyn Resource) -> Value {
    json!({ "type": resource.resource_type(), "id": resource.resource_id() })
}

fn identifier_schema<R: JsonApiResource>() -> Schema {
    Schema::object()
        .property("type", Schema::constant(R::TYPE), true)
        .property("id", Schema::string(), true)
}

fn collect<R: JsonApiResource>(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>) {
    if !seen.contains(&R::TYPE) {
        seen.push(R::TYPE);
        out.push(R::reference(generator));
        <R as JsonApiResource>::collect_related(generator, seen, out);
    }
}

impl<R: JsonApiResource> RelationshipData for R {
    fn linkage(&self) -> Value {
        identifier(self)
    }
    fn resources(&self) -> Vec<&dyn Resource> {
        vec![self]
    }
    fn data_schema(_: &mut SchemaGenerator) -> Schema {
        identifier_schema::<R>()
    }
    fn nested_include_paths(depth: usize) -> Vec<String> {
        <R as JsonApiResource>::include_paths(depth)
    }
    fn collect_nested(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>) {
        collect::<R>(generator, seen, out);
    }
}

impl<R: JsonApiResource> RelationshipData for Option<R> {
    fn linkage(&self) -> Value {
        self.as_ref().map_or(Value::Null, |resource| identifier(resource))
    }
    fn resources(&self) -> Vec<&dyn Resource> {
        self.iter().map(|resource| resource as &dyn Resource).collect()
    }
    fn data_schema(_: &mut SchemaGenerator) -> Schema {
        identifier_schema::<R>().nullable()
    }
    fn nested_include_paths(depth: usize) -> Vec<String> {
        <R as JsonApiResource>::include_paths(depth)
    }
    fn collect_nested(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>) {
        collect::<R>(generator, seen, out);
    }
}

impl<R: JsonApiResource> RelationshipData for Vec<R> {
    fn linkage(&self) -> Value {
        Value::Array(self.iter().map(|resource| identifier(resource)).collect())
    }
    fn resources(&self) -> Vec<&dyn Resource> {
        self.iter().map(|resource| resource as &dyn Resource).collect()
    }
    fn data_schema(_: &mut SchemaGenerator) -> Schema {
        Schema::array(identifier_schema::<R>())
    }
    fn nested_include_paths(depth: usize) -> Vec<String> {
        <R as JsonApiResource>::include_paths(depth)
    }
    fn collect_nested(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>) {
        collect::<R>(generator, seen, out);
    }
}

/// A relationship that may not be loaded, like Laravel's `whenLoaded`.
///
/// A loaded relationship renders its linkage under `relationships`, and its resources go in
/// `included` when the request asks for them with `?include=`. A relationship that isn't loaded
/// is left out of the document.
///
/// ```
/// use laravel_jsonapi::Relationship;
/// # use laravel_jsonapi::JsonApiResource;
/// # #[derive(JsonApiResource)]
/// # #[jsonapi(type = "users")]
/// # struct UserResource { #[jsonapi(id)] id: u64 }
///
/// let loaded: Relationship<UserResource> = UserResource { id: 1 }.into();
/// let missing: Relationship<UserResource> = Relationship::NotLoaded;
/// let from_option = Relationship::when_loaded(None::<UserResource>);
/// # assert!(from_option.is_not_loaded());
/// ```
#[derive(Debug, Clone, Default)]
pub enum Relationship<T> {
    /// The relationship wasn't loaded, so the document leaves it out.
    #[default]
    NotLoaded,
    /// The relationship's data.
    Loaded(T),
}

impl<T> Relationship<T> {
    /// A loaded relationship.
    pub const fn loaded(data: T) -> Self {
        Self::Loaded(data)
    }

    /// A loaded relationship when `data` is `Some`, otherwise one that isn't loaded.
    pub fn when_loaded(data: Option<T>) -> Self {
        data.map_or(Self::NotLoaded, Self::Loaded)
    }

    /// Whether the relationship isn't loaded.
    pub const fn is_not_loaded(&self) -> bool {
        matches!(self, Self::NotLoaded)
    }

    /// The relationship's data, when loaded.
    pub const fn as_loaded(&self) -> Option<&T> {
        match self {
            Self::Loaded(data) => Some(data),
            Self::NotLoaded => None,
        }
    }
}

impl<T> From<T> for Relationship<T> {
    fn from(data: T) -> Self {
        Self::Loaded(data)
    }
}

impl<T: RelationshipData> Related for Relationship<T> {
    fn linkage(&self) -> Option<Value> {
        self.as_loaded().map(RelationshipData::linkage)
    }
    fn resources(&self) -> Vec<&dyn Resource> {
        self.as_loaded().map(RelationshipData::resources).unwrap_or_default()
    }
}

/// A relationship field's static description. The derive uses it.
#[doc(hidden)]
pub trait RelationshipField {
    fn relationship_schema(generator: &mut SchemaGenerator) -> Schema;
    fn include_paths(depth: usize) -> Vec<String>;
    fn collect_related(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>);
}

impl<T: RelationshipData> RelationshipField for Relationship<T> {
    fn relationship_schema(generator: &mut SchemaGenerator) -> Schema {
        Schema::object().property("data", T::data_schema(generator), true)
    }
    fn include_paths(depth: usize) -> Vec<String> {
        T::nested_include_paths(depth)
    }
    fn collect_related(generator: &mut SchemaGenerator, seen: &mut Vec<&'static str>, out: &mut Vec<Schema>) {
        T::collect_nested(generator, seen, out);
    }
}

/// An attribute that's only sometimes in the document, like Laravel's `when`.
///
/// ```
/// use laravel_jsonapi::When;
///
/// let is_admin = false;
/// let email = When::when(is_admin, || "taylor@example.com".to_owned());
/// assert!(email.is_missing());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum When<T> {
    /// The document leaves the attribute out.
    #[default]
    Missing,
    /// The attribute's value.
    Present(T),
}

impl<T> When<T> {
    /// The value when `condition` holds, otherwise missing.
    #[expect(clippy::self_named_constructors, reason = "mirrors Laravel's `when`")]
    pub fn when(condition: bool, value: impl FnOnce() -> T) -> Self {
        if condition {
            Self::Present(value())
        } else {
            Self::Missing
        }
    }

    /// The value when it's `Some`, like Laravel's `whenNotNull`.
    pub fn when_some(value: Option<T>) -> Self {
        value.map_or(Self::Missing, Self::Present)
    }

    /// Whether the attribute is left out.
    pub const fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// The value, when present.
    pub const fn as_present(&self) -> Option<&T> {
        match self {
            Self::Present(value) => Some(value),
            Self::Missing => None,
        }
    }
}

impl<T> From<T> for When<T> {
    fn from(value: T) -> Self {
        Self::Present(value)
    }
}

impl<T: ToSchema> ToSchema for When<T> {
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        generator.subschema::<T>()
    }
    fn optional() -> bool {
        true
    }
}

impl<T: Serialize> Serialize for When<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Present(value) => value.serialize(serializer),
            Self::Missing => serializer.serialize_none(),
        }
    }
}

/// What a request asked to include and which fields it wants, from `include` and `fields[type]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentQuery {
    /// The relationship paths to include, such as `author` and `comments.author`.
    pub include: Vec<String>,
    /// The fields to render for each type, such as `posts => [title, author]`.
    pub fields: HashMap<String, Vec<String>>,
}

impl DocumentQuery {
    /// Parses a query string, such as `include=author&fields[posts]=title`.
    #[must_use]
    pub fn parse(query: &str) -> Self {
        let mut parsed = Self::default();
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            let list = || {
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            if key == "include" {
                parsed.include.extend(list());
            } else if let Some(kind) = key.strip_prefix("fields[").and_then(|rest| rest.strip_suffix(']')) {
                parsed.fields.insert(kind.to_owned(), list());
            }
        }
        parsed
    }

    fn wants(&self, kind: &str, field: &str) -> bool {
        self.fields
            .get(kind)
            .is_none_or(|fields| fields.iter().any(|wanted| wanted == field))
    }

    fn includes_below(&self, path: &str) -> bool {
        self.include
            .iter()
            .any(|include| include == path || include.strip_prefix(path).is_some_and(|rest| rest.starts_with('.')))
    }
}

/// A request asked to include a relationship the resource doesn't have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidInclude(pub String);

impl std::fmt::Display for InvalidInclude {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`{}` isn't a relationship that can be included", self.0)
    }
}

impl std::error::Error for InvalidInclude {}

/// Renders a resource object, keeping only the fields the request asked for.
fn render(resource: &dyn Resource, query: &DocumentQuery) -> Value {
    let kind = resource.resource_type();
    let mut object = Map::new();
    object.insert("type".to_owned(), Value::String(kind.to_owned()));
    object.insert("id".to_owned(), Value::String(resource.resource_id()));

    let attributes: Map<String, Value> = resource
        .resource_attributes()
        .into_iter()
        .filter(|(name, _)| query.wants(kind, name))
        .collect();
    if !attributes.is_empty() {
        object.insert("attributes".to_owned(), Value::Object(attributes));
    }

    let relationships: Map<String, Value> = resource
        .resource_relationships()
        .into_iter()
        .filter(|(name, _)| query.wants(kind, name))
        .filter_map(|(name, related)| Some((name.to_owned(), json!({ "data": related.linkage()? }))))
        .collect();
    if !relationships.is_empty() {
        object.insert("relationships".to_owned(), Value::Object(relationships));
    }

    if let Some(links) = resource.resource_links().filter(|links| !links.is_empty()) {
        object.insert("links".to_owned(), Value::Object(links));
    }
    if let Some(meta) = resource.resource_meta() {
        object.insert("meta".to_owned(), meta);
    }
    Value::Object(object)
}

fn gather(
    resource: &dyn Resource,
    prefix: &str,
    query: &DocumentQuery,
    included: &mut IndexMap<(String, String), Value>,
) {
    for (name, related) in resource.resource_relationships() {
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}.{name}")
        };
        // `comments.author` includes the comments too, as the specification requires.
        if !query.includes_below(&path) {
            continue;
        }
        for child in related.resources() {
            let key = (child.resource_type().to_owned(), child.resource_id());
            if !included.contains_key(&key) {
                included.insert(key, render(child, query));
            }
            gather(child, &path, query, included);
        }
    }
}

/// The primary data of a document.
pub enum Primary<'a> {
    /// One resource, or `null`.
    One(Option<&'a dyn Resource>),
    /// A list of resources.
    Many(Vec<&'a dyn Resource>),
}

/// The shape of a document's primary data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    /// One resource.
    Single,
    /// One resource or `null`.
    Nullable,
    /// A list of resources.
    Collection,
    /// A page of resources, with page links and meta.
    Paginated,
}

/// What a [`JsonApi`] response may hold: a resource, an `Option` of one, a `Vec` of them, or a
/// `Paginator` of them.
pub trait Document: Send {
    /// The type of the primary resources.
    type Resource: JsonApiResource;

    /// The shape of the primary data.
    const KIND: DocumentKind;

    /// The primary data.
    fn primary(&self) -> Primary<'_>;

    /// Adds top-level `meta` and `links`, such as a paginator's page links.
    fn top_level(&self, meta: &mut Map<String, Value>, links: &mut Map<String, Value>) {
        let _ = (meta, links);
    }
}

impl<R: JsonApiResource> Document for R {
    type Resource = R;
    const KIND: DocumentKind = DocumentKind::Single;

    fn primary(&self) -> Primary<'_> {
        Primary::One(Some(self))
    }
}

impl<R: JsonApiResource> Document for Option<R> {
    type Resource = R;
    const KIND: DocumentKind = DocumentKind::Nullable;

    fn primary(&self) -> Primary<'_> {
        Primary::One(self.as_ref().map(|resource| resource as &dyn Resource))
    }
}

impl<R: JsonApiResource> Document for Vec<R> {
    type Resource = R;
    const KIND: DocumentKind = DocumentKind::Collection;

    fn primary(&self) -> Primary<'_> {
        Primary::Many(self.iter().map(|resource| resource as &dyn Resource).collect())
    }
}

impl<R: JsonApiResource> Document for laravel::pagination::Paginator<R> {
    type Resource = R;
    const KIND: DocumentKind = DocumentKind::Paginated;

    fn primary(&self) -> Primary<'_> {
        Primary::Many(self.items().iter().map(|resource| resource as &dyn Resource).collect())
    }

    fn top_level(&self, meta: &mut Map<String, Value>, links: &mut Map<String, Value>) {
        meta.insert(
            "page".to_owned(),
            json!({
                "currentPage": self.current_page(),
                "perPage": self.per_page(),
                "lastPage": self.last_page(),
                "total": self.total(),
            }),
        );
        links.insert("first".to_owned(), Value::String(self.url(1)));
        links.insert("last".to_owned(), Value::String(self.url(self.last_page())));
        links.insert(
            "prev".to_owned(),
            self.previous_page_url().map_or(Value::Null, Value::String),
        );
        links.insert(
            "next".to_owned(),
            self.next_page_url().map_or(Value::Null, Value::String),
        );
    }
}

/// A JSON:API response with status `STATUS`, which defaults to `200`.
///
/// ```
/// use laravel_jsonapi::{JsonApi, JsonApiResource};
///
/// #[derive(JsonApiResource)]
/// #[jsonapi(type = "posts")]
/// pub struct PostResource {
///     #[jsonapi(id)]
///     pub id: u64,
///     pub title: String,
/// }
///
/// async fn show() -> JsonApi<PostResource> {
///     JsonApi::new(PostResource { id: 1, title: "Hello".into() })
/// }
///
/// async fn store() -> JsonApi<PostResource, 201> {
///     JsonApi::created(PostResource { id: 2, title: "Again".into() })
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a response does nothing unless it's returned"]
pub struct JsonApi<D, const STATUS: u16 = 200> {
    data: D,
    meta: Map<String, Value>,
    links: Map<String, Value>,
}

impl<D> JsonApi<D> {
    /// A `200 OK` document with this primary data.
    pub fn new(data: D) -> Self {
        Self {
            data,
            meta: Map::new(),
            links: Map::new(),
        }
    }

    /// A `201 Created` document with this primary data.
    pub fn created(data: D) -> JsonApi<D, 201> {
        JsonApi {
            data,
            meta: Map::new(),
            links: Map::new(),
        }
    }
}

impl<D, const STATUS: u16> JsonApi<D, STATUS> {
    /// Adds a top-level `meta` entry.
    pub fn meta(mut self, key: impl Into<String>, value: impl Serialize) -> Self {
        self.meta
            .insert(key.into(), serde_json::to_value(value).unwrap_or(Value::Null));
        self
    }

    /// Adds a top-level link, such as `self`.
    pub fn link(mut self, name: impl Into<String>, href: impl Into<String>) -> Self {
        self.links.insert(name.into(), Value::String(href.into()));
        self
    }

    /// The primary data.
    pub fn into_inner(self) -> D {
        self.data
    }
}

impl<D: Document, const STATUS: u16> JsonApi<D, STATUS> {
    /// The document, as it renders for a request with this query.
    ///
    /// # Errors
    ///
    /// Fails when the query includes a relationship the resource doesn't have.
    pub fn render(&self, query: &DocumentQuery) -> Result<Value, InvalidInclude> {
        let allowed = D::Resource::include_paths(MAX_INCLUDE_DEPTH);
        if let Some(unknown) = query.include.iter().find(|path| !allowed.contains(path)) {
            return Err(InvalidInclude(unknown.clone()));
        }

        let mut document = Map::new();
        let mut included = IndexMap::new();
        let primary = match self.data.primary() {
            Primary::One(resource) => {
                if let Some(resource) = resource {
                    gather(resource, "", query, &mut included);
                    included.shift_remove(&(resource.resource_type().to_owned(), resource.resource_id()));
                }
                resource.map_or(Value::Null, |resource| render(resource, query))
            }
            Primary::Many(resources) => {
                for resource in &resources {
                    gather(*resource, "", query, &mut included);
                }
                for resource in &resources {
                    included.shift_remove(&(resource.resource_type().to_owned(), resource.resource_id()));
                }
                Value::Array(resources.into_iter().map(|resource| render(resource, query)).collect())
            }
        };
        document.insert("data".to_owned(), primary);
        if !included.is_empty() {
            document.insert("included".to_owned(), Value::Array(included.into_values().collect()));
        }

        let mut meta = self.meta.clone();
        let mut links = self.links.clone();
        self.data.top_level(&mut meta, &mut links);
        if !links.is_empty() {
            document.insert("links".to_owned(), Value::Object(links));
        }
        if !meta.is_empty() {
            document.insert("meta".to_owned(), Value::Object(meta));
        }
        Ok(Value::Object(document))
    }
}

/// The current request's query string, when there is a request.
fn request_query() -> String {
    use laravel_core::context::{Context, Internals as _};

    Context::with_current(|context| context.request().map(|request| request.query().to_owned()))
        .flatten()
        .unwrap_or_default()
}

fn json_api_response(status: u16, body: &Value) -> laravel::http::Response {
    use laravel::http::IntoResponse as _;

    let status = laravel::http::StatusCode::from_u16(status).unwrap_or(laravel::http::StatusCode::OK);
    let body = serde_json::to_vec(body).expect("a JSON value always serializes");
    (status, [(laravel::http::header::CONTENT_TYPE, MEDIA_TYPE)], body).into_response()
}

impl<D: Document, const STATUS: u16> laravel::http::IntoResponse for JsonApi<D, STATUS> {
    fn into_response(self) -> laravel::http::Response {
        match self.render(&DocumentQuery::parse(&request_query())) {
            Ok(document) => json_api_response(STATUS, &document),
            Err(error) => json_api_response(
                400,
                &json!({
                    "errors": [{
                        "status": "400",
                        "title": "Invalid include",
                        "detail": error.to_string(),
                        "source": { "parameter": "include" },
                    }],
                }),
            ),
        }
    }
}

/// The schema of a document whose primary data has this shape.
pub fn document_schema<D: Document>(generator: &mut SchemaGenerator) -> Schema {
    let resource = D::Resource::reference(generator);
    let data = match D::KIND {
        DocumentKind::Single => resource,
        DocumentKind::Nullable => resource.nullable(),
        DocumentKind::Collection | DocumentKind::Paginated => Schema::array(resource),
    };

    let mut related = Vec::new();
    let mut seen = vec![D::Resource::TYPE];
    D::Resource::collect_related(generator, &mut seen, &mut related);

    let link = || Schema::string().format("uri");
    let mut document = Schema::object().property("data", data, true);
    if !related.is_empty() {
        let item = if related.len() == 1 {
            related.remove(0)
        } else {
            Schema {
                one_of: related,
                ..Schema::default()
            }
        };
        document = document.property(
            "included",
            Schema::array(item).description("The related resources the request asked for with `include`."),
            false,
        );
    }
    if D::KIND == DocumentKind::Paginated {
        let page = Schema::object()
            .property("currentPage", Schema::integer(), true)
            .property("perPage", Schema::integer(), true)
            .property("lastPage", Schema::integer(), true)
            .property("total", Schema::integer(), true);
        document = document
            .property("meta", Schema::object().property("page", page, true), true)
            .property(
                "links",
                Schema::object()
                    .property("first", link(), true)
                    .property("last", link(), true)
                    .property("prev", link().nullable(), true)
                    .property("next", link().nullable(), true),
                true,
            );
    } else {
        document = document
            .property("meta", Schema::object(), false)
            .property("links", Schema::map(link()), false);
    }
    document
}

impl<D: Document, const STATUS: u16> DescribeResponse for JsonApi<D, STATUS> {
    fn describe(context: &mut OperationContext<'_>) {
        let name = format!(
            "{}{}Document",
            D::Resource::schema_name(),
            match D::KIND {
                DocumentKind::Single => "",
                DocumentKind::Nullable => "Nullable",
                DocumentKind::Collection => "Collection",
                DocumentKind::Paginated => "Page",
            }
        );
        let schema = if context.generator.has(&name) {
            Schema::reference(&name)
        } else {
            let schema = document_schema::<D>(context.generator);
            context.generator.define(name, schema)
        };
        let description = match STATUS {
            201 => "Created",
            _ => "Successful response",
        };
        context.response(STATUS, Response::new(description).with_content(MEDIA_TYPE, schema));

        let includes = D::Resource::include_paths(MAX_INCLUDE_DEPTH);
        if !includes.is_empty() {
            context.operation.set_parameter(
                Parameter::new(
                    "include",
                    ParameterLocation::Query,
                    Schema::string().example(includes.iter().take(2).cloned().collect::<Vec<_>>().join(",")),
                )
                .description(format!(
                    "A comma-separated list of relationships to include. Available: {}.",
                    includes
                        .iter()
                        .map(|path| format!("`{path}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            );
            context.error_document(400, "Invalid include");
        }

        let mut types = vec![(D::Resource::TYPE, D::Resource::field_names())];
        let mut related = Vec::new();
        let mut seen = vec![D::Resource::TYPE];
        D::Resource::collect_related(context.generator, &mut seen, &mut related);
        context.json_api_includes = seen.iter().map(|kind| (*kind).to_owned()).collect();
        for kind in seen.into_iter().skip(1) {
            types.push((kind, Vec::new()));
        }
        for (kind, fields) in types {
            let mut schema = Schema::string();
            if !fields.is_empty() {
                schema = schema.example(fields.join(","));
            }
            context.operation.set_parameter(
                Parameter::new(format!("fields[{kind}]"), ParameterLocation::Query, schema)
                    .description(format!("A comma-separated list of the `{kind}` fields to return.")),
            );
        }

        if D::KIND == DocumentKind::Paginated {
            context.operation.set_parameter(
                Parameter::new("page", ParameterLocation::Query, Schema::integer().example(1))
                    .description("The page number, starting at 1."),
            );
        }
    }
}

impl OperationContext<'_> {
    /// Adds a JSON:API error document response.
    pub fn error_document(&mut self, status: u16, description: &str) {
        let error = Schema::object()
            .property("status", Schema::string(), false)
            .property("title", Schema::string(), false)
            .property("detail", Schema::string(), false)
            .property(
                "source",
                Schema::object().property("pointer", Schema::string(), false).property(
                    "parameter",
                    Schema::string(),
                    false,
                ),
                false,
            );
        let schema = self.generator.define(
            "JsonApiErrorDocument",
            Schema::object().property("errors", Schema::array(error), true),
        );
        self.response(status, Response::new(description).with_content(MEDIA_TYPE, schema));
    }
}
