# Pagination

- [Introduction](#introduction)
- [Paginating Resources](#paginating-resources)
- [Simple Pagination](#simple-pagination)
- [Cursor Pagination](#cursor-pagination)
- [The Generated Documentation](#the-generated-documentation)

## Introduction

Pass any of Laravel Rust's paginators to a resource's `collection` method, and the document gets the page's state in its `meta` and `links`. The operation is documented with the paginator's query parameter, so clients know how to ask for the next page.

## Paginating Resources

`paginate` counts the results, so the document knows the last page:

```rust
/// List posts
#[operation]
pub async fn index() -> laravel::Result<JsonApi<Paginator<PostResource>>> {
    let posts = Post::query().with(Post::user).paginate(15).await?;

    Ok(PostResource::collection(posts))
}
```

The document has `meta.page` with the page numbers, and `first`, `last`, `prev`, and `next` links. Clients ask for a page with `?page=2`.

## Simple Pagination

`simple_paginate` doesn't count the results, which is faster on large tables. The document has `meta.page` with `currentPage` and `perPage`, and `first`, `prev`, and `next` links:

```rust
pub async fn index() -> laravel::Result<JsonApi<SimplePaginator<PostResource>>> {
    let posts = Post::query().simple_paginate(15).await?;

    Ok(PostResource::collection(posts))
}
```

## Cursor Pagination

`cursor_paginate` pages by a cursor instead of a page number, which stays stable while rows are added. `collection` turns its `CursorPaginator` into a `CursorPage`:

```rust
pub async fn index() -> laravel::Result<JsonApi<CursorPage<PostResource>>> {
    let posts = Post::query().order_by(Post::id.desc()).cursor_paginate(15).await?;

    Ok(PostResource::collection(posts))
}
```

The document has `meta` with `path`, `per_page`, `next_cursor`, and `prev_cursor`, and `prev` and `next` links. Clients ask for the next page with `?cursor=...`.

> [!NOTE]
> `CursorPage` needs the crate's `database` feature.

## The Generated Documentation

Each paginator documents its query parameter and the shape of its `meta` and `links`:

| Paginator | Meta | Links | Parameter |
| --- | --- | --- | --- |
| `Paginator` | `meta.page` | `first`, `last`, `prev`, `next` | `page` |
| `SimplePaginator` | `meta.page`, with `currentPage` and `perPage` | `first`, `prev`, `next` | `page` |
| `CursorPage` | `path`, `per_page`, `next_cursor`, `prev_cursor` | `prev`, `next` | `cursor` |

Each also gets its own document schema, such as `PostResourcePageDocument`. For a page type your application builds itself, see [custom documents](../extending.md#custom-documents).
