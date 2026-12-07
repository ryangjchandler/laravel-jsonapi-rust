//! Reading `serde`, `schema`, doc, and `validate` attributes.

use proc_macro2::TokenStream;
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, ExprLit, Lit, LitStr, Meta, Token, Type};

/// Skips the value of a nested meta item this crate doesn't read, such as `crate = ".."`.
pub fn skip(meta: &ParseNestedMeta<'_>) -> syn::Result<()> {
    if meta.input.peek(Token![=]) {
        meta.value()?.parse::<Expr>()?;
    } else if meta.input.peek(syn::token::Paren) {
        let _content;
        syn::parenthesized!(_content in meta.input);
    }
    Ok(())
}

/// A string given as `name = ".."`, or as `name(serialize = "..")`.
fn string(meta: &ParseNestedMeta<'_>) -> syn::Result<Option<String>> {
    if meta.input.peek(Token![=]) {
        return Ok(Some(meta.value()?.parse::<LitStr>()?.value()));
    }
    let mut found = None;
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("serialize") {
            found = Some(inner.value()?.parse::<LitStr>()?.value());
        } else {
            skip(&inner)?;
        }
        Ok(())
    })?;
    Ok(found)
}

#[derive(Default)]
pub struct SerdeContainer {
    pub rename: Option<String>,
    pub rename_all: Option<String>,
    pub tag: Option<String>,
    pub content: Option<String>,
    pub untagged: bool,
    pub transparent: bool,
    pub default: bool,
}

impl SerdeContainer {
    pub fn parse(attrs: &[Attribute]) -> Self {
        let mut parsed = Self::default();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
            let _ = attr.parse_nested_meta(|meta| {
                let path = &meta.path;
                if path.is_ident("rename") {
                    parsed.rename = string(&meta)?;
                } else if path.is_ident("rename_all") {
                    parsed.rename_all = string(&meta)?;
                } else if path.is_ident("tag") {
                    parsed.tag = string(&meta)?;
                } else if path.is_ident("content") {
                    parsed.content = string(&meta)?;
                } else if path.is_ident("untagged") {
                    parsed.untagged = true;
                } else if path.is_ident("transparent") {
                    parsed.transparent = true;
                } else if path.is_ident("default") {
                    parsed.default = true;
                    skip(&meta)?;
                } else {
                    skip(&meta)?;
                }
                Ok(())
            });
        }
        parsed
    }
}

#[derive(Default)]
pub struct SerdeField {
    pub rename: Option<String>,
    pub rename_all: Option<String>,
    pub skip: bool,
    pub skip_serializing: bool,
    pub skip_deserializing: bool,
    pub default: bool,
    pub flatten: bool,
    pub untagged: bool,
}

impl SerdeField {
    pub fn parse(attrs: &[Attribute]) -> Self {
        let mut parsed = Self::default();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
            let _ = attr.parse_nested_meta(|meta| {
                let path = &meta.path;
                if path.is_ident("rename") {
                    parsed.rename = string(&meta)?;
                } else if path.is_ident("rename_all") {
                    parsed.rename_all = string(&meta)?;
                } else if path.is_ident("skip") {
                    parsed.skip = true;
                } else if path.is_ident("skip_serializing") || path.is_ident("skip_serializing_if") {
                    parsed.skip_serializing = true;
                    skip(&meta)?;
                } else if path.is_ident("skip_deserializing") {
                    parsed.skip_deserializing = true;
                } else if path.is_ident("default") {
                    parsed.default = true;
                    skip(&meta)?;
                } else if path.is_ident("flatten") {
                    parsed.flatten = true;
                } else if path.is_ident("untagged") {
                    parsed.untagged = true;
                } else {
                    skip(&meta)?;
                }
                Ok(())
            });
        }
        parsed
    }
}

/// `#[schema(..)]` on a type, field, or variant.
#[derive(Default)]
pub struct SchemaAttrs {
    pub name: Option<String>,
    pub inline: bool,
    pub description: Option<String>,
    pub format: Option<String>,
    pub example: Option<Expr>,
    pub value_type: Option<Type>,
    pub skip: bool,
}

impl SchemaAttrs {
    pub fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut parsed = Self::default();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("schema")) {
            attr.parse_nested_meta(|meta| {
                let path = &meta.path;
                if path.is_ident("name") || path.is_ident("rename") {
                    parsed.name = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if path.is_ident("inline") {
                    parsed.inline = true;
                } else if path.is_ident("description") {
                    parsed.description = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if path.is_ident("format") {
                    parsed.format = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if path.is_ident("example") {
                    parsed.example = Some(meta.value()?.parse()?);
                } else if path.is_ident("value_type") || path.is_ident("with") {
                    parsed.value_type = Some(meta.value()?.parse()?);
                } else if path.is_ident("skip") {
                    parsed.skip = true;
                } else {
                    return Err(meta.error(
                        "unknown `schema` option: expected `name`, `inline`, `description`, `format`, `example`, `value_type`, or `skip`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(parsed)
    }

    /// Statements that apply the field-level overrides to `__field`.
    pub fn overrides(&self) -> TokenStream {
        let description = self
            .description
            .as_ref()
            .map(|text| quote!(__field.description = ::core::option::Option::Some(#text.to_owned());));
        let format = self
            .format
            .as_ref()
            .map(|format| quote!(::laravel_jsonapi::__private::rules::format(&mut __field, #format);));
        let example = self
            .example
            .as_ref()
            .map(|example| quote!(__field.examples.push(::laravel_jsonapi::__private::serde_json::json!(#example));));
        quote!(#description #format #example)
    }
}

/// The doc comment, with each line's leading space removed.
pub fn docs(attrs: &[Attribute]) -> Option<String> {
    let lines: Vec<String> = attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"))
        .filter_map(|attr| match &attr.meta {
            Meta::NameValue(name_value) => match &name_value.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(text), ..
                }) => Some(text.value()),
                _ => None,
            },
            _ => None,
        })
        .map(|line| line.strip_prefix(' ').unwrap_or(&line).trim_end().to_owned())
        .collect();
    let text = lines.join("\n").trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// The first paragraph of a doc comment, and the rest.
pub fn split_docs(docs: Option<String>) -> (Option<String>, Option<String>) {
    let Some(docs) = docs else { return (None, None) };
    match docs.split_once("\n\n") {
        Some((summary, rest)) => (
            Some(summary.replace('\n', " ")),
            Some(rest.trim().to_owned()).filter(|rest| !rest.is_empty()),
        ),
        None => (Some(docs.replace('\n', " ")), None),
    }
}

/// Applies a `rename_all` rule to a field or variant name.
pub fn rename(name: &str, rule: Option<&str>, is_variant: bool) -> String {
    let Some(rule) = rule else { return name.to_owned() };
    // Split into lowercase words: fields are snake_case, variants PascalCase.
    let words: Vec<String> = if is_variant {
        let mut words = Vec::new();
        let mut current = String::new();
        for ch in name.chars() {
            if ch.is_uppercase() && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            current.extend(ch.to_lowercase());
        }
        if !current.is_empty() {
            words.push(current);
        }
        words
    } else {
        name.split('_')
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let capitalize = |word: &str| {
        let mut chars = word.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect::<String>())
            .unwrap_or_default()
    };
    match rule {
        "lowercase" => words.concat(),
        "UPPERCASE" => words.concat().to_uppercase(),
        "PascalCase" => words.iter().map(|w| capitalize(w)).collect(),
        "camelCase" => words
            .iter()
            .enumerate()
            .map(|(i, w)| if i == 0 { w.clone() } else { capitalize(w) })
            .collect(),
        "snake_case" => words.join("_"),
        "SCREAMING_SNAKE_CASE" => words.join("_").to_uppercase(),
        "kebab-case" => words.join("-"),
        "SCREAMING-KEBAB-CASE" => words.join("-").to_uppercase(),
        _ => name.to_owned(),
    }
}

/// The last path segment of a type, such as `Option` for `std::option::Option<T>`.
pub fn last_segment(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => path.path.segments.last().map(|segment| segment.ident.to_string()),
        Type::Group(group) => last_segment(&group.elem),
        Type::Paren(paren) => last_segment(&paren.elem),
        _ => None,
    }
}

/// Code that applies a field's `#[validate(..)]` rules to `__schema: &mut Schema`, and whether a
/// rule makes the field required.
pub fn validation(attrs: &[Attribute], field: &str) -> (TokenStream, bool) {
    let mut code = TokenStream::new();
    let mut required = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("validate")) {
        let Ok(rules) = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated) else {
            continue;
        };
        for rule in &rules {
            let (tokens, is_required) = rule_code(rule, field);
            code.extend(tokens);
            required |= is_required;
        }
    }
    (code, required)
}

fn literal_string(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text), ..
        }) => Some(text.value()),
        Expr::Lit(ExprLit { lit: Lit::Int(int), .. }) => Some(int.base10_digits().to_owned()),
        Expr::Lit(ExprLit {
            lit: Lit::Float(float), ..
        }) => Some(float.base10_digits().to_owned()),
        Expr::Lit(ExprLit {
            lit: Lit::Bool(value), ..
        }) => Some(value.value.to_string()),
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => {
            literal_string(&unary.expr).map(|text| format!("-{text}"))
        }
        _ => None,
    }
}

fn rule_code(rule: &Meta, field: &str) -> (TokenStream, bool) {
    let rules = quote!(::laravel_jsonapi::__private::rules);
    let Some(name) = rule.path().get_ident().map(ToString::to_string) else {
        return (TokenStream::new(), false);
    };
    let args: Vec<Expr> = match rule {
        Meta::List(list) => match list.parse_args_with(Punctuated::<Expr, Token![,]>::parse_terminated) {
            Ok(args) => args.into_iter().collect(),
            Err(_) if name == "each" => Vec::new(),
            Err(_) => return (TokenStream::new(), false),
        },
        _ => Vec::new(),
    };
    let arg = |index: usize| args.get(index);
    let format = |format: &str| quote!(#rules::format(__schema, #format););
    let describe = |text: String| quote!(#rules::describe(__schema, #text););

    let code = match (name.as_str(), arg(0), arg(1)) {
        ("required" | "filled" | "present" | "accepted", ..) => {
            let accepted = (name == "accepted").then(|| quote!(#rules::accepted(__schema);));
            return (quote!(#accepted), true);
        }
        ("max_length", Some(n), _) => quote!(#rules::max_length(__schema, (#n) as u64);),
        ("min_length", Some(n), _) => quote!(#rules::min_length(__schema, (#n) as u64);),
        ("min_items", Some(n), _) => quote!(#rules::min_items(__schema, (#n) as u64);),
        ("max_items", Some(n), _) => quote!(#rules::max_items(__schema, (#n) as u64);),
        ("min_value", Some(n), _) => quote!(#rules::min_value(__schema, (#n) as f64);),
        ("max_value", Some(n), _) => quote!(#rules::max_value(__schema, (#n) as f64);),
        ("multiple_of", Some(n), _) => quote!(#rules::multiple_of(__schema, (#n) as f64);),
        ("between", Some(min), Some(max)) => quote!(#rules::between(__schema, (#min) as f64, (#max) as f64);),
        ("digits", Some(n), _) => quote!(#rules::digits(__schema, (#n) as u64);),
        ("email", ..) => format("email"),
        ("url", ..) => format("uri"),
        ("uuid", ..) => format("uuid"),
        ("ulid", ..) => format("ulid"),
        ("ip", ..) => format("ip"),
        ("ipv4", ..) => format("ipv4"),
        ("ipv6", ..) => format("ipv6"),
        ("date", ..) => format("date"),
        ("datetime", ..) => format("date-time"),
        ("timezone", ..) => describe("A time zone, such as `Europe/London`.".to_owned()),
        ("json", ..) => describe("A JSON-encoded string.".to_owned()),
        ("base64", ..) => describe("Base64-encoded.".to_owned()),
        ("mac_address", ..) => describe("A MAC address.".to_owned()),
        ("ascii", ..) => quote!(#rules::pattern(__schema, "^[\\x00-\\x7F]*$");),
        ("alpha", ..) => describe("Letters only.".to_owned()),
        ("alpha_num", ..) => describe("Letters and numbers only.".to_owned()),
        ("alpha_dash", ..) => describe("Letters, numbers, dashes, and underscores only.".to_owned()),
        ("lowercase", ..) => describe("Lowercase.".to_owned()),
        ("uppercase", ..) => describe("Uppercase.".to_owned()),
        ("hex_color", ..) => {
            quote!(#rules::pattern(__schema, "^#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$");)
        }
        ("regex", Some(pattern), _) => match literal_string(pattern) {
            Some(pattern) => quote!(#rules::pattern(__schema, #pattern);),
            None => TokenStream::new(),
        },
        ("one_of", Some(_), _) => {
            let values: Option<Vec<String>> = args.iter().map(literal_string).collect();
            match values {
                Some(values) => quote!(#rules::one_of(__schema, &[#(#values),*]);),
                None => TokenStream::new(),
            }
        }
        ("not_one_of", Some(_), _) => {
            let values: Vec<String> = args.iter().filter_map(literal_string).collect();
            describe(format!("Must not be one of: {}.", quoted(&values)))
        }
        ("starts_with", Some(_), _) => {
            let values: Vec<String> = args.iter().filter_map(literal_string).collect();
            describe(format!("Must start with one of: {}.", quoted(&values)))
        }
        ("ends_with", Some(_), _) => {
            let values: Vec<String> = args.iter().filter_map(literal_string).collect();
            describe(format!("Must end with one of: {}.", quoted(&values)))
        }
        ("distinct", ..) => quote!(#rules::distinct(__schema);),
        ("password", ..) => quote!(#rules::password(__schema, ::core::option::Option::None);),
        ("confirmed", ..) => describe(format!("Must match the `{field}_confirmation` field.")),
        ("exists", ..) => describe("Must refer to an existing record.".to_owned()),
        ("unique", ..) => describe("Must be unique.".to_owned()),
        ("after_today", ..) => describe("Must be after today.".to_owned()),
        ("before_today", ..) => describe("Must be before today.".to_owned()),
        ("today_or_after", ..) => describe("Must be today or later.".to_owned()),
        ("today_or_before", ..) => describe("Must be today or earlier.".to_owned()),
        ("each", ..) => {
            let Meta::List(list) = rule else {
                return (TokenStream::new(), false);
            };
            let Ok(inner) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated) else {
                return (TokenStream::new(), false);
            };
            let item_rules: TokenStream = inner.iter().map(|rule| rule_code(rule, field).0).collect();
            quote!(#rules::each(__schema, |__schema: &mut ::laravel_jsonapi::openapi::Schema| { #item_rules });)
        }
        _ => TokenStream::new(),
    };
    (code, false)
}

fn quoted(values: &[String]) -> String {
    values
        .iter()
        .map(|value| format!("`{value}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
