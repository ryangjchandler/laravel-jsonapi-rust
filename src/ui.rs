//! The documentation UI page: a summary of the document in plain HTML, for search engines and
//! crawlers that don't run JavaScript, followed by the JavaScript UI, which replaces it.

use std::fmt::Write as _;

use crate::api::Ui;
use crate::openapi::{OpenApi, Operation, ParameterLocation};

/// The longest meta description, in characters, before it's cut at a word.
const DESCRIPTION_LENGTH: usize = 160;

/// Hides the summary while the UI loads. `SHOW_SUMMARY` shows it again if the UI's script fails.
const HIDE_SUMMARY: &str = r#"<script>document.getElementById("api-summary").hidden = true;</script>"#;
const SHOW_SUMMARY: &str = r#"document.getElementById('api-summary').hidden = false"#;

pub(crate) fn page(ui: Ui, document: &OpenApi, json_path: &str, canonical_url: Option<&str>) -> String {
    let title = escape(&document.info.title);
    let url = escape(json_path);

    let mut head = String::new();
    if let Some(description) = document.info.description.as_deref().map(meta_description)
        && !description.is_empty()
    {
        let _ = write!(
            head,
            "\n  <meta name=\"description\" content=\"{}\">",
            escape(&description)
        );
    }
    if let Some(canonical) = canonical_url {
        let _ = write!(head, "\n  <link rel=\"canonical\" href=\"{}\">", escape(canonical));
    }
    let _ = write!(
        head,
        "\n  <link rel=\"alternate\" type=\"application/json\" href=\"{url}\">"
    );

    let (styles, mount) = match ui {
        Ui::Stoplight => (
            r#"
  <link rel="stylesheet" href="https://unpkg.com/@stoplight/elements/styles.min.css">
  <style>html, body { height: 100%; margin: 0; }</style>"#
                .to_owned(),
            format!(
                r#"<elements-api apiDescriptionUrl="{url}" router="hash" layout="sidebar" tryItCredentialsPolicy="same-origin"></elements-api>
  <script src="https://unpkg.com/@stoplight/elements/web-components.min.js" onerror="{SHOW_SUMMARY}"></script>"#
            ),
        ),
        Ui::Scalar => (
            String::new(),
            format!(
                r#"<script id="api-reference" data-url="{url}"></script>
  <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference" onerror="{SHOW_SUMMARY}"></script>"#
            ),
        ),
        Ui::SwaggerUi => (
            r#"
  <link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist/swagger-ui.css">"#
                .to_owned(),
            format!(
                r##"<div id="swagger-ui"></div>
  <script src="https://unpkg.com/swagger-ui-dist/swagger-ui-bundle.js" onerror="{SHOW_SUMMARY}"></script>
  <script>if (window.SwaggerUIBundle) window.ui = SwaggerUIBundle({{ url: "{url}", dom_id: "#swagger-ui" }});</script>"##
            ),
        ),
    };

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{title}</title>{head}{styles}
</head>
<body>
{summary}
  {HIDE_SUMMARY}
  {mount}
</body>
</html>"#,
        summary = summary(document),
    )
}

/// The document as HTML: its title and description, then each tag with its operations.
fn summary(document: &OpenApi) -> String {
    let mut html = String::from("<main id=\"api-summary\">\n");
    let _ = writeln!(html, "<h1>{}</h1>", escape(&document.info.title));
    paragraphs(&mut html, document.info.description.as_deref());

    let server = document
        .servers
        .first()
        .map_or("", |server| server.url.trim_end_matches('/'));
    let operations: Vec<(&str, &str, &Operation)> = document
        .paths
        .iter()
        .flat_map(|(path, item)| {
            item.operations
                .iter()
                .map(move |(method, operation)| (path.as_str(), method.as_str(), operation))
        })
        .collect();

    let groups = document
        .tags
        .iter()
        .map(|tag| (Some(tag.name.as_str()), tag.description.as_deref()))
        .chain([(None, None)]);
    for (tag, description) in groups {
        let tagged: Vec<_> = operations
            .iter()
            .filter(|(_, _, operation)| operation.tags.first().map(String::as_str) == tag)
            .collect();
        if tag.is_none() && tagged.is_empty() {
            continue;
        }
        html.push_str("<section>\n");
        let _ = writeln!(html, "<h2>{}</h2>", escape(tag.unwrap_or("Other operations")));
        paragraphs(&mut html, description);
        for (path, method, operation) in tagged {
            operation_html(&mut html, server, path, method, operation);
        }
        html.push_str("</section>\n");
    }
    html.push_str("</main>");
    html
}

fn operation_html(html: &mut String, server: &str, path: &str, method: &str, operation: &Operation) {
    let method = method.to_uppercase();
    let url = escape(&format!("{server}{path}"));
    html.push_str("<article>\n");
    match &operation.summary {
        Some(summary) => {
            let _ = writeln!(html, "<h3>{}</h3>", escape(summary));
            let _ = writeln!(html, "<p><code>{method}</code> <code>{url}</code></p>");
        }
        None => {
            let _ = writeln!(html, "<h3><code>{method}</code> <code>{url}</code></h3>");
        }
    }
    paragraphs(html, operation.description.as_deref());
    if !operation.parameters.is_empty() {
        html.push_str(
            "<table>\n<thead><tr><th>Parameter</th><th>In</th><th>Required</th><th>Description</th></tr></thead>\n<tbody>\n",
        );
        for parameter in &operation.parameters {
            let location = match parameter.location {
                ParameterLocation::Path => "path",
                ParameterLocation::Query => "query",
                ParameterLocation::Header => "header",
                ParameterLocation::Cookie => "cookie",
            };
            let _ = writeln!(
                html,
                "<tr><td><code>{}</code></td><td>{location}</td><td>{}</td><td>{}</td></tr>",
                escape(&parameter.name),
                if parameter.required { "Yes" } else { "No" },
                escape(parameter.description.as_deref().unwrap_or("")),
            );
        }
        html.push_str("</tbody>\n</table>\n");
    }
    html.push_str("</article>\n");
}

/// Markdown text as escaped paragraphs, split at blank lines.
fn paragraphs(html: &mut String, text: Option<&str>) {
    for paragraph in text
        .unwrap_or("")
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let _ = writeln!(html, "<p>{}</p>", escape(paragraph));
    }
}

/// Markdown as one line of plain text, cut at a word to about 160 characters.
fn meta_description(markdown: &str) -> String {
    // Headings, quotes, and list items lose their markers.
    let lines: Vec<&str> = markdown
        .lines()
        .map(|line| {
            let line = line.trim_start().trim_start_matches(['#', '>']).trim_start();
            line.strip_prefix("- ").unwrap_or(line)
        })
        .collect();
    let markdown = lines.join("\n");

    let mut text = String::new();
    let mut chars = markdown.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // `[text](url)` keeps its text.
            '[' => {}
            ']' if chars.peek() == Some(&'(') => {
                for c in chars.by_ref() {
                    if c == ')' {
                        break;
                    }
                }
            }
            '*' | '`' => {}
            _ => text.push(c),
        }
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let text = words.join(" ");
    if text.chars().count() <= DESCRIPTION_LENGTH {
        return text;
    }
    let mut cut = String::new();
    for word in words {
        if cut.chars().count() + word.chars().count() + 1 > DESCRIPTION_LENGTH - 1 {
            break;
        }
        if !cut.is_empty() {
            cut.push(' ');
        }
        cut.push_str(word);
    }
    cut.push('…');
    cut
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_descriptions_are_plain_and_short() {
        assert_eq!(
            meta_description(
                "# Airports\n\nEvery **airport**, from [OurAirports](https://ourairports.com).\n\n- Search by `ICAO` code\n- C# and Rust clients"
            ),
            "Airports Every airport, from OurAirports. Search by ICAO code C# and Rust clients"
        );

        let long = "word ".repeat(60);
        let description = meta_description(&long);
        assert!(description.chars().count() <= DESCRIPTION_LENGTH, "{description}");
        assert!(description.ends_with("word…"), "{description}");
    }
}
