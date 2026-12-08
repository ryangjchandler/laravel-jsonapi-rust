//! `#[operation]`: register a handler's description.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{FnArg, ItemFn, LitStr, ReturnType, Token, Type};

use crate::attrs::{docs, split_docs};

#[derive(Default)]
pub struct Options {
    tags: Vec<String>,
    summary: Option<String>,
    description: Option<String>,
    operation_id: Option<String>,
    deprecated: bool,
    authorizes: bool,
    hidden: bool,
    query: Vec<Type>,
}

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut options = Self::default();
        let parser = syn::meta::parser(|meta| {
            if meta.path.is_ident("tag") {
                options.tags.push(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("tags") {
                let content;
                let value = meta.value()?;
                syn::bracketed!(content in value);
                let tags = Punctuated::<LitStr, Token![,]>::parse_terminated(&content)?;
                options.tags.extend(tags.iter().map(LitStr::value));
            } else if meta.path.is_ident("summary") {
                options.summary = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("description") {
                options.description = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("operation_id") || meta.path.is_ident("id") {
                options.operation_id = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("query") {
                options.query.push(meta.value()?.parse()?);
            } else if meta.path.is_ident("deprecated") {
                options.deprecated = true;
            } else if meta.path.is_ident("authorizes") {
                options.authorizes = true;
            } else if meta.path.is_ident("hidden") || meta.path.is_ident("exclude") {
                options.hidden = true;
            } else {
                return Err(meta.error(
                    "unknown `operation` option: expected `tag`, `tags`, `summary`, `description`, `operation_id`, `query`, `deprecated`, `authorizes`, or `hidden`",
                ));
            }
            Ok(())
        });
        syn::parse::Parser::parse2(parser, input.parse()?)?;
        Ok(options)
    }
}

/// The note of `#[deprecated = ".."]` or `#[deprecated(note = "..")]`.
fn deprecation_note(attr: &syn::Attribute) -> Option<String> {
    match &attr.meta {
        syn::Meta::NameValue(pair) => match &pair.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(note),
                ..
            }) => Some(note.value()),
            _ => None,
        },
        syn::Meta::List(_) => {
            let mut note = None;
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("note") {
                    note = Some(meta.value()?.parse::<LitStr>()?.value());
                } else {
                    // `since = ".."`.
                    let _ = meta.value()?.parse::<syn::Expr>()?;
                }
                Ok(())
            });
            note
        }
        syn::Meta::Path(_) => None,
    }
}

/// The error responses a handler's body can return with laravel-rust's `abort!(status)`,
/// `abort(status)`, `abort_with(status, message)`, `abort_if(condition, status)`, and
/// `abort_unless(condition, status)`, where the status is a literal number or a `StatusCode`
/// constant. Code inside other macros and nested items isn't read.
#[derive(Default)]
struct Aborts {
    /// Each status, as an expression that evaluates to a `u16`, with a literal message.
    found: Vec<(TokenStream, Option<String>)>,
    seen: Vec<String>,
}

impl Aborts {
    fn add(&mut self, status: &syn::Expr, message: Option<&syn::Expr>) {
        let status = match status {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Int(code),
                ..
            }) => match code.base10_parse::<u16>() {
                Ok(code @ 100..=599) => quote!(#code),
                _ => return,
            },
            // `StatusCode::FORBIDDEN` or `laravel::http::StatusCode::FORBIDDEN`.
            syn::Expr::Path(path)
                if path.path.segments.len() >= 2
                    && path.path.segments[path.path.segments.len() - 2].ident == "StatusCode" =>
            {
                quote!(#path.as_u16())
            }
            _ => return,
        };
        let key = status.to_string();
        if self.seen.contains(&key) {
            return;
        }
        self.seen.push(key);
        // A message with `{..}` placeholders is formatted at runtime, so only a plain one is kept.
        let message = match message {
            Some(syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(text),
                ..
            })) if !text.value().contains('{') => Some(text.value()),
            _ => None,
        };
        self.found.push((status, message));
    }
}

impl<'ast> syn::visit::Visit<'ast> for Aborts {
    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*call.func
            && let Some(last) = path.path.segments.last()
        {
            let args: Vec<&syn::Expr> = call.args.iter().collect();
            match (last.ident.to_string().as_str(), args.as_slice()) {
                ("abort", [status]) => self.add(status, None),
                ("abort_with", [status, message]) => self.add(status, Some(message)),
                ("abort_if" | "abort_unless", [_, status]) => self.add(status, None),
                _ => {}
            }
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if mac.path.segments.last().is_some_and(|last| last.ident == "abort")
            && let Ok(args) = mac.parse_body_with(Punctuated::<syn::Expr, Token![,]>::parse_terminated)
            && let Some(status) = args.first()
        {
            self.add(status, args.get(1));
        }
    }

    // A function or impl inside the handler isn't the handler.
    fn visit_item(&mut self, _: &'ast syn::Item) {}
}

/// Whether a type can be named in the probe, which rules out `impl Trait` and `Self`.
fn nameable(ty: &Type) -> bool {
    let text = quote!(#ty).to_string();
    !matches!(ty, Type::ImplTrait(_) | Type::Infer(_))
        && !text.contains("impl ")
        && !text.split_whitespace().any(|t| t == "Self")
}

pub fn expand(options: Options, function: ItemFn) -> syn::Result<TokenStream> {
    let name = function.sig.ident.to_string();
    let name = name.trim_start_matches("r#").to_owned();
    let generic = !function.sig.generics.params.is_empty();
    let (doc_summary, doc_description) = split_docs(docs(&function.attrs));
    let summary = options.summary.or(doc_summary);
    let mut description = options.description.or(doc_description);
    // Rust's own `#[deprecated]` deprecates the operation, and its note joins the description.
    let mut deprecated = options.deprecated;
    for attr in function.attrs.iter().filter(|attr| attr.path().is_ident("deprecated")) {
        deprecated = true;
        if let Some(note) = deprecation_note(attr) {
            let note = format!("**Deprecated:** {note}");
            description = Some(match description {
                Some(text) => format!("{text}\n\n{note}"),
                None => note,
            });
        }
    }
    let option = |value: Option<String>| match value {
        Some(value) => quote!(::core::option::Option::Some(#value)),
        None => quote!(::core::option::Option::None),
    };
    let (summary, description, operation_id) = (option(summary), option(description), option(options.operation_id));
    let tags = &options.tags;
    let hidden = options.hidden;
    let forbidden = options
        .authorizes
        .then(|| quote!(context.error(403, "This action is unauthorized.");));
    let mut aborts = Aborts::default();
    syn::visit::Visit::visit_block(&mut aborts, &function.block);
    let aborts = aborts.found.iter().map(|(status, message)| {
        let message = option(message.clone());
        quote!(::laravel_jsonapi::__private::aborts(context, #status, #message);)
    });

    let arguments: Vec<TokenStream> = if generic {
        Vec::new()
    } else {
        function
            .sig
            .inputs
            .iter()
            .filter_map(|input| match input {
                FnArg::Typed(typed) if nameable(&typed.ty) => {
                    let ty = &typed.ty;
                    Some(quote!((&&&&__probe::Probe::<#ty>::new()).describe_argument(context);))
                }
                _ => None,
            })
            .collect()
    };
    let response = match &function.sig.output {
        _ if generic => quote!(__probe::unknown_response(context);),
        ReturnType::Default => quote!((&&__probe::Probe::<()>::new()).describe_response(context);),
        ReturnType::Type(_, ty) if nameable(ty) => quote!((&&__probe::Probe::<#ty>::new()).describe_response(context);),
        ReturnType::Type(..) => quote!(__probe::unknown_response(context);),
    };
    let query: Vec<TokenStream> = options
        .query
        .iter()
        .map(|ty| {
            quote! {{
                let __schema = context.generator.inline::<#ty>();
                context.parameters_from(&__schema, ::laravel_jsonapi::openapi::ParameterLocation::Query);
            }}
        })
        .collect();
    let describe = format_ident!("__laravel_jsonapi_describe_{}", name);

    Ok(quote! {
        #function

        #[doc(hidden)]
        #[allow(non_snake_case, unused_imports)]
        fn #describe(context: &mut ::laravel_jsonapi::OperationContext<'_>) {
            use ::laravel_jsonapi::__private::probe as __probe;
            use __probe::{
                ArgumentDescribed as _, ArgumentIgnored as _, ArgumentModel as _, ArgumentModelWithKey as _,
                ResponseDescribed as _, ResponseUnknown as _,
            };
            #(#arguments)*
            #(#query)*
            #forbidden
            #response
            #(#aborts)*
        }

        ::laravel_jsonapi::__private::inventory::submit! {
            ::laravel_jsonapi::__private::OperationEntry {
                handler: ::core::concat!(::core::module_path!(), "::", #name),
                describe: #describe,
                summary: #summary,
                description: #description,
                tags: &[#(#tags),*],
                operation_id: #operation_id,
                deprecated: #deprecated,
                hidden: #hidden,
            }
        }
    })
}
