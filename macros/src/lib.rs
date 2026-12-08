//! Procedural macros for `laravel-jsonapi`. Use them through that crate.

extern crate proc_macro;

mod attrs;
mod json_resource;
mod operation;
mod resource;
mod to_schema;

use proc_macro::TokenStream;
use syn::{DeriveInput, ItemFn, parse_macro_input};

#[proc_macro_derive(ToSchema, attributes(jsonapi, schema, serde, validate))]
pub fn derive_to_schema(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    to_schema::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro_derive(JsonApiResource, attributes(jsonapi, schema, validate))]
pub fn derive_json_api_resource(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    resource::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro_derive(JsonResource, attributes(resource, schema, serde, validate))]
pub fn derive_json_resource(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    json_resource::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro_attribute]
pub fn operation(args: TokenStream, input: TokenStream) -> TokenStream {
    let options = parse_macro_input!(args as operation::Options);
    let function = parse_macro_input!(input as ItemFn);
    operation::expand(options, function)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
