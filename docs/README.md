# Documentation

Guides for Laravel JSON:API for Rust. If you're new, start with installation, then read the guides in order.

1. [Installation](installation.md): add the crate, register the `Api` provider, open the docs UI, and export the document.
2. [JSON:API resources](resources.md): define resources and return them in JSON:API responses.
   - [Building resources from models](resources.md#building-resources-from-models)
   - [Responses](resources.md#responses)
   - [Response format](resources.md#response-format)
   - [Your own documents](resources.md#your-own-documents)
3. [Schemas from types](schemas.md): derive `ToSchema`, how validation rules map to JSON Schema, and overriding schemas.
4. [Documenting handlers](operations.md): what `#[operation]` reads from a handler's arguments and return type.
   - [Your own extractors and responses](operations.md#your-own-extractors-and-responses)
   - [How it works](operations.md#how-it-works)
   - [Limitations](operations.md#limitations)
5. [Configuration](configuration.md): every `Api` option, and generating the document in tests.

For a complete application, see the [blog example](../examples/blog).
