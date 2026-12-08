//! `#[derive(JsonApiResource)]`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr, Path};

use crate::attrs::{SchemaAttrs, docs, last_segment, rename};
use crate::to_schema::field_statement;

#[derive(Default)]
struct Container {
    kind: Option<String>,
    name: Option<String>,
    rename_all: Option<String>,
    links: Option<Path>,
    meta: Option<Path>,
}

#[derive(Default)]
struct FieldAttrs {
    id: bool,
    relationship: bool,
    attribute: bool,
    skip: bool,
    allow_reserved: bool,
    rename: Option<String>,
}

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a JSON:API resource can't be generic",
        ));
    }
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "`JsonApiResource` goes on a struct with named fields",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            ident,
            "`JsonApiResource` goes on a struct with named fields",
        ));
    };

    let mut container = Container::default();
    for attr in input.attrs.iter().filter(|attr| attr.path().is_ident("jsonapi")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("type") {
                container.kind = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("name") {
                container.name = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("rename_all") {
                container.rename_all = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("links") {
                container.links = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("meta") {
                container.meta = Some(meta.value()?.parse()?);
            } else {
                return Err(
                    meta.error("unknown `jsonapi` option: expected `type`, `name`, `rename_all`, `links`, or `meta`")
                );
            }
            Ok(())
        })?;
    }

    let kind = container
        .kind
        .clone()
        .unwrap_or_else(|| default_type(&ident.to_string()));
    let schema_name = container.name.clone().unwrap_or_else(|| ident.to_string());
    let description = docs(&input.attrs);

    let mut id = None;
    let mut attributes = Vec::new();
    let mut relationships = Vec::new();
    for field in &fields.named {
        let mut attrs = FieldAttrs::default();
        for attr in field.attrs.iter().filter(|attr| attr.path().is_ident("jsonapi")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("id") {
                    attrs.id = true;
                } else if meta.path.is_ident("relationship") {
                    attrs.relationship = true;
                } else if meta.path.is_ident("attribute") {
                    attrs.attribute = true;
                } else if meta.path.is_ident("skip") {
                    attrs.skip = true;
                } else if meta.path.is_ident("rename") {
                    attrs.rename = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("allow_reserved") {
                    attrs.allow_reserved = true;
                } else {
                    return Err(meta.error(
                        "unknown `jsonapi` field option: expected `id`, `relationship`, `attribute`, `skip`, `rename`, or `allow_reserved`",
                    ));
                }
                Ok(())
            })?;
        }
        if attrs.skip {
            continue;
        }
        let field_ident = field.ident.as_ref().expect("named field");
        let rust_name = field_ident.to_string().trim_start_matches("r#").to_owned();
        if attrs.id || (rust_name == "id" && !attrs.attribute) {
            if id.is_some() {
                return Err(syn::Error::new_spanned(field, "a resource has one `id` field"));
            }
            id = Some(field_ident.clone());
            continue;
        }
        let name = attrs
            .rename
            .clone()
            .unwrap_or_else(|| rename(&rust_name, container.rename_all.as_deref(), false));
        let is_relationship = attrs.relationship || last_segment(&field.ty).as_deref() == Some("Relationship");
        if (name == "type" || name == "id") && (is_relationship || !attrs.allow_reserved) {
            let message = if is_relationship {
                format!(
                    "`{name}` is reserved by JSON:API and can't name a relationship; rename it with `#[jsonapi(rename = \"...\")]`"
                )
            } else {
                format!(
                    "`{name}` is reserved by JSON:API; rename the attribute with `#[jsonapi(rename = \"...\")]`, \
                     or keep the name with `#[jsonapi(allow_reserved)]`"
                )
            };
            return Err(syn::Error::new_spanned(field, message));
        }
        if is_relationship {
            relationships.push((field, name));
        } else {
            attributes.push((field, name));
        }
    }
    let id = id.ok_or_else(|| {
        syn::Error::new_spanned(
            ident,
            "a resource needs an `id` field, or a field marked `#[jsonapi(id)]`",
        )
    })?;

    let insert_attributes: Vec<TokenStream> = attributes
        .iter()
        .map(|(field, name)| {
            let field_ident = &field.ident;
            if last_segment(&field.ty).as_deref() == Some("When") {
                quote!(::laravel_jsonapi::__private::insert_when(&mut __map, #name, &self.#field_ident);)
            } else {
                quote!(__map.insert(#name.to_owned(), ::laravel_jsonapi::__private::to_value(&self.#field_ident));)
            }
        })
        .collect();
    let relationship_refs: Vec<TokenStream> = relationships
        .iter()
        .map(|(field, name)| {
            let field_ident = &field.ident;
            quote!((#name, &self.#field_ident as &dyn ::laravel_jsonapi::Related))
        })
        .collect();

    let attribute_schemas: Vec<TokenStream> = attributes
        .iter()
        .map(|(field, name)| {
            let schema = SchemaAttrs::parse(&field.attrs)?;
            let ty = schema.value_type.clone().unwrap_or_else(|| field.ty.clone());
            // Attributes always serialize, `null` included, unless they're conditional.
            let required = last_segment(&field.ty).as_deref() != Some("When");
            Ok(field_statement(field, name, &ty, &schema, quote!(#required)))
        })
        .collect::<syn::Result<_>>()?;
    let relationship_schemas: Vec<TokenStream> = relationships
        .iter()
        .map(|(field, name)| {
            let ty = &field.ty;
            let description = docs(&field.attrs).map(|text| quote!(.description(#text)));
            quote!(__relationships = __relationships.property(
                #name,
                <#ty as ::laravel_jsonapi::__private::RelationshipField>::relationship_schema(generator) #description,
                false,
            );)
        })
        .collect();
    let include_paths: Vec<TokenStream> = relationships
        .iter()
        .map(|(field, name)| {
            let ty = &field.ty;
            quote! {
                __paths.push(#name.to_owned());
                for __child in <#ty as ::laravel_jsonapi::__private::RelationshipField>::include_paths(depth - 1) {
                    __paths.push(::std::format!("{}.{}", #name, __child));
                }
            }
        })
        .collect();
    let collect_related: Vec<TokenStream> = relationships
        .iter()
        .map(|(field, _)| {
            let ty = &field.ty;
            quote!(<#ty as ::laravel_jsonapi::__private::RelationshipField>::collect_related(generator, seen, out);)
        })
        .collect();
    let input_relationships: Vec<TokenStream> = relationships
        .iter()
        .map(|(field, name)| {
            let ty = &field.ty;
            quote!(::laravel_jsonapi::__private::InputRelationship {
                name: #name,
                kind: <#ty as ::laravel_jsonapi::__private::RelationshipField>::KIND,
                many: <#ty as ::laravel_jsonapi::__private::RelationshipField>::MANY,
            })
        })
        .collect();
    let field_names: Vec<&String> = attributes.iter().chain(&relationships).map(|(_, name)| name).collect();

    let links = container.links.as_ref().map(|path| {
        quote! {
            fn resource_links(&self) -> ::core::option::Option<::laravel_jsonapi::__private::serde_json::Map<::std::string::String, ::laravel_jsonapi::__private::serde_json::Value>> {
                ::core::option::Option::Some(#path(self))
            }
        }
    });
    let meta = container.meta.as_ref().map(|path| {
        quote! {
            fn resource_meta(&self) -> ::core::option::Option<::laravel_jsonapi::__private::serde_json::Value> {
                ::core::option::Option::Some(::laravel_jsonapi::__private::to_value(&#path(self)))
            }
        }
    });
    let set_description =
        description.map(|text| quote!(__resource.description = ::core::option::Option::Some(#text.to_owned());));
    let links_schema = container.links.is_some().then(|| {
        quote!(__resource = __resource.property(
            "links",
            ::laravel_jsonapi::openapi::Schema::map(::laravel_jsonapi::openapi::Schema::string().format("uri")),
            false,
        );)
    });
    let meta_schema = container.meta.is_some().then(
        || quote!(__resource = __resource.property("meta", ::laravel_jsonapi::openapi::Schema::object(), false);),
    );
    let has_relationships = !relationships.is_empty();

    Ok(quote! {
        #[automatically_derived]
        impl #ident {
            /// Converts models into this resource with its `From<&Model>` implementation and
            /// returns the JSON:API response, like Laravel's `PostResource::collection($posts)`.
            /// A paginator stays a paginator of the same kind; a `Vec` or slice becomes a `Vec`.
            /// Chain `.meta(..)` or `.link(..)` onto it, or take the resources with `.into_inner()`.
            /// See [`IntoResources`](::laravel_jsonapi::IntoResources).
            #[allow(dead_code)]
            pub fn collection<__C: ::laravel_jsonapi::IntoResources<Self>>(models: __C) -> ::laravel_jsonapi::JsonApi<__C::Output> {
                ::laravel_jsonapi::JsonApi::new(::laravel_jsonapi::IntoResources::into_resources(models))
            }

            /// Converts a model into this resource with its `From<&Model>` implementation, like
            /// Laravel's `PostResource::make($post)`. Pass `Created(&post)`, with
            /// `laravel::http::Created`, for a `JsonApi<Created<Self>>` response, with status 201. See
            /// [`IntoResource`](::laravel_jsonapi::IntoResource).
            #[allow(dead_code)]
            pub fn make<__M: ::laravel_jsonapi::IntoResource<Self>>(model: __M) -> __M::Output {
                ::laravel_jsonapi::IntoResource::into_resource(model)
            }
        }

        #[automatically_derived]
        impl ::laravel_jsonapi::__private::CreatedResponse for #ident {
            type Created = ::laravel_jsonapi::JsonApi<::laravel_jsonapi::prelude::Created<Self>>;

            fn created(self) -> Self::Created {
                ::laravel_jsonapi::JsonApi::new(::laravel_jsonapi::prelude::Created(self))
            }
        }

        /// The resource responds as a JSON:API document, as `JsonApi::new(resource)` does. Use
        /// `JsonApi` for meta, links, another status, or a collection.
        #[automatically_derived]
        impl ::laravel_jsonapi::__private::IntoResponse for #ident {
            fn into_response(self) -> ::laravel_jsonapi::__private::Response {
                ::laravel_jsonapi::__private::IntoResponse::into_response(::laravel_jsonapi::JsonApi::new(self))
            }
        }

        #[automatically_derived]
        impl ::laravel_jsonapi::DescribeResponse for #ident {
            fn describe(context: &mut ::laravel_jsonapi::OperationContext<'_>) {
                <::laravel_jsonapi::JsonApi<Self> as ::laravel_jsonapi::DescribeResponse>::describe(context);
            }
        }

        #[automatically_derived]
        impl ::laravel_jsonapi::Resource for #ident {
            fn resource_type(&self) -> &'static str {
                #kind
            }

            fn resource_id(&self) -> ::std::string::String {
                ::std::string::ToString::to_string(&self.#id)
            }

            fn resource_attributes(&self) -> ::laravel_jsonapi::__private::serde_json::Map<::std::string::String, ::laravel_jsonapi::__private::serde_json::Value> {
                let mut __map = ::laravel_jsonapi::__private::serde_json::Map::new();
                #(#insert_attributes)*
                __map
            }

            fn resource_relationships(&self) -> ::std::vec::Vec<(&'static str, &dyn ::laravel_jsonapi::Related)> {
                ::std::vec![#(#relationship_refs),*]
            }

            #links
            #meta
        }

        #[automatically_derived]
        impl ::laravel_jsonapi::JsonApiResource for #ident {
            const TYPE: &'static str = #kind;

            fn schema_name() -> &'static str {
                #schema_name
            }

            #[allow(unused_mut)]
            fn object_schema(generator: &mut ::laravel_jsonapi::SchemaGenerator) -> ::laravel_jsonapi::openapi::Schema {
                let mut __object = ::laravel_jsonapi::openapi::Schema::object();
                #(#attribute_schemas)*
                let mut __relationships = ::laravel_jsonapi::openapi::Schema::object();
                #(#relationship_schemas)*
                let mut __resource = ::laravel_jsonapi::openapi::Schema::object()
                    .property("type", ::laravel_jsonapi::openapi::Schema::constant(#kind), true)
                    .property("id", ::laravel_jsonapi::openapi::Schema::string(), true)
                    .property("attributes", __object, true);
                if #has_relationships {
                    __resource = __resource.property("relationships", __relationships, false);
                }
                #links_schema
                #meta_schema
                #set_description
                __resource
            }

            #[allow(unused_mut)]
            fn include_paths(depth: usize) -> ::std::vec::Vec<::std::string::String> {
                let mut __paths = ::std::vec::Vec::new();
                if depth == 0 {
                    return __paths;
                }
                #(#include_paths)*
                __paths
            }

            #[allow(unused_variables)]
            fn collect_related(
                generator: &mut ::laravel_jsonapi::SchemaGenerator,
                seen: &mut ::std::vec::Vec<&'static str>,
                out: &mut ::std::vec::Vec<::laravel_jsonapi::openapi::Schema>,
            ) {
                #(#collect_related)*
            }

            fn field_names() -> ::std::vec::Vec<&'static str> {
                ::std::vec![#(#field_names),*]
            }

            fn __relationships() -> &'static [::laravel_jsonapi::__private::InputRelationship] {
                const RELATIONSHIPS: &[::laravel_jsonapi::__private::InputRelationship] = &[#(#input_relationships),*];
                RELATIONSHIPS
            }
        }
    })
}

/// `PostResource` becomes `posts`, and `BlogCategoryResource` becomes `blog-categories`.
fn default_type(ident: &str) -> String {
    let base = ident
        .strip_suffix("Resource")
        .filter(|base| !base.is_empty())
        .unwrap_or(ident);
    let kebab = rename(base, Some("kebab-case"), true);
    plural(&kebab)
}

fn plural(word: &str) -> String {
    if let Some(stem) = word.strip_suffix('y')
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
    {
        return format!("{stem}ies");
    }
    if word.ends_with(['s', 'x', 'z']) || word.ends_with("ch") || word.ends_with("sh") {
        return format!("{word}es");
    }
    format!("{word}s")
}

#[cfg(test)]
mod tests {
    use super::default_type;

    #[test]
    fn types_are_plural_kebab_case() {
        assert_eq!(default_type("PostResource"), "posts");
        assert_eq!(default_type("BlogCategoryResource"), "blog-categories");
        assert_eq!(default_type("Address"), "addresses");
    }
}
