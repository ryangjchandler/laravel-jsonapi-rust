use laravel::prelude::*;
use laravel_jsonapi::{JsonApi, operation};

use crate::http::resources::UserResource;
use crate::models::User;

/// The authenticated user
///
/// Returns the user the API token belongs to, with their email address.
#[operation]
pub async fn me(Authenticated(user): Authenticated<User>) -> JsonApi<UserResource> {
    JsonApi::new(UserResource::for_viewer(&user, Some(user.id)))
}
