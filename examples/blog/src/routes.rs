use laravel::auth::Authenticate;
use laravel::prelude::*;

use crate::http::guards::ApiTokens;
use crate::http::handlers::{posts, users};

/// `src/routes/api.rs` in a full application: every route here is under `/api`.
pub fn api(route: &mut Router) {
    route.get("/posts", posts::index);
    route.get("/posts/{post}", posts::show);
    route.get("/feed", posts::feed);
    route.get("/latest", posts::latest);

    route.middleware(Authenticate::via::<ApiTokens>()).group(|route| {
        route.get("/me", users::me);
        route.post("/posts", posts::store);
        route.patch("/posts/{post}", posts::update);
        route.delete("/posts/{post}", posts::destroy);
    });
}
