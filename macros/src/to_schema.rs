//! `#[derive(ToSchema)]`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Data, DeriveInput, Fields, GenericParam, Generics, Meta, Token, parse_quote};

use crate::attrs::{SchemaAttrs, SerdeContainer, SerdeField, docs, last_segment, rename, validation};

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let container = SerdeContainer::parse(&input.attrs);
    let schema_attrs = SchemaAttrs::parse(&input.attrs)?;
    let ident = &input.ident;
    let generics = bounded(input.generics.clone());
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let description = schema_attrs.description.clone().or_else(|| docs(&input.attrs));
    let set_description = description.map(|text| {
        quote!(if __schema.description.is_none() { __schema.description = ::core::option::Option::Some(#text.to_owned()); })
    });

    let transparent = container.transparent
        || matches!(&input.data, Data::Struct(data) if matches!(&data.fields, Fields::Unnamed(f) if f.unnamed.len() == 1));

    let body = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) if container.transparent => {
                let field = fields
                    .named
                    .iter()
                    .find(|field| !SerdeField::parse(&field.attrs).skip)
                    .ok_or_else(|| syn::Error::new_spanned(ident, "a transparent struct needs a field"))?;
                let ty = &field.ty;
                quote!(generator.subschema::<#ty>())
            }
            Fields::Named(fields) => {
                let statements = named_fields(fields.named.iter(), container.rename_all.as_deref())?;
                quote!({
                    let mut __object = ::laravel_jsonapi::openapi::Schema::object();
                    #statements
                    __object
                })
            }
            Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                let ty = &fields.unnamed[0].ty;
                quote!(generator.subschema::<#ty>())
            }
            Fields::Unnamed(fields) => tuple(fields.unnamed.iter().map(|field| &field.ty)),
            Fields::Unit => quote!(::laravel_jsonapi::openapi::Schema::null()),
        },
        Data::Enum(data) => enumeration(data, &container)?,
        Data::Union(_) => {
            return Err(syn::Error::new_spanned(
                ident,
                "`ToSchema` can't be derived for a union",
            ));
        }
    };

    let name = if schema_attrs.inline || transparent || !input.generics.params.is_empty() {
        quote!(::core::option::Option::None)
    } else {
        let name = schema_attrs
            .name
            .clone()
            .or(container.rename.clone())
            .unwrap_or_else(|| ident.to_string());
        quote!(::core::option::Option::Some(::std::borrow::Cow::Borrowed(#name)))
    };

    let relationships = match &input.data {
        Data::Struct(data) if !container.transparent => match &data.fields {
            Fields::Named(fields) => relationships(fields.named.iter(), container.rename_all.as_deref())?,
            _ => None,
        },
        _ => None,
    };

    let describe_input = input_access(&input.attrs).map(|access| {
        quote! {
            fn __describe_input(context: &mut ::laravel_jsonapi::OperationContext<'_>) {
                #access
            }
        }
    });

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::laravel_jsonapi::ToSchema for #ident #ty_generics #where_clause {
            #describe_input
            #relationships

            fn schema_name() -> ::core::option::Option<::std::borrow::Cow<'static, str>> {
                #name
            }

            #[allow(unused_mut, unused_variables)]
            fn schema(generator: &mut ::laravel_jsonapi::SchemaGenerator) -> ::laravel_jsonapi::openapi::Schema {
                let mut __schema: ::laravel_jsonapi::openapi::Schema = #body;
                #set_description
                __schema
            }
        }
    })
}

/// What the struct's `#[validate(authenticated)]` or `#[validate(authorize(..))]` setting adds to
/// an operation that takes it as a validated input: a `401` or a `403`.
fn input_access(attrs: &[syn::Attribute]) -> Option<TokenStream> {
    let mut code = None;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("validate")) {
        let Ok(settings) = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated) else {
            continue;
        };
        for setting in &settings {
            if setting.path().is_ident("authenticated") {
                code = Some(quote!(context.requires_authentication();));
            } else if setting.path().is_ident("authorize") {
                // A policy denies guests with a `403` too, so the operation stays public.
                code = Some(quote!(context.error(403, "This action is unauthorized.");));
            }
        }
    }
    code
}

/// `__relationships` for the fields marked `#[jsonapi(relationship = PostResource)]`, which a
/// `JsonApiRequest` reads from `data.relationships` even when its resource has no relationship
/// of that name. A `Vec` field holds many IDs.
fn relationships<'a>(
    fields: impl Iterator<Item = &'a syn::Field>,
    rename_all: Option<&str>,
) -> syn::Result<Option<TokenStream>> {
    let mut entries = Vec::new();
    for field in fields {
        let mut kind = None;
        for attr in field.attrs.iter().filter(|attr| attr.path().is_ident("jsonapi")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("relationship") {
                    kind = Some(meta.value()?.parse::<syn::Type>()?);
                    Ok(())
                } else {
                    Err(meta
                        .error("unknown `jsonapi` option on an input field: expected `relationship = SomeResource`"))
                }
            })?;
        }
        let Some(kind) = kind else { continue };
        let serde = SerdeField::parse(&field.attrs);
        let rust_name = field
            .ident
            .as_ref()
            .expect("named field")
            .to_string()
            .trim_start_matches("r#")
            .to_owned();
        let name = serde.rename.unwrap_or_else(|| rename(&rust_name, rename_all, false));
        let many = holds_vec(&field.ty);
        entries.push(quote! {
            ::laravel_jsonapi::__private::InputRelationship {
                name: #name,
                kind: <#kind as ::laravel_jsonapi::JsonApiResource>::TYPE,
                many: #many,
            }
        });
    }
    Ok((!entries.is_empty()).then(|| {
        quote! {
            fn __relationships() -> &'static [::laravel_jsonapi::__private::InputRelationship] {
                const RELATIONSHIPS: &[::laravel_jsonapi::__private::InputRelationship] = &[#(#entries),*];
                RELATIONSHIPS
            }
        }
    }))
}

/// Whether the type is a `Vec`, or an `Option` or `Sometimes` of one.
fn holds_vec(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else { return false };
    let Some(last) = path.path.segments.last() else {
        return false;
    };
    if last.ident == "Vec" {
        return true;
    }
    if (last.ident == "Option" || last.ident == "Sometimes")
        && let syn::PathArguments::AngleBracketed(args) = &last.arguments
        && let Some(syn::GenericArgument::Type(inner)) = args.args.first()
    {
        return holds_vec(inner);
    }
    false
}

/// Adds `T: ToSchema` for each type parameter.
fn bounded(mut generics: Generics) -> Generics {
    for param in &mut generics.params {
        if let GenericParam::Type(param) = param {
            param.bounds.push(parse_quote!(::laravel_jsonapi::ToSchema));
        }
    }
    generics
}

fn tuple<'a>(types: impl Iterator<Item = &'a syn::Type>) -> TokenStream {
    let items: Vec<TokenStream> = types.map(|ty| quote!(generator.subschema::<#ty>())).collect();
    let count = items.len() as u64;
    quote!(::laravel_jsonapi::openapi::Schema {
        prefix_items: ::std::vec![#(#items),*],
        min_items: ::core::option::Option::Some(#count),
        max_items: ::core::option::Option::Some(#count),
        ..::laravel_jsonapi::openapi::Schema::of_type("array")
    })
}

/// Statements that add each field to `__object`.
pub fn named_fields<'a>(
    fields: impl Iterator<Item = &'a syn::Field>,
    rename_all: Option<&str>,
) -> syn::Result<TokenStream> {
    let mut statements = TokenStream::new();
    for field in fields {
        let serde = SerdeField::parse(&field.attrs);
        let schema = SchemaAttrs::parse(&field.attrs)?;
        if serde.skip || schema.skip || (serde.skip_serializing && serde.skip_deserializing) {
            continue;
        }
        let ident = field.ident.as_ref().expect("named field");
        let rust_name = ident.to_string().trim_start_matches("r#").to_owned();
        let name = serde
            .rename
            .clone()
            .unwrap_or_else(|| rename(&rust_name, rename_all, false));
        let ty = schema.value_type.as_ref().unwrap_or(&field.ty);

        if serde.flatten {
            statements.extend(quote! {{
                let __flat = generator.inline::<#ty>();
                for (__name, __property) in __flat.properties {
                    __object.properties.insert(__name, __property);
                }
                for __name in __flat.required {
                    if !__object.required.contains(&__name) {
                        __object.required.push(__name);
                    }
                }
            }});
            continue;
        }

        let defaulted = serde.default || serde.skip_serializing || serde.skip_deserializing;
        statements.extend(field_statement(
            field,
            &name,
            ty,
            &schema,
            quote!(!(#defaulted || <#ty as ::laravel_jsonapi::ToSchema>::optional())),
        ));
    }
    Ok(statements)
}

/// A statement that adds one field to `__object` under `name`, with its docs, rules, and overrides.
/// `required` is an expression that says whether the field is required without a `required` rule.
pub fn field_statement(
    field: &syn::Field,
    name: &str,
    ty: &syn::Type,
    schema: &SchemaAttrs,
    required: TokenStream,
) -> TokenStream {
    let (rules, required_rule) = validation(&field.attrs, name);
    let is_sometimes = last_segment(&field.ty).as_deref() == Some("Sometimes");
    let forced = required_rule && !is_sometimes;
    let description = docs(&field.attrs).map(|text| {
        quote!(if __field.description.is_none() { __field.description = ::core::option::Option::Some(#text.to_owned()); })
    });
    let overrides = schema.overrides();
    quote! {{
        let mut __field = generator.subschema::<#ty>();
        #description
        {
            let __schema = &mut __field;
            #rules
        }
        #overrides
        let __required = #forced || #required;
        __object = __object.property(#name, __field, __required);
    }}
}

fn enumeration(data: &syn::DataEnum, container: &SerdeContainer) -> syn::Result<TokenStream> {
    let schema = quote!(::laravel_jsonapi::openapi::Schema);
    let variants: Vec<_> = data
        .variants
        .iter()
        .filter(|variant| {
            let serde = SerdeField::parse(&variant.attrs);
            !(serde.skip || serde.skip_serializing)
        })
        .collect();
    let all_unit = variants.iter().all(|variant| matches!(variant.fields, Fields::Unit));
    let name_of = |variant: &syn::Variant| {
        SerdeField::parse(&variant.attrs)
            .rename
            .unwrap_or_else(|| rename(&variant.ident.to_string(), container.rename_all.as_deref(), true))
    };

    if all_unit && container.tag.is_none() && !container.untagged {
        let names: Vec<String> = variants.iter().map(|variant| name_of(variant)).collect();
        let descriptions: Vec<String> = variants
            .iter()
            .filter_map(|variant| {
                docs(&variant.attrs).map(|text| format!("- `{}`: {}", name_of(variant), text.replace('\n', " ")))
            })
            .collect();
        let description = (!descriptions.is_empty()).then(|| {
            let text = descriptions.join("\n");
            quote!(__enum.description = ::core::option::Option::Some(#text.to_owned());)
        });
        return Ok(quote!({
            let mut __enum = #schema::string_enum([#(#names),*]);
            #description
            __enum
        }));
    }

    let mut branches = Vec::new();
    for variant in &variants {
        let serde = SerdeField::parse(&variant.attrs);
        let name = name_of(variant);
        let rename_all = serde.rename_all.as_deref();
        let inner = match &variant.fields {
            Fields::Unit => None,
            Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                let ty = &fields.unnamed[0].ty;
                Some(quote!(generator.subschema::<#ty>()))
            }
            Fields::Unnamed(fields) => Some(tuple(fields.unnamed.iter().map(|field| &field.ty))),
            Fields::Named(fields) => {
                let statements = named_fields(fields.named.iter(), rename_all)?;
                Some(quote!({
                    let mut __object = #schema::object();
                    #statements
                    __object
                }))
            }
        };
        let untagged = container.untagged || serde.untagged;
        let branch = match (&container.tag, &container.content, inner) {
            (_, _, None) if untagged => quote!(#schema::null()),
            (_, _, Some(inner)) if untagged => inner,
            (None, _, None) => quote!(#schema::constant(#name)),
            (None, _, Some(inner)) => quote!(#schema::object().property(#name, #inner, true)),
            (Some(tag), Some(content), Some(inner)) => quote!(
                #schema::object().property(#tag, #schema::constant(#name), true).property(#content, #inner, true)
            ),
            (Some(tag), _, None) => quote!(#schema::object().property(#tag, #schema::constant(#name), true)),
            (Some(tag), None, Some(inner)) => quote!({
                let mut __inner = #inner;
                let __tag = #schema::object().property(#tag, #schema::constant(#name), true);
                if __inner.properties.is_empty() {
                    #schema { all_of: ::std::vec![__inner, __tag], ..#schema::default() }
                } else {
                    __inner.properties.shift_insert(0, #tag.to_owned(), #schema::constant(#name));
                    __inner.required.insert(0, #tag.to_owned());
                    __inner
                }
            }),
        };
        let description = docs(&variant.attrs).map(|text| quote!(.description(#text)));
        branches.push(quote!({ let __branch: #schema = #branch; __branch #description }));
    }
    Ok(quote!(#schema { one_of: ::std::vec![#(#branches),*], ..#schema::default() }))
}
