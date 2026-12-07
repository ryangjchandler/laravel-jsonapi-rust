//! `Api::format` sets the process-wide default, so these tests run in their own binary.

use laravel::Application;
use laravel::testing::prelude::*;
use laravel_jsonapi::{Api, Format, JsonApi, JsonApiResource, Relationship};

#[derive(JsonApiResource)]
#[jsonapi(type = "countries")]
struct CountryResource {
    #[jsonapi(id)]
    code: String,
    name: String,
}

#[derive(JsonApiResource)]
#[jsonapi(type = "airports")]
struct AirportResource {
    #[jsonapi(id)]
    ident: String,
    name: String,
    elevation: f64,
    country: Relationship<CountryResource>,
}

fn airports() -> JsonApi<Vec<AirportResource>> {
    JsonApi::new(vec![AirportResource {
        ident: "LSZH".into(),
        name: "Zürich Airport".into(),
        elevation: 1416.0,
        country: Relationship::loaded(CountryResource {
            code: "CH".into(),
            name: "Switzerland".into(),
        }),
    }])
    .link("self", "/api/airports")
    .meta("count", 1)
}

async fn index() -> JsonApi<Vec<AirportResource>> {
    airports()
}

async fn standard() -> JsonApi<Vec<AirportResource>> {
    airports().format(Format::new())
}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(Api::new().format(Format::php()));
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/airports", index);
                route.get("/airports/standard", standard);
            });
        })
        .create()
}

#[laravel::test(app = app)]
async fn the_api_format_applies_to_every_response(app: Application) {
    let response = app.get("/api/airports?fields[airports]=name&include=country").await;
    response.assert_ok();
    // PHP's encoding, `id` first, the relationship kept despite `fields`, and `included` last.
    assert_eq!(
        response.text(),
        concat!(
            r#"{"data":[{"id":"LSZH","type":"airports","attributes":{"name":"Z\u00fcrich Airport"},"#,
            r#""relationships":{"country":{"data":{"type":"countries","id":"CH"}}}}],"#,
            r#""links":{"self":"\/api\/airports"},"meta":{"count":1},"#,
            r#""included":[{"id":"CH","type":"countries","attributes":{"name":"Switzerland"}}]}"#,
        )
    );
}

#[laravel::test(app = app)]
async fn a_response_can_override_the_api_format(app: Application) {
    let response = app.get("/api/airports/standard?fields[airports]=name").await;
    response.assert_ok();
    assert_eq!(
        response.text(),
        concat!(
            r#"{"data":[{"type":"airports","id":"LSZH","attributes":{"name":"Zürich Airport"}}],"#,
            r#""links":{"self":"/api/airports"},"meta":{"count":1}}"#,
        )
    );
}
