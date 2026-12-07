use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::prelude::*;

use crate::models::User;

/// Authenticates API requests by the `Authorization: Bearer <token>` header.
///
/// A real application stores a hash of each token, as Laravel's authentication guide shows.
#[singleton]
pub struct ApiTokens;

impl RequestGuard for ApiTokens {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return Ok(None);
        };
        User::first_where(User::api_token.eq(token.to_owned())).await
    }
}
