//! Generating the OpenAPI document from the application's routes, and serving it.

use std::sync::Arc;

use laravel::config::Config;
use laravel::container::{Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::{IntoMiddleware, IntoResponse, MiddlewareGroup, Response};
use laravel::routing::{RouteInfo, RouteTable};

use crate::describe::{self, OperationContext};
use crate::openapi::{
    OpenApi, Operation, Parameter, ParameterLocation, SecurityRequirement, SecurityScheme, Server, Tag,
};
use crate::schema::{SchemaGenerator, ToSchema};

type DocumentTransformer = dyn Fn(&mut OpenApi) + Send + Sync;
type OperationTransformer = dyn Fn(&RouteInfo, &mut Operation) + Send + Sync;
type RouteFilter = dyn Fn(&RouteInfo) -> bool + Send + Sync;

/// The documentation UI that [`Api`] serves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ui {
    /// [Stoplight Elements](https://stoplight.io/open-source/elements).
    #[default]
    Stoplight,
    /// [Scalar](https://scalar.com).
    Scalar,
    /// [Swagger UI](https://swagger.io/tools/swagger-ui/).
    SwaggerUi,
}

/// Where the documentation routes are served.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Exposure {
    /// Every environment except production, the default.
    #[default]
    NonProduction,
    /// Every environment, production included.
    Always,
    /// Nowhere: only the `api:export` command writes the document.
    Never,
}

/// The API documentation: what to document, how, and where to serve it.
///
/// `Api` is a service provider. Add it to your application, and it serves the documentation UI
/// at `/docs/api`, the OpenAPI document at `/docs/api.json`, and adds the `api:export` command:
///
/// ```no_run
/// use laravel::Application;
/// use laravel_jsonapi::Api;
///
/// Application::configure().with_providers(|providers| {
///     providers.add(Api::new().title("Blog API").version("1.0.0"));
/// });
/// ```
#[derive(Clone)]
pub struct Api {
    name: String,
    title: Option<String>,
    version: String,
    description: Option<String>,
    api_path: String,
    servers: Vec<Server>,
    ui_path: String,
    json_path: String,
    ui: Ui,
    canonical_url: Option<String>,
    exposure: Exposure,
    security: Option<(String, SecurityScheme)>,
    secure_all: bool,
    filter: Option<Arc<RouteFilter>>,
    document_transformers: Vec<Arc<DocumentTransformer>>,
    operation_transformers: Vec<Arc<OperationTransformer>>,
    tags: Vec<Tag>,
    middleware: MiddlewareGroup,
    format: Option<crate::Format>,
    without_wrapping: bool,
    /// The API paths of other documents nested under this one's, and every document's docs
    /// routes, which it leaves out.
    excluded: Vec<String>,
}

impl Default for Api {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Api {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Api")
            .field("name", &self.name)
            .field("title", &self.title)
            .field("version", &self.version)
            .field("api_path", &self.api_path)
            .field("ui_path", &self.ui_path)
            .field("json_path", &self.json_path)
            .field("ui", &self.ui)
            .field("canonical_url", &self.canonical_url)
            .field("exposure", &self.exposure)
            .field("format", &self.format)
            .finish_non_exhaustive()
    }
}

impl Api {
    /// The default documentation: every route under `/api`, served at `/docs/api`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            name: "default".to_owned(),
            title: None,
            version: "1.0.0".to_owned(),
            description: None,
            api_path: "/api".to_owned(),
            servers: Vec::new(),
            ui_path: "/docs/api".to_owned(),
            json_path: "/docs/api.json".to_owned(),
            ui: Ui::default(),
            canonical_url: None,
            exposure: Exposure::default(),
            security: None,
            secure_all: false,
            filter: None,
            document_transformers: Vec::new(),
            operation_transformers: Vec::new(),
            tags: Vec::new(),
            middleware: MiddlewareGroup::new(),
            format: None,
            without_wrapping: false,
            excluded: Vec::new(),
        }
    }

    /// Another API document, for use with [`Apis`]. It's served at `/docs/api/{name}` and
    /// `/docs/api/{name}.json`, and `api:export --api {name}` writes it.
    #[must_use]
    pub fn named(name: impl Into<String>) -> Self {
        let name = name.into();
        let mut api = Self::new();
        api.ui_path = normalize(&format!("/docs/api/{name}"));
        api.json_path = normalize(&format!("/docs/api/{name}.json"));
        api.name = name;
        api
    }

    /// The document's name: `default` for [`Api::new`], or the name given to [`Api::named`].
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The API's title. Defaults to the application's name followed by `API`.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The API's version. Defaults to `1.0.0`.
    #[must_use]
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// The API's description, which may use Markdown.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The path prefix of the routes to document. Defaults to `/api`, where Laravel serves the
    /// routes of `src/routes/api.rs`. Paths in the document are relative to it.
    #[must_use]
    pub fn api_path(mut self, path: impl Into<String>) -> Self {
        self.api_path = normalize(&path.into());
        self
    }

    /// Adds a server. Without servers, the document lists the application's URL followed by the
    /// API path.
    #[must_use]
    pub fn server(mut self, url: impl Into<String>, description: impl Into<String>) -> Self {
        self.servers.push(Server {
            url: url.into(),
            description: Some(description.into()),
        });
        self
    }

    /// Where the documentation UI is served. Defaults to `/docs/api`.
    #[must_use]
    pub fn ui_path(mut self, path: impl Into<String>) -> Self {
        self.ui_path = normalize(&path.into());
        self
    }

    /// Where the OpenAPI document is served. Defaults to `/docs/api.json`.
    #[must_use]
    pub fn json_path(mut self, path: impl Into<String>) -> Self {
        self.json_path = normalize(&path.into());
        self
    }

    /// The documentation UI. Defaults to Stoplight Elements.
    #[must_use]
    pub const fn ui(mut self, ui: Ui) -> Self {
        self.ui = ui;
        self
    }

    /// The documentation page's full URL, such as `https://example.com/docs/api`, for its
    /// `<link rel="canonical">`. Without it, the page has no canonical link.
    #[must_use]
    pub fn canonical_url(mut self, url: impl Into<String>) -> Self {
        self.canonical_url = Some(url.into());
        self
    }

    /// Where the documentation routes are served. Defaults to every environment but production.
    #[must_use]
    pub const fn expose(mut self, exposure: Exposure) -> Self {
        self.exposure = exposure;
        self
    }

    /// The security scheme of operations that require authentication: a handler that takes
    /// `Authenticated<U>`, or a route behind the `Authenticate` middleware.
    #[must_use]
    pub fn security(mut self, name: impl Into<String>, scheme: SecurityScheme) -> Self {
        self.security = Some((name.into(), scheme));
        self
    }

    /// Requires the security scheme on every operation, not only on those that require
    /// authentication.
    #[must_use]
    pub const fn secure_all(mut self) -> Self {
        self.secure_all = true;
        self
    }

    /// Documents only the routes `filter` accepts, instead of the routes under the API path.
    #[must_use]
    pub fn routes(mut self, filter: impl Fn(&RouteInfo) -> bool + Send + Sync + 'static) -> Self {
        self.filter = Some(Arc::new(filter));
        self
    }

    /// Adds a tag with a description. Operations are tagged after their handler's module.
    #[must_use]
    pub fn tag(mut self, name: impl Into<String>, description: impl Into<String>) -> Self {
        self.tags.push(Tag {
            name: name.into(),
            description: Some(description.into()),
        });
        self
    }

    /// Adds middleware to the documentation routes, such as caching headers or authentication.
    #[must_use]
    pub fn middleware(mut self, middleware: impl IntoMiddleware) -> Self {
        self.middleware = self.middleware.with(middleware);
        self
    }

    /// Sets the [`Format`](crate::Format) every `JsonApi` response starts from, such as
    /// `Format::php()`. It's applied when the provider registers, and responses can still
    /// override it.
    #[must_use]
    pub fn format(mut self, format: crate::Format) -> Self {
        self.format = Some(format);
        self
    }

    /// Stops wrapping [`JsonResource`](crate::JsonResource) responses in `data`, like Laravel's
    /// `JsonResource::withoutWrapping()`. It's applied to the whole application when the provider
    /// registers. See [`resource::without_wrapping`](crate::resource::without_wrapping).
    #[must_use]
    pub const fn without_wrapping(mut self) -> Self {
        self.without_wrapping = true;
        self
    }

    /// Changes the generated document, after everything else.
    #[must_use]
    pub fn transform(mut self, transform: impl Fn(&mut OpenApi) + Send + Sync + 'static) -> Self {
        self.document_transformers.push(Arc::new(transform));
        self
    }

    /// Changes each generated operation, with the route it documents.
    #[must_use]
    pub fn transform_operations(
        mut self,
        transform: impl Fn(&RouteInfo, &mut Operation) + Send + Sync + 'static,
    ) -> Self {
        self.operation_transformers.push(Arc::new(transform));
        self
    }

    /// Generates the document for these routes, listing `base_url` followed by the API path as
    /// the server when no servers are configured.
    #[must_use]
    pub fn generate(&self, routes: &RouteTable, app_name: &str, base_url: &str) -> OpenApi {
        let title = self.title.clone().unwrap_or_else(|| format!("{app_name} API"));
        let mut document = OpenApi::new(title, self.version.clone());
        document.info.description.clone_from(&self.description);
        document.servers = if self.servers.is_empty() {
            vec![Server {
                url: format!("{}{}", base_url.trim_end_matches('/'), self.prefix()),
                description: None,
            }]
        } else {
            self.servers.clone()
        };
        document.tags.clone_from(&self.tags);

        let mut generator = SchemaGenerator::new();
        let mut uses_security = false;
        for route in routes.iter().filter(|route| self.documents(route)) {
            let Some(path) = route.uri.strip_prefix(self.prefix()).map(|path| {
                let path = if path.is_empty() { "/" } else { path };
                openapi_path(path)
            }) else {
                continue;
            };
            let entry = describe::entry(&route.handler);
            if entry.is_some_and(|entry| entry.hidden) {
                continue;
            }

            for method in route.methods.iter().filter_map(|method| method_name(method)) {
                let mut operation = Operation::default();
                for name in path_parameters(&route.uri) {
                    operation.set_parameter(Parameter::new(
                        name,
                        ParameterLocation::Path,
                        crate::openapi::Schema::string(),
                    ));
                }
                let mut context = OperationContext::new(&mut operation, &mut generator);
                if let Some(entry) = entry {
                    (entry.describe)(&mut context);
                }
                let authenticated = context.authenticated || requires_authentication(route);
                if authenticated {
                    context.error(401, "Unauthenticated");
                }
                if requires_verified_email(route) {
                    context.error(403, "Your email address is not verified.");
                }
                if operation.responses.is_empty() {
                    operation.add_response("200", crate::openapi::Response::new("Successful response"));
                }

                if let Some((name, _)) = &self.security {
                    if authenticated || self.secure_all {
                        let mut requirement = SecurityRequirement::new();
                        requirement.insert(name.clone(), Vec::new());
                        operation.security = Some(vec![requirement]);
                        uses_security = true;
                    } else {
                        // Say outright that the operation is public.
                        operation.security = Some(Vec::new());
                    }
                }

                describe_identity(&mut operation, route, entry, method, &path);
                for transform in &self.operation_transformers {
                    transform(route, &mut operation);
                }
                // A transformer that removed `include` leaves nothing for the 400 to describe.
                if !operation.parameters.iter().any(|parameter| parameter.name == "include")
                    && operation
                        .responses
                        .get("400")
                        .is_some_and(|response| response.description == "Invalid include")
                {
                    operation.responses.shift_remove("400");
                }
                document
                    .paths
                    .entry(path.clone())
                    .or_default()
                    .operations
                    .insert(method.to_owned(), operation);
            }
        }

        if let Some((name, scheme)) = &self.security
            && uses_security
        {
            document
                .components
                .security_schemes
                .insert(name.clone(), scheme.clone());
        }
        document.components.schemas = generator.into_components();
        sort_tags(&mut document);

        for transform in &self.document_transformers {
            transform(&mut document);
        }
        document
    }

    /// Generates the document for a running application, from inside it, such as in a handler, a
    /// command, or a test that takes an `Application`.
    #[must_use]
    pub fn generate_for(&self, routes: &RouteTable, config: &Config) -> OpenApi {
        self.generate(routes, &config.app.name, &config.app.url)
    }

    fn prefix(&self) -> &str {
        if self.api_path == "/" { "" } else { &self.api_path }
    }

    fn documents(&self, route: &RouteInfo) -> bool {
        if route.uri == self.ui_path || route.uri == self.json_path {
            return false;
        }
        match &self.filter {
            Some(filter) => filter(route),
            None => {
                let under = |prefix: &str| route.uri == prefix || route.uri.starts_with(&format!("{prefix}/"));
                under(self.prefix()) && !self.excluded.iter().any(|prefix| under(prefix))
            }
        }
    }
}

impl ServiceProvider for Api {
    fn register(&self, app: &mut Registrar) {
        Apis::new().with(self.clone()).register(app);
    }
}

/// Several API documents, such as `/api/v1` and `/api/v2`, or a public and an internal API.
///
/// Each document has its own routes, options, and docs UI. Add them with [`Api::named`]:
///
/// ```no_run
/// use laravel::Application;
/// use laravel_jsonapi::{Api, Apis};
///
/// Application::configure().with_providers(|providers| {
///     providers.add(
///         Apis::new()
///             .with(Api::new().title("Blog API"))
///             .with(Api::named("admin").title("Admin API").api_path("/api/admin")),
///     );
/// });
/// ```
///
/// A document leaves out the routes of another document whose API path is nested under its own,
/// so the default document above doesn't list the `/api/admin` routes. A document with its own
/// [`routes`](Api::routes) filter documents exactly the routes the filter accepts.
#[derive(Debug, Clone, Default)]
pub struct Apis {
    apis: Vec<Api>,
}

impl Apis {
    /// No documents yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a document.
    #[must_use]
    pub fn with(mut self, api: Api) -> Self {
        self.apis.push(api);
        self
    }

    /// The document with this name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Api> {
        self.apis.iter().find(|api| api.name == name)
    }

    /// Every document, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &Api> {
        self.apis.iter()
    }
}

impl ServiceProvider for Apis {
    fn register(&self, app: &mut Registrar) {
        assert!(!self.apis.is_empty(), "`Apis` needs at least one `Api`");
        for (index, api) in self.apis.iter().enumerate() {
            for other in &self.apis[index + 1..] {
                assert!(
                    api.name != other.name,
                    "two API documents are named `{}`; give one a different name with `Api::named`",
                    api.name
                );
                for path in [&api.ui_path, &api.json_path] {
                    assert!(
                        *path != other.ui_path && *path != other.json_path,
                        "the `{}` and `{}` API documents are both served at `{path}`",
                        api.name,
                        other.name
                    );
                }
            }
        }

        // The format is the application's, not a document's.
        let mut formats = self.apis.iter().filter_map(|api| api.format);
        if let Some(format) = formats.next() {
            assert!(
                formats.all(|other| other == format),
                "API documents set different response formats; set `format` on one of them"
            );
            crate::format::set_default(format);
        }
        if self.apis.iter().any(|api| api.without_wrapping) {
            crate::resource::without_wrapping();
        }

        let prefixes: Vec<String> = self.apis.iter().map(|api| api.prefix().to_owned()).collect();
        let docs: Vec<String> = self
            .apis
            .iter()
            .flat_map(|api| [api.ui_path.clone(), api.json_path.clone()])
            .collect();
        let mut apis = self.apis.clone();
        for api in apis.iter_mut().filter(|api| api.filter.is_none()) {
            let nested = format!("{}/", api.prefix());
            api.excluded = prefixes
                .iter()
                .filter(|prefix| prefix.starts_with(&nested))
                .chain(&docs)
                .cloned()
                .collect();
        }

        // `Inject<Api>` resolves the first document, as it did before there could be several.
        app.instance(apis[0].clone());
        app.instance(Self { apis: apis.clone() });
        app.commands().add::<crate::command::ExportApi>();

        let production = app.config().app.env.is_production();
        for api in apis {
            let served = match api.exposure {
                Exposure::Always => true,
                Exposure::NonProduction => !production,
                Exposure::Never => false,
            };
            if !served {
                continue;
            }
            let api = Arc::new(api);
            let middleware = api.middleware.clone();
            app.routing().routes(move |route| {
                route.middleware(middleware).group(|route| {
                    let (ui_api, json_api) = (api.clone(), api.clone());
                    route.get(&api.ui_path, move || async move { ui_response(&ui_api) });
                    route.get(&api.json_path, move || async move { document_response(&json_api) });
                });
            });
        }
    }
}

/// `GET /docs/api`: the documentation UI, after a summary of the document in plain HTML for
/// search engines and crawlers that don't run JavaScript.
pub async fn ui(api: Inject<Api>) -> Response {
    ui_response(&api)
}

/// `GET /docs/api.json`: the OpenAPI document.
pub async fn document(api: Inject<Api>) -> Response {
    document_response(&api)
}

fn ui_response(api: &Api) -> Response {
    let document = current_document(api);
    (
        [(laravel::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        crate::ui::page(api.ui, &document, &api.json_path, api.canonical_url.as_deref()),
    )
        .into_response()
}

fn document_response(api: &Api) -> Response {
    (
        [(laravel::http::header::CONTENT_TYPE, "application/json")],
        current_document(api).to_json(),
    )
        .into_response()
}

fn current_document(api: &Api) -> OpenApi {
    use laravel_core::context::{Context, Internals as _};

    Context::with_current(|context| {
        let base_url = laravel::url::to("/");
        api.generate(context.part::<RouteTable>(), &context.config().app.name, &base_url)
    })
    .expect("a handler runs inside the application")
}

fn normalize(path: &str) -> String {
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        format!("/{trimmed}")
    }
}

fn method_name(method: &str) -> Option<&'static str> {
    Some(match method {
        "GET" => "get",
        "POST" => "post",
        "PUT" => "put",
        "PATCH" => "patch",
        "DELETE" => "delete",
        "OPTIONS" => "options",
        // `HEAD` repeats `GET`, and `ANY` has no single operation to document.
        _ => return None,
    })
}

/// The route's parameter names, in order: `{post}`, `{post?}`, `{*rest}`, and `{post:slug}` all
/// name `post`.
fn path_parameters(uri: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = uri;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else { break };
        let inner = &rest[start + 1..start + end];
        let name = inner.trim_start_matches('*').trim_end_matches('?');
        let name = name.split(':').next().unwrap_or(name);
        if !name.is_empty() {
            names.push(name.to_owned());
        }
        rest = &rest[start + end + 1..];
    }
    names
}

/// The URI with every parameter written as OpenAPI's `{name}`.
fn openapi_path(uri: &str) -> String {
    let mut path = String::with_capacity(uri.len());
    let mut rest = uri;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else { break };
        path.push_str(&rest[..start]);
        let inner = &rest[start + 1..start + end];
        let name = inner.trim_start_matches('*').trim_end_matches('?');
        let name = name.split(':').next().unwrap_or(name);
        path.push('{');
        path.push_str(name);
        path.push('}');
        rest = &rest[start + end + 1..];
    }
    path.push_str(rest);
    path
}

fn requires_authentication(route: &RouteInfo) -> bool {
    route.middleware.iter().any(|middleware| {
        let name = middleware.rsplit("::").next().unwrap_or(middleware);
        name == "Authenticate" || name.starts_with("Authenticate<") || name == "auth"
    })
}

fn requires_verified_email(route: &RouteInfo) -> bool {
    route.middleware.iter().any(|middleware| {
        let name = middleware.rsplit("::").next().unwrap_or(middleware);
        name == "RequireVerifiedEmail" || name == "verified"
    })
}

/// Sets the operation's tags, ID, and summary from the handler, keeping what the handler's
/// `#[operation]` attribute set.
fn describe_identity(
    operation: &mut Operation,
    route: &RouteInfo,
    entry: Option<&describe::OperationEntry>,
    method: &str,
    path: &str,
) {
    let segments: Vec<&str> = route.handler.split("::").collect();
    let is_handler = !route.handler.contains(' ') && !route.handler.contains("{{closure}}") && segments.len() > 1;
    let function = segments.last().copied().unwrap_or_default();
    let module = segments
        .iter()
        .rev()
        .skip(1)
        .find(|segment| !matches!(**segment, "handlers" | "http" | "api" | "controllers"))
        .copied();

    if let Some(entry) = entry {
        operation.tags = entry.tags.iter().map(|tag| (*tag).to_owned()).collect();
        operation.summary = entry.summary.map(str::to_owned);
        operation.description = entry.description.map(str::to_owned);
        operation.operation_id = entry.operation_id.map(str::to_owned);
        operation.deprecated |= entry.deprecated;
    }

    if operation.tags.is_empty() {
        let tag = match module {
            Some(module) if is_handler => title_case(module),
            _ => path
                .trim_start_matches('/')
                .split('/')
                .find(|segment| !segment.is_empty() && !segment.starts_with('{'))
                .map_or_else(|| "Default".to_owned(), title_case),
        };
        operation.tags.push(tag);
    }
    if operation.operation_id.is_none() {
        operation.operation_id = Some(match module {
            Some(module) if is_handler => format!("{module}.{function}"),
            _ => format!(
                "{method}{}",
                path.split(['/', '{', '}', '-', '.'])
                    .filter(|part| !part.is_empty())
                    .map(title_case)
                    .collect::<String>()
            ),
        });
    }
    if operation.summary.is_none() && is_handler {
        operation.summary = Some(sentence_case(function));
    }
}

fn title_case(text: &str) -> String {
    text.split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `index` becomes `List`, `store` becomes `Create`, and `mark_as_read` becomes `Mark as read`.
fn sentence_case(function: &str) -> String {
    let words = match function {
        "index" => "list",
        "show" => "show",
        "store" => "create",
        "update" => "update",
        "destroy" => "delete",
        other => other,
    };
    let text = words.replace('_', " ");
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Lists each tag the operations use once, keeping configured tags first.
fn sort_tags(document: &mut OpenApi) {
    let mut seen: Vec<String> = document.tags.iter().map(|tag| tag.name.clone()).collect();
    for item in document.paths.values() {
        for operation in item.operations.values() {
            for tag in &operation.tags {
                if !seen.contains(tag) {
                    seen.push(tag.clone());
                    document.tags.push(Tag {
                        name: tag.clone(),
                        description: None,
                    });
                }
            }
        }
    }
}

/// The schema of a type, with every component it refers to, for checking a type's schema in a
/// test or printing it.
#[must_use]
pub fn schema_of<T: ToSchema>() -> (
    crate::openapi::Schema,
    indexmap::IndexMap<String, crate::openapi::Schema>,
) {
    let mut generator = SchemaGenerator::new();
    let schema = generator.subschema::<T>();
    (schema, generator.into_components())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_are_named_without_their_modifiers() {
        assert_eq!(
            path_parameters("/posts/{post:slug}/files/{*path}/{page?}"),
            ["post", "path", "page"]
        );
        assert_eq!(
            openapi_path("/posts/{post:slug}/files/{*path}/{page?}"),
            "/posts/{post}/files/{path}/{page}"
        );
    }

    #[test]
    fn summaries_read_like_actions() {
        assert_eq!(sentence_case("index"), "List");
        assert_eq!(sentence_case("mark_as_read"), "Mark as read");
        assert_eq!(title_case("blog_posts"), "Blog Posts");
    }
}
