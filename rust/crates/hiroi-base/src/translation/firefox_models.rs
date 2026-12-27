//! Port of the Kotlin core's `translation/FirefoxModels.kt`.
//!
//! Firefox's translation models, which Hiroi translates with on the phone (Slimt in the app): one
//! for each language to or from English, taken as Firefox takes them, from Mozilla's Remote
//! Settings list of their files ([RECORDS_URL]).

use std::cmp::Ordering;

use indexmap::IndexMap;
use serde_json::Value;

use crate::org_json::opt_string;

pub const RECORDS_URL: &str = "https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models/records";
const ATTACHMENTS_URL: &str = "https://firefox-settings-attachments.cdn.mozilla.net/";

/// The language Firefox translates through: Japanese → English → German
pub const PIVOT: &str = "en";

/// A file of a model: what it is (`type_`: "model", "lex" the shortlist, "vocab", or "srcvocab"
/// and "trgvocab" where the two languages have one each), and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct File {
    pub type_: String,
    pub name: String,
    pub size: i64,
    pub sha256: String,
    pub location: String,
}

impl File {
    pub fn url(&self) -> String {
        format!("{ATTACHMENTS_URL}{}", self.location)
    }
}

/// The model translating `from` into `to`, in Firefox's codes ([code])
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Model {
    pub from: String,
    pub to: String,
    pub version: String,
    pub files: Vec<File>,
}

impl Model {
    pub fn size(&self) -> i64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn file(&self, type_: &str) -> Option<&File> {
        self.files.iter().find(|f| f.type_ == type_)
    }

    /// A model, a shortlist, and one vocabulary or both
    pub fn complete(&self) -> bool {
        self.file("model").is_some()
            && self.file("lex").is_some()
            && (self.file("vocab").is_some() || (self.file("srcvocab").is_some() && self.file("trgvocab").is_some()))
    }
}

/// Remote Settings' answer wasn't what it should be (where Kotlin's org.json throws)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Unexpected records: {0}", self.0)
    }
}

impl std::error::Error for Error {}

/// Firefox's code for one of Hiroi's languages (TargetLanguage): Chinese is simplified Chinese.
pub fn code(language: &str) -> String {
    if language == "zh" { "zh-Hans".into() } else { language.into() }
}

/// The language pairs `source` → `target` goes through, in Firefox's codes: one where either
/// is English, else to English and from it.
pub fn pairs(source: &str, target: &str) -> Vec<(String, String)> {
    let from = code(source);
    let to = code(target);
    if from == PIVOT || to == PIVOT {
        vec![(from, to)]
    } else {
        vec![(from, PIVOT.into()), (PIVOT.into(), to)]
    }
}

fn get_string(o: &Value, key: &str) -> Result<String, Error> {
    o.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error(format!("no {key}")))
}

fn get_long(o: &Value, key: &str) -> Result<i64, Error> {
    match o.get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or_else(|| Error(format!("no {key}")))
}

/// The model for each language pair in `records` (Remote Settings' answer) that desktop
/// Firefox's release would take: the newest complete one of the files meant for it. Firefox
/// for Android has smaller models for some pairs (Japanese → English), translating a little
/// worse.
pub fn models(records: &str) -> Result<IndexMap<(String, String), Model>, Error> {
    let json: Value = serde_json::from_str(records).map_err(|e| Error(e.to_string()))?;
    let list = json.get("data").and_then(Value::as_array).ok_or_else(|| Error("no data".into()))?;
    let mut versions: IndexMap<(String, String, String), Vec<File>> = IndexMap::new();
    for record in list {
        if !record.is_object() {
            return Err(Error("a record isn't an object".into()));
        }
        if !for_desktop(&opt_string(record, "filter_expression")) {
            continue;
        }
        let version = opt_string(record, "version");
        if parse(&version).is_none() {
            continue;
        }
        let Some(attachment) = record.get("attachment").filter(|a| a.is_object()) else {
            continue;
        };
        let file = File {
            type_: get_string(record, "fileType")?,
            name: get_string(record, "name")?,
            size: get_long(attachment, "size")?,
            sha256: get_string(attachment, "hash")?,
            location: get_string(attachment, "location")?,
        };
        let key = (get_string(record, "fromLang")?, get_string(record, "toLang")?, version);
        versions.entry(key).or_default().push(file);
    }
    let mut by_pair: IndexMap<(String, String), Model> = IndexMap::new();
    for ((from, to, version), files) in versions {
        let model = Model { from, to, version, files };
        if !model.complete() {
            continue;
        }
        let pair = (model.from.clone(), model.to.clone());
        match by_pair.get(&pair) {
            // The first of the newest, as maxWith
            Some(best) if compare_versions(&parse(&best.version).unwrap(), &parse(&model.version).unwrap()) != Ordering::Less => {}
            _ => {
                by_pair.insert(pair, model);
            }
        }
    }
    Ok(by_pair)
}

/// Whether desktop Firefox's release takes a file with this condition: one with none, or one
/// that's only kept from Android's release; not those for Android, or for Nightly or Beta only.
pub fn for_desktop(filter: &str) -> bool {
    crate::screen_text::is_blank(filter) || filter.contains("env.appinfo.OS != 'Android'")
}

/// A version's numbers (2.1 → [2, 1]); none for a test version (2.0a1)
fn parse(version: &str) -> Option<Vec<i32>> {
    version
        .split('.')
        .map(|part| part.parse::<i32>().ok().filter(|_| !part.starts_with('+')))
        .collect()
}

fn compare_versions(a: &[i32], b: &[i32]) -> Ordering {
    for i in 0..a.len().max(b.len()) {
        let difference = a.get(i).copied().unwrap_or(0).cmp(&b.get(i).copied().unwrap_or(0));
        if difference != Ordering::Equal {
            return difference;
        }
    }
    Ordering::Equal
}

#[cfg(test)]
#[path = "firefox_models_tests.rs"]
mod tests;
