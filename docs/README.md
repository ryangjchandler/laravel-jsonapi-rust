# Documentation

Guides for Laravel JSON:API for Rust. If you're new, start with the introduction, then read the guides in order.

1. [Introduction](introduction.md): what the crate does, with a resource, a handler, and the response.
2. [Installation](installation.md): add the crate, register the `Api` provider, open the docs UI, and export the document.
3. [API resources](api-resources.md): plain JSON resources, like Laravel's `JsonResource`, with collections and paginators.
4. [JSON:API resources](resources.md): define resources and return them in JSON:API responses.
   - [Building resources from models](resources.md#building-resources-from-models)
   - [Responses](resources.md#responses)
   - [Response format](resources.md#response-format)
   - [Your own documents](resources.md#your-own-documents)
5. [Schemas from types](schemas.md): derive `ToSchema`, how validation rules map to JSON Schema, and overriding schemas.
6. [Documenting handlers](operations.md): what `#[operation]` reads from a handler's arguments and return type.
   - [Your own extractors and responses](operations.md#your-own-extractors-and-responses)
   - [How it works](operations.md#how-it-works)
   - [Limitations](operations.md#limitations)
7. [Configuration](configuration.md): every `Api` option, several API documents, and generating the document in tests.

For a complete application, see the [blog example](https://github.com/ryangjchandler/laravel-jsonapi-rust/tree/main/examples/blog).
