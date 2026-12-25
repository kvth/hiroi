//! Port of the Kotlin core's `anki/StructuredHtml.kt`.
//!
//! Renders a Yomitan glossary item as HTML for the results page, as Yomitan's popup shows it:
//! structured content keeps its elements, inline styles and data attributes (as data-sc-*), which
//! the dictionaries' styles.css use, and images are shown from the dictionary (`media`).

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

use crate::anki::anki_connect::base64;
use crate::anki::furigana::html;
use crate::dictionary::dictionary_images::DictionaryMedia;
use crate::kanji_drawings::java_fixed;
use crate::org_json::{opt_bool, opt_string};

/// Images larger than this aren't put into the page.
const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;

const ELEMENTS: [&str; 17] = [
    "ruby", "rt", "rp", "table", "thead", "tbody", "tfoot", "tr", "td", "th", "span", "div", "ol", "ul", "li", "details", "summary",
];

/// [item_with] without the dictionary's images
pub fn item(item: &Value) -> String {
    item_with(item, &|_| None)
}

/// A glossary item: a string, or a `text`, `structured-content` or `image` object; anything else
/// (the `[term, [rules]]` deinflection items) has nothing to show.
pub fn item_with(item: &Value, media: &dyn Fn(&str) -> Option<DictionaryMedia>) -> String {
    match item {
        Value::String(s) => text(s),
        Value::Object(_) => match opt_string(item, "type").as_str() {
            "text" => text(&opt_string(item, "text")),
            "structured-content" => {
                let mut out = String::new();
                node(item.get("content"), &mut out, media);
                out
            }
            "image" => {
                let mut out = String::new();
                image(item, media, &mut out);
                let description = opt_string(item, "description");
                if !description.is_empty() {
                    out.push_str("<div class=\"gloss-image-description\">");
                    out.push_str(&text(&description));
                    out.push_str("</div>");
                }
                out
            }
            _ => String::new(),
        },
        _ => String::new(), // [term, [rules]] deinflection items have nothing to show
    }
}

/// org.json's `opt(key) as? Number`
fn number(data: &Value, key: &str) -> Option<f64> {
    data.get(key).and_then(Value::as_f64)
}

/// An image as Yomitan's StructuredContentGenerator lays it out: the preferred size the
/// dictionary gave (px, or em with sizeUnits "em"), else the image's own, keeping its aspect
/// ratio, never wider than the page. Without the image, its alt text or "Image".
fn image(data: &Value, media: &dyn Fn(&str) -> Option<DictionaryMedia>, out: &mut String) {
    let path = opt_string(data, "path");
    let found = media(&path);
    let width = number(data, "width").or_else(|| found.as_ref().map(|f| f.width as f64)).unwrap_or(100.0);
    let height = number(data, "height").or_else(|| found.as_ref().map(|f| f.height as f64)).unwrap_or(100.0);
    let preferred_width = number(data, "preferredWidth");
    let preferred_height = number(data, "preferredHeight");
    let inverse_aspect = match (preferred_width, preferred_height) {
        (Some(w), Some(h)) => h / w,
        _ => height / width,
    };
    let used = preferred_width.or_else(|| preferred_height.map(|h| h / inverse_aspect)).unwrap_or(width);
    let unit = if opt_string(data, "sizeUnits") == "em" && (preferred_width.is_some() || preferred_height.is_some()) {
        "em"
    } else {
        "px"
    };
    let rendering = {
        let r = opt_string(data, "imageRendering");
        if !r.is_empty() {
            r
        } else if opt_bool(data, "pixelated", false) {
            "pixelated".to_string()
        } else {
            "auto".to_string()
        }
    };
    let mut style = format!("display:inline-block;max-width:100%;width:{}{unit};", fmt(used));
    for (key, css) in [("verticalAlign", "vertical-align"), ("border", "border"), ("borderRadius", "border-radius")] {
        let value = opt_string(data, key);
        if !value.is_empty() {
            style.push_str(&format!("{css}:{value};"));
        }
    }
    let collapsed = opt_bool(data, "collapsed", false);
    if collapsed {
        out.push_str("<details class=\"gloss-image\"><summary>Image</summary>");
    }
    out.push_str("<span class=\"gloss-image\" style=\"");
    out.push_str(&html::escape(&style));
    out.push('"');
    let title = opt_string(data, "title");
    if !title.is_empty() {
        out.push_str(&format!(" title=\"{}\"", html::escape(&title)));
    }
    out.push('>');
    let bytes = found.as_ref().and_then(|f| f.read().ok()).filter(|b| b.len() <= MAX_IMAGE_BYTES);
    match (&found, bytes) {
        (Some(found), Some(bytes)) => {
            out.push_str(&format!("<img src=\"data:{};base64,{}\"", found.media_type, base64(&bytes)));
            out.push_str(&format!(" alt=\"{}\"", html::escape(&opt_string(data, "alt"))));
            out.push_str(&format!(
                " style=\"display:block;width:100%;height:auto;aspect-ratio:{};image-rendering:{}\">",
                fmt(1.0 / inverse_aspect),
                html::escape(&rendering)
            ));
        }
        _ => {
            let alt = opt_string(data, "alt");
            out.push('[');
            out.push_str(&html::escape(if alt.is_empty() { "Image" } else { &alt }));
            out.push(']');
        }
    }
    out.push_str("</span>");
    if collapsed {
        out.push_str("</details>");
    }
}

fn fmt(value: f64) -> String {
    if value % 1.0 == 0.0 {
        (value as i64).to_string()
    } else {
        java_fixed(value, 4).trim_end_matches('0').to_string()
    }
}

fn text(text: &str) -> String {
    html::escape(text).replace('\n', "<br>")
}

fn node(node: Option<&Value>, out: &mut String, media: &dyn Fn(&str) -> Option<DictionaryMedia>) {
    match node {
        Some(Value::String(s)) => out.push_str(&text(s)),
        Some(Value::Array(a)) => {
            for (i, n) in a.iter().enumerate() {
                // Jitendex's labels (5-dan, transitive) are adjacent spans; without the dictionary's
                // CSS they'd run together, so put a space between them.
                if i > 0 && is_label(&a[i - 1]) && is_label(n) {
                    out.push(' ');
                }
                self::node(Some(n), out, media);
            }
        }
        Some(n @ Value::Object(_)) => {
            let tag = opt_string(n, "tag");
            if tag == "br" {
                out.push_str("<br>");
            } else if tag == "img" {
                image(n, media, out);
            } else if ELEMENTS.contains(&tag.as_str()) || tag == "a" {
                let href = if tag == "a" { opt_string(n, "href") } else { String::new() };
                // A link out (a dictionary's to Wikipedia) stays a link, which the app opens in the
                // browser; any other is a span, a link to another word looking it up when tapped
                let external = is_web_link(&href);
                let name = match tag.as_str() {
                    "a" if external => "a",
                    "a" => "span",
                    tag => tag,
                };
                out.push('<');
                out.push_str(name);
                attributes(n, out);
                if external {
                    out.push_str(&format!(" class=\"link external\" href=\"{}\"", html::escape(href.trim())));
                } else if tag == "a"
                    && let Some(query) = link_query(&href)
                {
                    // A link to another word (Yomitan's "?query=…"): tapping it in the results looks that up
                    out.push_str(&format!(" class=\"link\" data-query=\"{}\"", html::escape(&query)));
                }
                out.push('>');
                self::node(n.get("content"), out, media);
                out.push_str(&format!("</{name}>"));
            } else {
                self::node(n.get("content"), out, media);
            }
        }
        _ => {}
    }
}

/// Whether a dictionary's link `href` leads to a web page (http or https), which the results
/// keep as a link for the app to open in the browser; anything else (javascript:, file:, an
/// app's scheme) isn't followed
pub fn is_web_link(href: &str) -> bool {
    let href = href.trim();
    let scheme = href.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    matches!(scheme.as_deref(), Some("http" | "https"))
        && href.split_once(':').is_some_and(|(_, rest)| rest.starts_with("//") && rest.len() > 2)
        && !href.chars().any(char::is_control)
}

/// The word a dictionary's link `href` searches for: Yomitan's `?query=食べる&wildcards=off`
pub fn link_query(href: &str) -> Option<String> {
    let rest = href.strip_prefix('?')?;
    let value = rest.split('&').find(|p| p.starts_with("query="))?.strip_prefix("query=")?;
    url_decode(value).filter(|q| !q.trim().is_empty())
}

/// Java's `URLDecoder.decode(value, "UTF-8")`: + is a space, %XX a byte; None where Java throws
/// (a % without two hex digits after it)
pub(crate) fn url_decode(value: &str) -> Option<String> {
    let mut out = String::new();
    let mut bytes: Vec<u8> = Vec::new();
    let chars: Vec<char> = value.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            while i < chars.len() && chars[i] == '%' {
                let hex: String = chars.get(i + 1..i + 3)?.iter().collect();
                if hex.starts_with(['+', '-']) {
                    return None;
                }
                bytes.push(u8::from_str_radix(&hex, 16).ok()?);
                i += 3;
            }
            out.push_str(&String::from_utf8_lossy(&bytes));
            bytes.clear();
        } else {
            out.push(if chars[i] == '+' { ' ' } else { chars[i] });
            i += 1;
        }
    }
    Some(out)
}

fn is_label(node: &Value) -> bool {
    node.get("data").filter(|d| d.is_object()).is_some_and(|d| opt_string(d, "class") == "tag")
}

/// A JSON value as Kotlin's string templates write it: a string as it is, anything else as JSON
fn value_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn attributes(node: &Value, out: &mut String) {
    if let Some(Value::Object(data)) = node.get("data") {
        for key in data.keys() {
            let value = match &data[key] {
                Value::Null => String::new(),
                v => value_text(v),
            };
            out.push_str(&format!(" data-sc-{}=\"{}\"", kebab(key), html::escape(&value)));
        }
    }
    if let Some(Value::Object(style)) = node.get("style") {
        let css: Vec<String> = style
            .iter()
            .map(|(key, value)| match value {
                Value::Number(n) => format!("{}:{n}em", kebab(key)),
                v => format!("{}:{}", kebab(key), value_text(v)),
            })
            .collect();
        let css = css.join(";");
        if !css.is_empty() {
            out.push_str(&format!(" style=\"{}\"", html::escape(&css)));
        }
    }
    for (json, html) in [("title", "title"), ("lang", "lang"), ("colSpan", "colspan"), ("rowSpan", "rowspan")] {
        if let Some(v) = node.get(json) {
            out.push_str(&format!(" {html}=\"{}\"", html::escape(&value_text(v))));
        }
    }
}

static UPPER: LazyLock<Regex> = LazyLock::new(|| Regex::new("([A-Z])").unwrap());

fn kebab(key: &str) -> String {
    UPPER.replace_all(key, |m: &Captures| format!("-{}", m[0].to_lowercase())).into_owned()
}

#[cfg(test)]
#[path = "structured_html_tests.rs"]
mod tests;
