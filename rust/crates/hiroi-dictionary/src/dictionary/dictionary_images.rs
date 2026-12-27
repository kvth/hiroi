//! Port of the Kotlin core's `dictionary/DictionaryImages.kt`.
//!
//! Dictionary images the way Yomitan imports them (dictionary-importer.js, media-util.js).

use std::borrow::Cow;
use std::fmt;
use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::{Map, Value};

use crate::org_json;

/// An image of a dictionary, as Yomitan keeps it in its media table; [read](Self::read) gives its bytes.
#[derive(Clone)]
pub struct DictionaryMedia {
    pub path: String,
    pub media_type: String,
    pub width: i32,
    pub height: i32,
    reader: Arc<dyn Fn() -> std::io::Result<Vec<u8>> + Send + Sync>,
}

impl DictionaryMedia {
    pub fn new(
        path: impl Into<String>,
        media_type: impl Into<String>,
        width: i32,
        height: i32,
        read: impl Fn() -> std::io::Result<Vec<u8>> + Send + Sync + 'static,
    ) -> Self {
        DictionaryMedia {
            path: path.into(),
            media_type: media_type.into(),
            width,
            height,
            reader: Arc::new(read),
        }
    }

    /// The image's bytes
    pub fn read(&self) -> std::io::Result<Vec<u8>> {
        (self.reader)()
    }
}

impl fmt::Debug for DictionaryMedia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DictionaryMedia")
            .field("path", &self.path)
            .field("media_type", &self.media_type)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// The media type of an image file, by its extension, or None if it isn't one Yomitan takes.
pub fn media_type(path: &str) -> Option<&'static str> {
    let extension = path.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase();
    Some(match extension.as_str() {
        "apng" => "image/apng",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "ico" | "cur" => "image/x-icon",
        "jpg" | "jpeg" | "jfif" | "pjpeg" | "pjp" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        "webp" => "image/webp",
        _ => return None,
    })
}

// Java's \s and \d are ASCII only
static SVG_ROOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<svg\b[^>]*>").unwrap());
static SVG_WIDTH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bwidth[ \t\n\x0B\f\r]*=[ \t\n\x0B\f\r]*["'][ \t\n\x0B\f\r]*([0-9.]+)"#).unwrap());
static SVG_HEIGHT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bheight[ \t\n\x0B\f\r]*=[ \t\n\x0B\f\r]*["'][ \t\n\x0B\f\r]*([0-9.]+)"#).unwrap());
static SVG_VIEW_BOX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\bviewBox[ \t\n\x0B\f\r]*=[ \t\n\x0B\f\r]*["']([^"']+)"#).unwrap());
static SVG_SEPARATORS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\n\x0B\f\r,]+").unwrap());

/// An SVG's size from its width/height, or else its viewBox; None if it states neither.
pub fn svg_size(svg: &str) -> Option<(i32, i32)> {
    let root = SVG_ROOT.find(svg)?.as_str();
    let attribute = |regex: &Regex| regex.captures(root).and_then(|c| c[1].parse::<f64>().ok());
    if let (Some(width), Some(height)) = (attribute(&SVG_WIDTH), attribute(&SVG_HEIGHT)) {
        return Some((width as i32, height as i32));
    }
    let view_box = SVG_VIEW_BOX.captures(root)?;
    let numbers: Vec<f64> = SVG_SEPARATORS
        .split(view_box[1].trim())
        .filter_map(|n| n.parse::<f64>().ok())
        .collect();
    (numbers.len() == 4).then(|| (numbers[2] as i32, numbers[3] as i32))
}

/// A glossary (term bank JSON array) with its images as Yomitan stores them after importing:
/// width and height become the image's own size (`size` of its path), and those the
/// dictionary gave become preferredWidth / preferredHeight. Images the dictionary doesn't
/// include are left as they are.
pub fn prepare<'a>(glossary: &'a str, size: impl Fn(&str) -> Option<(i32, i32)>) -> Cow<'a, str> {
    if !glossary.contains("\"path\"") {
        return Cow::Borrowed(glossary);
    }
    let Ok(Value::Array(mut items)) = serde_json::from_str::<Value>(glossary) else {
        return Cow::Borrowed(glossary);
    };
    let mut changed = false;
    for item in items.iter_mut() {
        let Value::Object(object) = item else { continue };
        let kind = object.get("type").and_then(Value::as_str).map(str::to_string);
        match kind.as_deref() {
            Some("image") => {
                if let Some(mut image) = image(object, &size) {
                    image.insert("type".into(), "image".into());
                    *item = Value::Object(image);
                    changed = true;
                }
            }
            Some("structured-content") if structured(object.get_mut("content"), &size) => changed = true,
            _ => {}
        }
    }
    if !changed {
        return Cow::Borrowed(glossary);
    }
    let mut items = Value::Array(items);
    org_json_numbers(&mut items);
    Cow::Owned(items.to_string())
}

/// org.json writes a whole number as one, without ".0": so are the glossary's
fn org_json_numbers(value: &mut Value) {
    match value {
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 {
                *value = Value::from(f as i64);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(org_json_numbers),
        Value::Object(o) => o.values_mut().for_each(org_json_numbers),
        _ => {}
    }
}

/// Rewrites the img elements in `node`; true if any changed.
fn structured(node: Option<&mut Value>, size: &impl Fn(&str) -> Option<(i32, i32)>) -> bool {
    match node {
        Some(Value::Array(a)) => {
            let mut any = false;
            for child in a.iter_mut() {
                any |= structured(Some(child), size);
            }
            any
        }
        Some(node @ Value::Object(_)) => {
            let Value::Object(object) = node else { unreachable!() };
            if object.get("tag").is_some_and(|t| org_json::text(Some(t)) == "img") {
                let Some(mut image) = image(object, size) else {
                    return false;
                };
                image.insert("tag".into(), "img".into());
                for extra in ["verticalAlign", "border", "borderRadius", "sizeUnits"] {
                    if let Some(v) = object.get(extra) {
                        image.insert(extra.into(), v.clone());
                    }
                }
                *node = Value::Object(image);
                true
            } else {
                structured(object.get_mut("content"), size)
            }
        }
        _ => false,
    }
}

/// dictionary-importer.js, _createImageData; None if the image isn't in the dictionary.
fn image(source: &Map<String, Value>, size: &impl Fn(&str) -> Option<(i32, i32)>) -> Option<Map<String, Value>> {
    let path = source.get("path").map(|v| org_json::text(Some(v))).filter(|p| !p.is_empty())?;
    let (width, height) = size(&path)?;
    let mut target = Map::new();
    target.insert("path".into(), path.into());
    target.insert("width".into(), width.into());
    target.insert("height".into(), height.into());
    if let Some(n @ Value::Number(_)) = source.get("width") {
        target.insert("preferredWidth".into(), n.clone());
    }
    if let Some(n @ Value::Number(_)) = source.get("height") {
        target.insert("preferredHeight".into(), n.clone());
    }
    for key in ["title", "alt", "description", "imageRendering", "appearance"] {
        if let Some(s @ Value::String(_)) = source.get(key) {
            target.insert(key.into(), s.clone());
        }
    }
    for key in ["pixelated", "background", "collapsed", "collapsible"] {
        if let Some(b @ Value::Bool(_)) = source.get(key) {
            target.insert(key.into(), b.clone());
        }
    }
    Some(target)
}

#[cfg(test)]
#[path = "dictionary_images_tests.rs"]
mod tests;
