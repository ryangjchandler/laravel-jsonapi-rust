//! The API's JSON:API resources: what each model looks like to clients.

use laravel::time::Timestamp;
use laravel_jsonapi::{JsonApiResource, Relationship, When};

use crate::models::{Comment, Post, Status, User};

/// A person who writes posts and comments.
#[derive(JsonApiResource)]
#[jsonapi(type = "users")]
pub struct UserResource {
    pub id: i64,
    pub name: String,
    /// Only shown to the user themselves.
    pub email: When<String>,
}

impl UserResource {
    /// The user, with their email when `viewer` is the same user.
    pub fn for_viewer(user: &User, viewer: Option<i64>) -> Self {
        Self {
            id: user.id,
            name: user.name.clone(),
            email: When::when(viewer == Some(user.id), || user.email.clone()),
        }
    }
}

impl From<&User> for UserResource {
    fn from(user: &User) -> Self {
        Self::for_viewer(user, None)
    }
}

/// A comment on a post.
#[derive(JsonApiResource)]
pub struct CommentResource {
    pub id: i64,
    pub body: String,
    pub created_at: Timestamp,
    /// Who wrote the comment.
    pub author: Relationship<UserResource>,
}

impl From<&Comment> for CommentResource {
    fn from(comment: &Comment) -> Self {
        Self {
            id: comment.id,
            body: comment.body.clone(),
            created_at: comment.created_at,
            author: Relationship::when_loaded(comment.user.try_loaded().map(UserResource::from)),
        }
    }
}

/// A blog post.
#[derive(JsonApiResource)]
#[jsonapi(links = PostResource::links)]
pub struct PostResource {
    pub id: i64,
    /// The post's title.
    pub title: String,
    /// The post's body, in Markdown.
    pub body: String,
    pub status: Status,
    /// When the post went live, or `null` for a draft.
    pub published_at: Option<Timestamp>,
    /// Who wrote the post.
    pub author: Relationship<UserResource>,
    /// The post's comments, oldest first.
    pub comments: Relationship<Vec<CommentResource>>,
}

impl PostResource {
    fn links(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut links = serde_json::Map::new();
        links.insert(
            "self".into(),
            laravel::url::to(&format!("/api/posts/{}", self.id)).into(),
        );
        links
    }
}

impl From<&Post> for PostResource {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.title.clone(),
            body: post.body.clone(),
            status: post.status,
            published_at: post.published_at,
            author: Relationship::when_loaded(post.user.try_loaded().map(UserResource::from)),
            comments: Relationship::when_loaded(post.comments.try_loaded().map(CommentResource::collection)),
        }
    }
}

impl From<Post> for PostResource {
    fn from(post: Post) -> Self {
        Self::from(&post)
    }
}
