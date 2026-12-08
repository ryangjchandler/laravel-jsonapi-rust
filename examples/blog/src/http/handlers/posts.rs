use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::pagination::{Paginator, SimplePaginator};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use laravel_jsonapi::{CursorPage, JsonApi, ToSchema, operation};

use crate::http::resources::PostResource;
use crate::models::{Comment, Post, Status, User};

#[laravel::query]
#[derive(ToSchema)]
pub struct PostFilters {
    /// Only posts with this status.
    pub status: Option<Status>,
    /// How many posts each page holds.
    #[default = 15]
    #[validate(between(1, 100))]
    pub per_page: u64,
}

/// List posts
///
/// Returns posts newest first, a page at a time.
#[operation]
pub async fn index(Query(filters): Query<PostFilters>) -> laravel::Result<JsonApi<Paginator<PostResource>>> {
    let mut query = Post::query()
        .with((Post::user, Post::comments.with(Comment::user)))
        .order_by(Post::id.desc());
    if let Some(status) = filters.status {
        query = query.filter(Post::status.eq(status));
    }
    let posts = query.paginate(filters.per_page).await?;

    Ok(JsonApi::new(PostResource::collection(posts)))
}

/// The post feed
///
/// The newest posts, two at a time, for infinite scrolling.
#[operation]
pub async fn feed() -> laravel::Result<JsonApi<CursorPage<PostResource>>> {
    let posts = Post::query().order_by(Post::id.desc()).cursor_paginate(2).await?;

    Ok(JsonApi::new(PostResource::collection(posts)))
}

/// The latest posts
///
/// The newest posts, two at a time, without counting every post.
#[operation]
pub async fn latest() -> laravel::Result<JsonApi<SimplePaginator<PostResource>>> {
    let posts = Post::query().order_by(Post::id.desc()).simple_paginate(2).await?;

    Ok(JsonApi::new(PostResource::collection(posts)))
}

/// Show a post
#[operation]
pub async fn show(mut post: Post) -> laravel::Result<JsonApi<PostResource>> {
    post.load((Post::user, Post::comments.with(Comment::user))).await?;

    Ok(JsonApi::new(PostResource::from(&post)))
}

#[laravel::input(fills = Post)]
#[derive(ToSchema)]
#[validate(authenticated)]
pub struct StorePost {
    /// The post's title.
    #[validate(required, max_length(255))]
    pub title: String,
    /// The post's body, in Markdown.
    #[validate(required)]
    pub body: String,
    pub status: Status,
}

/// Create a post
///
/// The authenticated user becomes the post's author.
#[operation]
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StorePost>,
) -> laravel::Result<JsonApi<PostResource, 201>> {
    let published_at = (input.status == Status::Published).then(laravel::now);
    let mut post = create!(Post {
        user: &user,
        published_at,
        ..input
    })
    .await?;
    post.load(Post::user).await?;

    Ok(JsonApi::created(PostResource::from(&post)))
}

#[laravel::input(fills = Post)]
#[derive(ToSchema)]
#[validate(authenticated)]
pub struct UpdatePost {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    #[validate(required)]
    pub body: Sometimes<String>,
    pub status: Sometimes<Status>,
}

/// Update a post
///
/// Changes only the fields the request sends.
#[operation(authorizes)]
pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut post: Post,
    Valid(input): Valid<UpdatePost>,
) -> laravel::Result<JsonApi<PostResource>> {
    laravel::abort_unless(post.user_id == user.id, 403)?;
    update!(post { ..input }).await?;

    Ok(JsonApi::new(PostResource::from(&post)))
}

/// Delete a post
#[operation(authorizes)]
pub async fn destroy(Authenticated(user): Authenticated<User>, post: Post) -> laravel::Result<NoContent> {
    laravel::abort_unless(post.user_id == user.id, 403)?;
    post.delete().await?;

    Ok(NoContent)
}
