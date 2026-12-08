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
use crate::encoding::Encoding;
use crate::format::Format;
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
    /// The type of the related resources.
    type Resource: JsonApiResource;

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
    type Resource = R;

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
    type Resource = R;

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
    type Resource = R;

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

    /// The relationship to a model's relation, such as `&post.user` or `&post.comments`, with
    /// each loaded model converted by the resource's `From` implementation. A relation that
    /// wasn't loaded is left out of the document; it's never queried.
    ///
    /// ```
    /// # use laravel::prelude::*;
    /// # use laravel::model::{BelongsTo, HasMany, model};
    /// # use laravel_jsonapi::{JsonApiResource, Relationship};
    /// # #[model] pub struct User { pub id: i64 }
    /// # #[model] pub struct Comment { pub id: i64, pub post_id: i64 }
    /// # #[model] pub struct Post { pub id: i64, pub user_id: i64, #[belongs_to] pub user: BelongsTo<User>, #[has_many] pub comments: HasMany<Comment> }
    /// # #[derive(JsonApiResource)] #[jsonapi(type = "users")] pub struct UserResource { pub id: i64 }
    /// # impl From<&User> for UserResource { fn from(user: &User) -> Self { Self { id: user.id } } }
    /// # #[derive(JsonApiResource)] #[jsonapi(type = "comments")] pub struct CommentResource { pub id: i64 }
    /// # impl From<&Comment> for CommentResource { fn from(comment: &Comment) -> Self { Self { id: comment.id } } }
    /// #[derive(JsonApiResource)]
    /// #[jsonapi(type = "posts")]
    /// pub struct PostResource {
    ///     pub id: i64,
    ///     pub author: Relationship<UserResource>,
    ///     pub comments: Relationship<Vec<CommentResource>>,
    /// }
    ///
    /// impl From<&Post> for PostResource {
    ///     fn from(post: &Post) -> Self {
    ///         Self {
    ///             id: post.id,
    ///             author: Relationship::of(&post.user),
    ///             comments: Relationship::of(&post.comments),
    ///         }
    ///     }
    /// }
    /// ```
    #[cfg(feature = "database")]
    pub fn of<'a, L>(relation: &'a L) -> Self
    where
        T: RelationshipData,
        L: ModelRelation<Data<T::Resource> = T>,
        T::Resource: From<&'a L::Model>,
    {
        Self::of_with(relation, T::Resource::from)
    }

    /// Like [`of`](Self::of), but converts each loaded model with `map`, for resources that need
    /// more than the model, such as the current user:
    ///
    /// ```ignore
    /// author: Relationship::of_with(&post.user, |user| UserResource::for_viewer(user, viewer)),
    /// ```
    #[cfg(feature = "database")]
    pub fn of_with<'a, L, R>(relation: &'a L, map: impl FnMut(&'a L::Model) -> R) -> Self
    where
        L: ModelRelation<Data<R> = T>,
    {
        Self::when_loaded(relation.map_loaded(map))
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

/// A model relation that [`Relationship::of`] and [`Relationship::of_with`] read: one of
/// laravel-rust's relation fields, such as `BelongsTo` or `HasMany`.
#[cfg(feature = "database")]
pub trait ModelRelation {
    /// The loaded item: the related model, or for a relation with a join row, the model and its
    /// row.
    type Model;

    /// What the relation converts to: `R` for a relation to one model, `Vec<R>` for many.
    type Data<R>;

    /// The loaded models converted with `map`, or `None` when the relation isn't loaded.
    fn map_loaded<'a, R>(&'a self, map: impl FnMut(&'a Self::Model) -> R) -> Option<Self::Data<R>>;
}

#[cfg(feature = "database")]
macro_rules! model_relations {
    (one: $($one:ident),*; many: $($many:ident),*; many_with_join: $($join:ident),*) => {
        $(
            impl<M> ModelRelation for laravel::model::$one<M> {
                type Model = M;
                type Data<R> = R;

                fn map_loaded<'a, R>(&'a self, mut map: impl FnMut(&'a M) -> R) -> Option<R> {
                    self.try_loaded().map(|model| map(model))
                }
            }
        )*
        $(
            impl<M: laravel::model::Model> ModelRelation for laravel::model::$many<M> {
                type Model = M;
                type Data<R> = Vec<R>;

                fn map_loaded<'a, R>(&'a self, map: impl FnMut(&'a M) -> R) -> Option<Vec<R>> {
                    self.try_loaded().map(|models| models.iter().map(map).collect())
                }
            }
        )*
        $(
            impl<M, J: laravel::model::JoinItem<M>> ModelRelation for laravel::model::$join<M, J> {
                type Model = J::Item;
                type Data<R> = Vec<R>;

                fn map_loaded<'a, R>(&'a self, map: impl FnMut(&'a J::Item) -> R) -> Option<Vec<R>> {
                    self.try_loaded().map(|items| items.iter().map(map).collect())
                }
            }
        )*
    };
}

#[cfg(feature = "database")]
model_relations! {
    one: BelongsTo, HasOne, HasOneThrough, MorphOne, MorphTo;
    many: HasMany, HasManyThrough, MorphMany;
    many_with_join: BelongsToMany, MorphToMany, MorphedByMany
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
fn render(resource: &dyn Resource, query: &DocumentQuery, format: Format) -> Value {
    let kind = resource.resource_type();
    let mut object = Map::new();
    let id = Value::String(resource.resource_id());
    if format.id_before_type {
        object.insert("id".to_owned(), id);
        object.insert("type".to_owned(), Value::String(kind.to_owned()));
    } else {
        object.insert("type".to_owned(), Value::String(kind.to_owned()));
        object.insert("id".to_owned(), id);
    }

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
        .filter(|(name, _)| format.sparse_fields_attributes_only || query.wants(kind, name))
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
    format: Format,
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
                included.insert(key, render(child, query, format));
            }
            gather(child, &path, query, included, format);
        }
    }
}

/// Models that a resource's `collection`, such as `PostResource::collection(posts)`, converts into
/// resources `R`, each with `R: From<&Model>`. `#[derive(JsonApiResource)]` adds `collection`.
///
/// | Models | Resources |
/// | --- | --- |
/// | `Vec<M>`, `&Vec<M>`, `&[M]` | `Vec<R>` |
/// | `Paginator<M>` | `Paginator<R>` |
/// | `SimplePaginator<M>` | `SimplePaginator<R>` |
/// | `CursorPaginator<M>` | `CursorPage<R>`, with the `database` feature |
///
/// To convert an iterator, map it yourself: `posts.iter().map(PostResource::from).collect()`.
pub trait IntoResources<R> {
    /// The resources, in the document type that matches the models.
    type Output;

    /// Converts each model into a resource.
    fn into_resources(self) -> Self::Output;
}

impl<M, R: for<'a> From<&'a M>> IntoResources<R> for Vec<M> {
    type Output = Vec<R>;

    fn into_resources(self) -> Vec<R> {
        self.iter().map(R::from).collect()
    }
}

impl<'a, M, R: From<&'a M>> IntoResources<R> for &'a [M] {
    type Output = Vec<R>;

    fn into_resources(self) -> Vec<R> {
        self.iter().map(R::from).collect()
    }
}

impl<'a, M, R: From<&'a M>> IntoResources<R> for &'a Vec<M> {
    type Output = Vec<R>;

    fn into_resources(self) -> Vec<R> {
        self.iter().map(R::from).collect()
    }
}

impl<M, R: for<'a> From<&'a M>> IntoResources<R> for laravel::pagination::Paginator<M> {
    type Output = laravel::pagination::Paginator<R>;

    fn into_resources(self) -> Self::Output {
        self.map(|model| R::from(&model))
    }
}

impl<M, R: for<'a> From<&'a M>> IntoResources<R> for laravel::pagination::SimplePaginator<M> {
    type Output = laravel::pagination::SimplePaginator<R>;

    fn into_resources(self) -> Self::Output {
        self.map(|model| R::from(&model))
    }
}

#[cfg(feature = "database")]
impl<M, R: for<'a> From<&'a M>> IntoResources<R> for laravel::pagination::CursorPaginator<M> {
    type Output = CursorPage<R>;

    fn into_resources(self) -> Self::Output {
        CursorPage::from(self.map(|model| R::from(&model)))
    }
}

/// A model that a resource's `make`, such as `PostResource::make(&post)`, converts into a resource
/// `R` with `R: From<&Model>`. Both resource derives add `make`.
///
/// | Argument | Returns | Status |
/// | --- | --- | --- |
/// | `&post` | the resource | 200 |
/// | `Created(&post)`, with [`laravel::http::Created`] | `JsonApi<Created<R>>` or `ResourceResponse<Created<R>>` | 201 |
pub trait IntoResource<R> {
    /// The resource, or its 201 response.
    type Output;

    /// Converts the model into a resource.
    fn into_resource(self) -> Self::Output;
}

impl<'a, M, R: From<&'a M>> IntoResource<R> for &'a M {
    type Output = R;

    fn into_resource(self) -> R {
        R::from(self)
    }
}

impl<T: IntoResource<R, Output = R>, R: CreatedResponse> IntoResource<R> for laravel::http::Created<T> {
    type Output = R::Created;

    fn into_resource(self) -> R::Created {
        self.0.into_resource().created()
    }
}

/// The 201 response a resource gives from `make(Created(..))`. The resource derives implement it.
#[doc(hidden)]
pub trait CreatedResponse: Sized {
    type Created;

    fn created(self) -> Self::Created;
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

/// The schema of a document's top-level `meta` and `links`, which [`Document::top_level_schema`]
/// returns.
#[derive(Debug, Clone)]
pub struct TopLevelSchema {
    /// The schema of `meta`.
    pub meta: Schema,
    /// Whether every document has `meta`.
    pub meta_required: bool,
    /// The schema of `links`.
    pub links: Schema,
    /// Whether every document has `links`.
    pub links_required: bool,
}

impl Default for TopLevelSchema {
    /// Optional `meta` of any shape, and optional `links` of URLs.
    fn default() -> Self {
        Self {
            meta: Schema::object(),
            meta_required: false,
            links: Schema::map(Schema::string().format("uri")),
            links_required: false,
        }
    }
}

/// What a [`JsonApi`] response may hold: a resource, an `Option` of one, a `Vec` of them, a
/// `Paginator` or `SimplePaginator` of them, a `CursorPage` of them, or a type of your own.
///
/// A type of your own, such as a page your application paginates itself, implements
/// [`top_level`](Self::top_level) to add its `meta` and `links`, and the schema hooks to document
/// them.
pub trait Document: Send {
    /// The type of the primary resources.
    type Resource: JsonApiResource;

    /// The shape of the primary data.
    const KIND: DocumentKind;

    /// The response status. [`Created`](laravel::http::Created) makes it `201`.
    const STATUS: u16 = 200;

    /// The primary data.
    fn primary(&self) -> Primary<'_>;

    /// Adds top-level `meta` and `links`, such as a paginator's page links.
    fn top_level(&self, meta: &mut Map<String, Value>, links: &mut Map<String, Value>) {
        let _ = (meta, links);
    }

    /// Whether the document has `links` even when it's empty, as `"links": {}`.
    fn keep_empty_links(&self) -> bool {
        false
    }

    /// Whether the document has `meta` even when it's empty, as `"meta": {}`.
    fn keep_empty_meta(&self) -> bool {
        false
    }

    /// The suffix of the document's schema component, such as `Collection` in
    /// `PostResourceCollectionDocument`. Give each `Document` type its own suffix, because
    /// documents with the same resource and suffix share a component.
    fn schema_suffix() -> &'static str {
        match Self::KIND {
            DocumentKind::Single => "",
            DocumentKind::Nullable => "Nullable",
            DocumentKind::Collection => "Collection",
            DocumentKind::Paginated => "Page",
        }
    }

    /// The schema of the document's top-level `meta` and `links`.
    fn top_level_schema(generator: &mut SchemaGenerator) -> TopLevelSchema {
        let _ = generator;
        TopLevelSchema::default()
    }

    /// Adds what the document reads from the request to the operation, such as a page
    /// parameter.
    fn describe(context: &mut OperationContext<'_>) {
        let _ = context;
    }
}

impl<R: JsonApiResource> Document for R {
    type Resource = R;
    const KIND: DocumentKind = DocumentKind::Single;

    fn primary(&self) -> Primary<'_> {
        Primary::One(Some(self))
    }
}

/// The document `D` with status `201 Created`, as `JsonApi<Created<PostResource>>`.
impl<D: Document> Document for laravel::http::Created<D> {
    type Resource = D::Resource;
    const KIND: DocumentKind = D::KIND;
    const STATUS: u16 = 201;

    fn primary(&self) -> Primary<'_> {
        self.0.primary()
    }

    fn top_level(&self, meta: &mut Map<String, Value>, links: &mut Map<String, Value>) {
        self.0.top_level(meta, links);
    }

    fn keep_empty_links(&self) -> bool {
        self.0.keep_empty_links()
    }

    fn keep_empty_meta(&self) -> bool {
        self.0.keep_empty_meta()
    }

    fn schema_suffix() -> &'static str {
        D::schema_suffix()
    }

    fn top_level_schema(generator: &mut SchemaGenerator) -> TopLevelSchema {
        D::top_level_schema(generator)
    }

    fn describe(context: &mut OperationContext<'_>) {
        D::describe(context);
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

    fn top_level_schema(_: &mut SchemaGenerator) -> TopLevelSchema {
        let link = || Schema::string().format("uri");
        let page = Schema::object()
            .property("currentPage", Schema::integer(), true)
            .property("perPage", Schema::integer(), true)
            .property("lastPage", Schema::integer(), true)
            .property("total", Schema::integer(), true);
        TopLevelSchema {
            meta: Schema::object().property("page", page, true),
            meta_required: true,
            links: Schema::object()
                .property("first", link(), true)
                .property("last", link(), true)
                .property("prev", link().nullable(), true)
                .property("next", link().nullable(), true),
            links_required: true,
        }
    }

    fn describe(context: &mut OperationContext<'_>) {
        context.operation.set_parameter(
            Parameter::new("page", ParameterLocation::Query, Schema::integer().example(1))
                .description("The page number, starting at 1."),
        );
    }
}

impl<R: JsonApiResource> Document for laravel::pagination::SimplePaginator<R> {
    type Resource = R;
    const KIND: DocumentKind = DocumentKind::Paginated;

    fn primary(&self) -> Primary<'_> {
        Primary::Many(self.items().iter().map(|resource| resource as &dyn Resource).collect())
    }

    fn top_level(&self, meta: &mut Map<String, Value>, links: &mut Map<String, Value>) {
        meta.insert(
            "page".to_owned(),
            json!({ "currentPage": self.current_page(), "perPage": self.per_page() }),
        );
        links.insert("first".to_owned(), Value::String(self.url(1)));
        links.insert(
            "prev".to_owned(),
            self.previous_page_url().map_or(Value::Null, Value::String),
        );
        links.insert(
            "next".to_owned(),
            self.next_page_url().map_or(Value::Null, Value::String),
        );
    }

    fn schema_suffix() -> &'static str {
        "SimplePage"
    }

    fn top_level_schema(_: &mut SchemaGenerator) -> TopLevelSchema {
        let link = || Schema::string().format("uri");
        let page = Schema::object()
            .property("currentPage", Schema::integer(), true)
            .property("perPage", Schema::integer(), true);
        TopLevelSchema {
            meta: Schema::object().property("page", page, true),
            meta_required: true,
            links: Schema::object()
                .property("first", link(), true)
                .property("prev", link().nullable(), true)
                .property("next", link().nullable(), true),
            links_required: true,
        }
    }

    fn describe(context: &mut OperationContext<'_>) {
        <laravel::pagination::Paginator<R> as Document>::describe(context);
    }
}

/// A page from a cursor paginator, as a document: the page's resources, with `path`, `per_page`,
/// `next_cursor`, and `prev_cursor` in `meta`, and `prev` and `next` in `links` when there are
/// such pages. A page without either keeps an empty `links`.
///
/// ```no_run
/// # use laravel_jsonapi::{CursorPage, JsonApi, JsonApiResource};
/// # #[derive(JsonApiResource)] #[jsonapi(type = "posts")] struct PostResource { id: u64 }
/// # async fn page() -> laravel::pagination::CursorPaginator<PostResource> { unimplemented!() }
/// async fn index() -> JsonApi<CursorPage<PostResource>> {
///     JsonApi::new(CursorPage::from(page().await))
/// }
/// ```
#[cfg(feature = "database")]
#[derive(Debug, Clone)]
pub struct CursorPage<R> {
    items: Vec<R>,
    meta: Map<String, Value>,
    links: Map<String, Value>,
}

#[cfg(feature = "database")]
impl<R> From<laravel::pagination::CursorPaginator<R>> for CursorPage<R> {
    fn from(paginator: laravel::pagination::CursorPaginator<R>) -> Self {
        let mut items = Vec::new();
        // The paginator keeps its path and page size private; its serialized form has them.
        let page = serde_json::to_value(paginator.map(|item| items.push(item))).unwrap_or_default();
        let field = |name: &str| page.get(name).cloned().unwrap_or(Value::Null);
        let mut meta = Map::new();
        for name in ["path", "per_page", "next_cursor", "prev_cursor"] {
            meta.insert(name.to_owned(), field(name));
        }
        let mut links = Map::new();
        for (name, field_name) in [("prev", "prev_page_url"), ("next", "next_page_url")] {
            if let url @ Value::String(_) = field(field_name) {
                links.insert(name.to_owned(), url);
            }
        }
        Self { items, meta, links }
    }
}

#[cfg(feature = "database")]
impl<R> CursorPage<R> {
    /// The resources on this page.
    pub fn items(&self) -> &[R] {
        &self.items
    }

    pub(crate) const fn links(&self) -> &Map<String, Value> {
        &self.links
    }

    pub(crate) const fn meta(&self) -> &Map<String, Value> {
        &self.meta
    }
}

#[cfg(feature = "database")]
impl<R: JsonApiResource> Document for CursorPage<R> {
    type Resource = R;
    const KIND: DocumentKind = DocumentKind::Collection;

    fn primary(&self) -> Primary<'_> {
        Primary::Many(self.items.iter().map(|resource| resource as &dyn Resource).collect())
    }

    fn top_level(&self, meta: &mut Map<String, Value>, links: &mut Map<String, Value>) {
        meta.extend(self.meta.clone());
        links.extend(self.links.clone());
    }

    fn keep_empty_links(&self) -> bool {
        true
    }

    fn schema_suffix() -> &'static str {
        "CursorPage"
    }

    fn top_level_schema(_: &mut SchemaGenerator) -> TopLevelSchema {
        let link = || Schema::string().format("uri");
        TopLevelSchema {
            meta: Schema::object()
                .property("path", Schema::string(), true)
                .property("per_page", Schema::integer(), true)
                .property("next_cursor", Schema::string().nullable(), true)
                .property("prev_cursor", Schema::string().nullable(), true),
            meta_required: true,
            links: Schema::object()
                .property("prev", link(), false)
                .property("next", link(), false),
            links_required: true,
        }
    }

    fn describe(context: &mut OperationContext<'_>) {
        context.operation.set_parameter(
            Parameter::new("cursor", ParameterLocation::Query, Schema::string())
                .description("The cursor of the page to fetch, from `meta.next_cursor` or `meta.prev_cursor`."),
        );
    }
}

/// What a [`JsonApi`] response does with an `include` path that isn't one of its resource's
/// relationships.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnknownIncludes {
    /// Respond with a `400` error document, as the JSON:API specification asks.
    #[default]
    Reject,
    /// Leave the path out and render the rest of the document.
    Ignore,
}

/// A JSON:API response. Its status is `200`, or `201` for data wrapped in
/// [`Created`](laravel::http::Created).
///
/// ```
/// use laravel::http::Created;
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
/// async fn store() -> JsonApi<Created<PostResource>> {
///     JsonApi::new(Created(PostResource { id: 2, title: "Again".into() }))
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a response does nothing unless it's returned"]
pub struct JsonApi<D> {
    data: D,
    meta: Map<String, Value>,
    links: Map<String, Value>,
    query: Option<DocumentQuery>,
    unknown_includes: UnknownIncludes,
    format: Format,
}

impl<D> JsonApi<D> {
    /// A document with this primary data. Wrap the data in
    /// [`Created`](laravel::http::Created) for a `201 Created` response.
    pub fn new(data: D) -> Self {
        Self {
            data,
            meta: Map::new(),
            links: Map::new(),
            query: None,
            unknown_includes: UnknownIncludes::Reject,
            format: crate::format::default(),
        }
    }
}

impl<D> JsonApi<D> {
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

    /// Renders for this query instead of the request's `include` and `fields[type]`.
    pub fn with_query(mut self, query: DocumentQuery) -> Self {
        self.query = Some(query);
        self
    }

    /// Leaves out `include` paths that aren't relationships instead of responding with a `400`.
    pub fn ignore_unknown_includes(mut self) -> Self {
        self.unknown_includes = UnknownIncludes::Ignore;
        self
    }

    /// Sets what happens to `include` paths that aren't relationships.
    pub fn unknown_includes(mut self, unknown_includes: UnknownIncludes) -> Self {
        self.unknown_includes = unknown_includes;
        self
    }

    /// Shapes and encodes this response with `format` instead of the
    /// [default](crate::format::set_default).
    pub fn format(mut self, format: Format) -> Self {
        self.format = format;
        self
    }

    /// Encodes this response's JSON with `encoding` instead of the default's.
    pub fn encoding(mut self, encoding: Encoding) -> Self {
        self.format = self.format.encoding(encoding);
        self
    }

    /// Writes each resource object's `id` before its `type`. See
    /// [`Format::id_before_type`].
    pub fn id_before_type(mut self) -> Self {
        self.format = self.format.id_before_type(true);
        self
    }

    /// Applies `fields[type]` to attributes only. See
    /// [`Format::sparse_fields_attributes_only`].
    pub fn sparse_fields_attributes_only(mut self) -> Self {
        self.format = self.format.sparse_fields_attributes_only(true);
        self
    }

    /// Writes `included` after `links` and `meta`. See [`Format::included_last`].
    pub fn included_last(mut self) -> Self {
        self.format = self.format.included_last(true);
        self
    }

    /// Writes empty `links` that the document keeps as `[]`. See
    /// [`Format::empty_links_as_array`].
    pub fn empty_links_as_array(mut self) -> Self {
        self.format = self.format.empty_links_as_array(true);
        self
    }

    /// The primary data.
    pub fn into_inner(self) -> D {
        self.data
    }
}

impl<D: Document> JsonApi<D> {
    /// The document, as it renders for a request with this query.
    ///
    /// # Errors
    ///
    /// Fails when the query includes a relationship the resource doesn't have.
    pub fn render(&self, query: &DocumentQuery) -> Result<Value, InvalidInclude> {
        let allowed = D::Resource::include_paths(MAX_INCLUDE_DEPTH);
        let filtered;
        let query = match self.unknown_includes {
            UnknownIncludes::Reject => {
                if let Some(unknown) = query.include.iter().find(|path| !allowed.contains(path)) {
                    return Err(InvalidInclude(unknown.clone()));
                }
                query
            }
            UnknownIncludes::Ignore => {
                filtered = DocumentQuery {
                    include: query
                        .include
                        .iter()
                        .filter(|path| allowed.contains(path))
                        .cloned()
                        .collect(),
                    fields: query.fields.clone(),
                };
                &filtered
            }
        };

        let mut document = Map::new();
        let mut included = IndexMap::new();
        let primary = match self.data.primary() {
            Primary::One(resource) => {
                if let Some(resource) = resource {
                    gather(resource, "", query, &mut included, self.format);
                    included.shift_remove(&(resource.resource_type().to_owned(), resource.resource_id()));
                }
                resource.map_or(Value::Null, |resource| render(resource, query, self.format))
            }
            Primary::Many(resources) => {
                for resource in &resources {
                    gather(*resource, "", query, &mut included, self.format);
                }
                for resource in &resources {
                    included.shift_remove(&(resource.resource_type().to_owned(), resource.resource_id()));
                }
                Value::Array(
                    resources
                        .into_iter()
                        .map(|resource| render(resource, query, self.format))
                        .collect(),
                )
            }
        };
        document.insert("data".to_owned(), primary);
        let included = (!included.is_empty()).then(|| Value::Array(included.into_values().collect()));
        if !self.format.included_last
            && let Some(included) = &included
        {
            document.insert("included".to_owned(), included.clone());
        }

        let mut meta = self.meta.clone();
        let mut links = self.links.clone();
        self.data.top_level(&mut meta, &mut links);
        if !links.is_empty() {
            document.insert("links".to_owned(), Value::Object(links));
        } else if self.data.keep_empty_links() {
            let empty = if self.format.empty_links_as_array {
                Value::Array(Vec::new())
            } else {
                Value::Object(links)
            };
            document.insert("links".to_owned(), empty);
        }
        if !meta.is_empty() || self.data.keep_empty_meta() {
            document.insert("meta".to_owned(), Value::Object(meta));
        }
        if self.format.included_last
            && let Some(included) = included
        {
            document.insert("included".to_owned(), included);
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

fn json_api_response(status: u16, body: &Value, encoding: Encoding) -> laravel::http::Response {
    use laravel::http::IntoResponse as _;

    let status = laravel::http::StatusCode::from_u16(status).unwrap_or(laravel::http::StatusCode::OK);
    let body = crate::encoding::to_vec(body, encoding);
    (status, [(laravel::http::header::CONTENT_TYPE, MEDIA_TYPE)], body).into_response()
}

impl<D: Document> laravel::http::IntoResponse for JsonApi<D> {
    fn into_response(self) -> laravel::http::Response {
        let encoding = self.format.encoding;
        let query = match &self.query {
            Some(query) => self.render(query),
            None => self.render(&DocumentQuery::parse(&request_query())),
        };
        match query {
            Ok(document) => json_api_response(D::STATUS, &document, encoding),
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
                encoding,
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
    let top = D::top_level_schema(generator);
    document
        .property("meta", top.meta, top.meta_required)
        .property("links", top.links, top.links_required)
}

impl<D: Document> DescribeResponse for JsonApi<D> {
    fn describe(context: &mut OperationContext<'_>) {
        let name = format!("{}{}Document", D::Resource::schema_name(), D::schema_suffix());
        let schema = if context.generator.has(&name) {
            Schema::reference(&name)
        } else {
            let schema = document_schema::<D>(context.generator);
            context.generator.define(name, schema)
        };
        let description = match D::STATUS {
            201 => "Created",
            _ => "Successful response",
        };
        context.response(D::STATUS, Response::new(description).with_content(MEDIA_TYPE, schema));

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

        D::describe(context);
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
