//! Port of the Kotlin core's `dictionary/HiroiCollection.kt`.
//!
//! Hiroi's dictionary collection: a zip of the dictionaries' own files (`DictionaryFile`, as
//! `DictionaryFile::write_portable` writes them), so importing one is copying them and making their
//! keys again, with nothing to parse. [MANIFEST] comes first and lists them in their order with
//! their switches; each file also says itself which dictionary it is.

use std::io::{self, Read, Seek};

use serde_json::{Map, Value, json};

use crate::org_json::{coerce_int, opt_bool, opt_string};
use crate::share::zip_start;

pub const MANIFEST: &str = "hiroi-dictionaries.json";

/// Increases if the zip's layout changes (the files' own format is `DictionaryFile::FORMAT`).
/// 1 held SQLite files, which aren't read any more.
pub const VERSION: i32 = 2;

/// What a dictionary's file in the zip ends with
pub const EXTENSION: &str = ".hd";

/// A dictionary in the collection: its file in the zip, and whether it's turned on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Item {
    pub title: String,
    pub path: String,
    pub enabled: bool,
}

impl Item {
    pub fn new(title: impl Into<String>, path: impl Into<String>, enabled: bool) -> Self {
        Item {
            title: title.into(),
            path: path.into(),
            enabled,
        }
    }
}

/// Why a manifest can't be read (Kotlin's IllegalArgumentException and JSONException)
#[derive(Debug, thiserror::Error)]
pub enum CollectionError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// The manifest of `items`, indented by one space as org.json's `toString(1)`
pub fn manifest(items: &[Item]) -> String {
    let dictionaries: Vec<Value> = items
        .iter()
        .map(|item| json!({"title": item.title, "path": item.path, "enabled": item.enabled}))
        .collect();
    let mut manifest = Map::new();
    manifest.insert("hiroiDictionaries".into(), VERSION.into());
    manifest.insert("dictionaries".into(), Value::Array(dictionaries));
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" "));
    serde::Serialize::serialize(&Value::Object(manifest), &mut serializer).expect("JSON to memory");
    String::from_utf8(out).expect("JSON is UTF-8")
}

/// The items of manifest `json`; an error if it isn't one, or one of a newer Hiroi.
pub fn items(json: &str) -> Result<Vec<Item>, CollectionError> {
    let manifest: Value = serde_json::from_str(json)?;
    if !manifest.is_object() {
        return Err(CollectionError::Invalid("A JSONObject text must begin with '{'".into()));
    }
    let version = coerce_int(manifest.get("hiroiDictionaries"), 0) as i32;
    if version < 1 {
        return Err(CollectionError::Invalid("Not a Hiroi dictionary collection".into()));
    }
    if version < VERSION {
        return Err(CollectionError::Invalid(
            "This collection is from an older Hiroi, whose dictionary files this one doesn't read: import the dictionaries again".into(),
        ));
    }
    if version > VERSION {
        return Err(CollectionError::Invalid("This collection is from a newer Hiroi".into()));
    }
    let Some(Value::Array(list)) = manifest.get("dictionaries") else {
        return Ok(Vec::new());
    };
    list.iter()
        .enumerate()
        .map(|(i, item)| {
            if !item.is_object() {
                return Err(CollectionError::Invalid(format!("JSONArray[{i}] is not a JSONObject.")));
            }
            let Some(Value::String(path)) = item.get("path") else {
                return Err(CollectionError::Invalid("JSONObject[\"path\"] not a string.".into()));
            };
            Ok(Item::new(opt_string(item, "title"), path.clone(), opt_bool(item, "enabled", true)))
        })
        .collect()
}

/// The path of the `n`th dictionary's file in the zip
pub fn path(n: usize) -> String {
    format!("dictionaries/{n}{EXTENSION}")
}

/// Whether the zip `input` gives is a collection rather than a Yomitan dictionary: whether its
/// first entry is [MANIFEST], as collections have it. Only that entry's header is read, and
/// `input` is put back where it was.
pub fn is_collection(input: &mut (impl Read + Seek)) -> io::Result<bool> {
    Ok(zip_start::first_entry(input)?.as_deref() == Some(MANIFEST))
}

#[cfg(test)]
#[path = "hiroi_collection_tests.rs"]
mod tests;
