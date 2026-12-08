//! `#[derive(JsonResource)]`: a plain API resource, like Laravel's `JsonResource`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr};

use crate::attrs::{SchemaAttrs, SerdeContainer, SerdeField, last_segment, rename};

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let message = "`JsonResource` goes on a struct with named fields";
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(&input.generics, "a resource can't be generic"));
    }
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(ident, message));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(ident, message));
    };

    let container = SerdeContainer::parse(&input.attrs);

    // `#[resource(wrap = "user")]` or `#[resource(wrap = None)]`, like Laravel's `$wrap`.
    let mut wrap = None;
    for attr in input.attrs.iter().filter(|attr| attr.path().is_ident("resource")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("wrap") {
                let value = meta.value()?;
                if value.peek(LitStr) {
                    let key = value.parse::<LitStr>()?.value();
                    wrap = Some(quote!(::core::option::Option::Some(#key)));
                } else {
                    let none = value.parse::<syn::Ident>()?;
                    if none != "None" {
                        return Err(syn::Error::new_spanned(
                            none,
                            "`wrap` takes a key, such as `\"user\"`, or `None`",
                        ));
                    }
                    wrap = Some(quote!(::core::option::Option::None));
                }
            } else {
                return Err(meta.error("unknown `resource` option: expected `wrap = \"..\"` or `wrap = None`"));
            }
            Ok(())
        })?;
    }
    let wrap = wrap.map(|wrap| {
        quote! {
            fn __wrap() -> ::core::option::Option<::core::option::Option<&'static str>> {
                ::core::option::Option::Some(#wrap)
            }
        }
    });
    let mut entries = Vec::new();
    for field in &fields.named {
        let serde = SerdeField::parse(&field.attrs);
        let schema = SchemaAttrs::parse(&field.attrs)?;
        if serde.skip || serde.skip_serializing || schema.skip {
            continue;
        }
        if serde.flatten {
            return Err(syn::Error::new_spanned(
                field,
                "`JsonResource` doesn't support `#[serde(flatten)]`",
            ));
        }
        let member = field.ident.as_ref().expect("named field");
        let rust_name = member.to_string().trim_start_matches("r#").to_owned();
        let name = serde
            .rename
            .clone()
            .unwrap_or_else(|| rename(&rust_name, container.rename_all.as_deref(), false));
        let entry = quote!(__map.serialize_entry(#name, &self.#member)?;);
        // `When::Missing` leaves the key out, like Laravel's `when`.
        entries.push(if last_segment(&field.ty).as_deref() == Some("When") {
            quote!(if !self.#member.is_missing() { #entry })
        } else {
            entry
        });
    }

    let to_schema = crate::to_schema::expand(input.clone())?;
    let private = quote!(::laravel_jsonapi::__private);

    Ok(quote! {
        #to_schema

        #[automatically_derived]
        impl #private::serde::Serialize for #ident {
            fn serialize<__S: #private::serde::Serializer>(&self, serializer: __S) -> ::core::result::Result<__S::Ok, __S::Error> {
                use #private::serde::ser::SerializeMap as _;
                let mut __map = serializer.serialize_map(::core::option::Option::None)?;
                #(#entries)*
                __map.end()
            }
        }

        #[automatically_derived]
        impl ::laravel_jsonapi::JsonResource for #ident {
            #wrap
        }

        #[automatically_derived]
        impl #ident {
            /// Converts models into this resource with its `From<&Model>` implementation and
            /// returns the response, like Laravel's `PostResource::collection($posts)`. A
            /// paginator stays a paginator of the same kind; a `Vec` or slice becomes a `Vec`.
            /// Chain `.additional(..)` onto it, or take the resources with `.into_inner()`.
            #[allow(dead_code)]
            pub fn collection<__C: ::laravel_jsonapi::IntoResources<Self>>(models: __C) -> ::laravel_jsonapi::ResourceResponse<__C::Output> {
                ::laravel_jsonapi::ResourceResponse::new(::laravel_jsonapi::IntoResources::into_resources(models))
            }

            /// Converts a model into this resource with its `From<&Model>` implementation, like
            /// Laravel's `PostResource::make($post)`. Pass `Created(&post)`, with
            /// `laravel::http::Created`, for a `ResourceResponse<Created<Self>>` response, with status 201.
            #[allow(dead_code)]
            pub fn make<__M: ::laravel_jsonapi::IntoResource<Self>>(model: __M) -> __M::Output {
                ::laravel_jsonapi::IntoResource::into_resource(model)
            }
        }

        #[automatically_derived]
        impl #private::CreatedResponse for #ident {
            type Created = ::laravel_jsonapi::ResourceResponse<::laravel_jsonapi::prelude::Created<Self>>;

            fn created(self) -> Self::Created {
                ::laravel_jsonapi::ResourceResponse::new(::laravel_jsonapi::prelude::Created(self))
            }
        }

        #[automatically_derived]
        impl #private::IntoResponse for #ident {
            fn into_response(self) -> #private::Response {
                #private::IntoResponse::into_response(::laravel_jsonapi::ResourceResponse::new(self))
            }
        }

        #[automatically_derived]
        impl ::laravel_jsonapi::DescribeResponse for #ident {
            fn describe(context: &mut ::laravel_jsonapi::OperationContext<'_>) {
                <::laravel_jsonapi::ResourceResponse<Self> as ::laravel_jsonapi::DescribeResponse>::describe(context);
            }
        }
    })
}
