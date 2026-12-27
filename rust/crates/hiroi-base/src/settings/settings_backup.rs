//! Port of the Kotlin core's `settings/SettingsBackup.kt`.
//!
//! Hiroi's settings as one JSON file, to move them to another phone or keep a copy: every
//! settings file (see [FILES]) with its values, and the dictionaries' order and on/off switches
//! by title (the dictionaries themselves go in a collection), for each profile (Profiles). API
//! keys are only in it if asked for; importing a file without them keeps the keys this phone has.
//!
//! The default profile's settings are at the top, as before there were profiles; "profiles" lists
//! every profile, the default one first, each with its name and apps and the others with their
//! settings. A file without it has one profile's settings.
//!
//! Values are JSON's own: text, true/false, whole numbers (Android's int settings), lists of text
//! (string sets). Kotlin's `Any?` values are [PrefValue]s.

use indexmap::IndexMap;
use serde_json::{Map, Value};

use super::key_value_store::StringSet;
use super::profiles::DEFAULT_NAME;
use crate::org_json::{coerce_bool, coerce_int, opt_string};

pub const FORMAT: &str = "hiroi-settings";
pub const VERSION: i64 = 1;

/// The settings files, by their SharedPreferences name; each profile has its own (Profiles' `file`).
pub const FILES: [&str; 8] = ["hiroi", "dictionaries", "audio", "translation", "share", "anki", "marks", "kanji"];

/// A value of a settings file: what SharedPreferences keeps (and what a backup reads back)
#[derive(Debug, Clone, PartialEq)]
pub enum PrefValue {
    String(String),
    Boolean(bool),
    Int(i32),
    Long(i64),
    Float(f32),
    StringSet(StringSet),
}

impl From<&str> for PrefValue {
    fn from(s: &str) -> Self {
        PrefValue::String(s.to_string())
    }
}

impl From<String> for PrefValue {
    fn from(s: String) -> Self {
        PrefValue::String(s)
    }
}

impl From<bool> for PrefValue {
    fn from(b: bool) -> Self {
        PrefValue::Boolean(b)
    }
}

impl From<i32> for PrefValue {
    fn from(i: i32) -> Self {
        PrefValue::Int(i)
    }
}

impl From<StringSet> for PrefValue {
    fn from(s: StringSet) -> Self {
        PrefValue::StringSet(s)
    }
}

/// A settings file's values, by key
pub type PrefFile = IndexMap<String, PrefValue>;

/// Settings files by name
pub type Preferences = IndexMap<String, PrefFile>;

/// A dictionary's place in the order (the list's) and whether it's on
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DictionaryState {
    pub title: String,
    pub enabled: bool,
}

impl DictionaryState {
    pub fn new(title: &str, enabled: bool) -> Self {
        DictionaryState {
            title: title.into(),
            enabled,
        }
    }
}

/// A profile's settings: its name, the apps it's for, its settings files and its dictionaries' order and switches
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSettings {
    pub name: String,
    pub apps: StringSet,
    pub preferences: Preferences,
    pub dictionaries: Vec<DictionaryState>,
}

/// A settings file read: the default profile's `preferences` and `dictionaries`, and all
/// `profiles` (none in a file of one profile's settings)
#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    pub preferences: Preferences,
    pub dictionaries: Vec<DictionaryState>,
    pub includes_keys: bool,
    pub app: String,
    pub exported: String,
    pub profiles: Vec<ProfileSettings>,
}

/// Not a settings file (Kotlin's IllegalArgumentException), with why
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

const NOT_SETTINGS: &str = "Not a Hiroi settings file";

/// The settings file of `profiles`, the default one first
pub fn to_json(profiles: &[ProfileSettings], include_keys: bool, app: &str, exported: &str) -> Value {
    let default = &profiles[0];
    let mut o = Map::new();
    o.insert("format".into(), FORMAT.into());
    o.insert("version".into(), VERSION.into());
    o.insert("app".into(), app.into());
    o.insert("exported".into(), exported.into());
    o.insert("includesKeys".into(), include_keys.into());
    o.insert("preferences".into(), files_json(&default.preferences, include_keys));
    o.insert("dictionaries".into(), dictionaries_json(&default.dictionaries));
    let list = profiles
        .iter()
        .enumerate()
        .map(|(i, profile)| {
            let mut p = Map::new();
            p.insert("name".into(), profile.name.clone().into());
            p.insert("apps".into(), sorted(&profile.apps));
            if i > 0 {
                p.insert("preferences".into(), files_json(&profile.preferences, include_keys));
                p.insert("dictionaries".into(), dictionaries_json(&profile.dictionaries));
            }
            Value::Object(p)
        })
        .collect();
    o.insert("profiles".into(), Value::Array(list));
    Value::Object(o)
}

fn sorted(set: &StringSet) -> Value {
    let mut list: Vec<&String> = set.iter().collect();
    list.sort();
    Value::from(list.into_iter().cloned().collect::<Vec<_>>())
}

fn files_json(preferences: &Preferences, include_keys: bool) -> Value {
    let mut files = Map::new();
    for name in FILES {
        let Some(values) = preferences.get(name) else { continue };
        let values = if include_keys { values.clone() } else { without_keys(name, values) };
        let mut keys: Vec<&String> = values.keys().collect();
        keys.sort();
        let file: Map<String, Value> = keys.into_iter().map(|key| (key.clone(), encode(&values[key]))).collect();
        files.insert(name.into(), Value::Object(file));
    }
    Value::Object(files)
}

fn dictionaries_json(dictionaries: &[DictionaryState]) -> Value {
    Value::Array(
        dictionaries
            .iter()
            .map(|d| serde_json::json!({"title": d.title, "enabled": d.enabled}))
            .collect(),
    )
}

/// Reads a settings file; [Error] for anything else.
pub fn parse(text: &str) -> Result<Backup, Error> {
    let json: Value = serde_json::from_str(text)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| Error(NOT_SETTINGS.into()))?;
    if opt_string(&json, "format") != FORMAT {
        return Err(Error(NOT_SETTINGS.into()));
    }
    let version = coerce_int(json.get("version"), 0);
    if !(1..=VERSION).contains(&version) {
        return Err(Error(format!("Made by a newer Hiroi (settings version {version})")));
    }
    let preferences = parse_files(&json)?;
    let dictionaries = parse_dictionaries(&json)?;
    let mut profiles = Vec::new();
    if let Some(Value::Array(list)) = json.get("profiles") {
        for (i, o) in list.iter().enumerate() {
            if !o.is_object() {
                return Err(Error(format!("Profile {i} isn't an object")));
            }
            let apps = match o.get("apps") {
                Some(Value::Array(a)) => a.iter().map(|s| s.as_str().map(str::to_string)).collect::<Option<StringSet>>(),
                _ => Some(StringSet::new()),
            }
            .ok_or_else(|| Error(format!("Profile {i}'s apps aren't text")))?;
            let name = opt_string(o, "name");
            profiles.push(ProfileSettings {
                name: if crate::screen_text::is_blank(&name) {
                    DEFAULT_NAME.into()
                } else {
                    name
                },
                apps,
                preferences: if i == 0 { preferences.clone() } else { parse_files(o)? },
                dictionaries: if i == 0 { dictionaries.clone() } else { parse_dictionaries(o)? },
            });
        }
    }
    Ok(Backup {
        preferences,
        dictionaries,
        includes_keys: coerce_bool(json.get("includesKeys"), false),
        app: opt_string(&json, "app"),
        exported: opt_string(&json, "exported"),
        profiles,
    })
}

fn parse_files(json: &Value) -> Result<Preferences, Error> {
    let Some(Value::Object(files)) = json.get("preferences") else {
        return Ok(Preferences::new());
    };
    let mut preferences = Preferences::new();
    for name in FILES {
        let Some(file) = files.get(name) else { continue };
        let Value::Object(file) = file else {
            return Err(Error(format!("{name} isn't an object")));
        };
        let values = file.iter().filter_map(|(key, value)| Some((key.clone(), decode(value)?))).collect();
        preferences.insert(name.into(), values);
    }
    Ok(preferences)
}

fn parse_dictionaries(json: &Value) -> Result<Vec<DictionaryState>, Error> {
    let Some(Value::Array(list)) = json.get("dictionaries") else {
        return Ok(Vec::new());
    };
    list.iter()
        .map(|d| {
            let title = d
                .get("title")
                .and_then(Value::as_str)
                .ok_or_else(|| Error("A dictionary without a title".into()))?;
            Ok(DictionaryState::new(title, coerce_bool(d.get("enabled"), true)))
        })
        .collect()
}

/// `values` of settings file `name` without API keys: AnkiConnect's, and each translation service's.
pub fn without_keys(name: &str, values: &PrefFile) -> PrefFile {
    match name {
        "anki" => values
            .iter()
            .filter(|(k, _)| *k != "key")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        "translation" => values
            .iter()
            .map(|(key, value)| match value {
                PrefValue::String(s) if key == "services" => (key.clone(), PrefValue::String(services_with_keys(s, |_, _| String::new()))),
                _ => (key.clone(), value.clone()),
            })
            .collect(),
        _ => values.clone(),
    }
}

/// What settings file `name` becomes when `imported` replaces `current`: the imported values,
/// except that keys the file doesn't have stay as they are here (a translation service's, if
/// the same service is here with one).
pub fn merged(name: &str, imported: &PrefFile, current: &PrefFile) -> PrefFile {
    match name {
        "anki" => {
            let without = match imported.get("key") {
                None => true,
                Some(PrefValue::String(s)) => s.is_empty(),
                Some(_) => false,
            };
            match current.get("key") {
                Some(PrefValue::String(key)) if without && !key.is_empty() => {
                    let mut merged = imported.clone();
                    merged.insert("key".into(), PrefValue::String(key.clone()));
                    merged
                }
                _ => imported.clone(),
            }
        }
        "translation" => {
            let here = match current.get("services") {
                Some(PrefValue::String(s)) => services(s),
                _ => Vec::new(),
            };
            imported
                .iter()
                .map(|(key, value)| match value {
                    PrefValue::String(s) if key == "services" => {
                        let with_keys = services_with_keys(s, |service, own_key| {
                            if !own_key.is_empty() {
                                return own_key.to_string();
                            }
                            here.iter()
                                .find(|h| {
                                    opt_string(h, "type") == opt_string(service, "type")
                                        && opt_string(h, "url") == opt_string(service, "url")
                                })
                                .map(|h| opt_string(h, "key"))
                                .unwrap_or_default()
                        });
                        (key.clone(), PrefValue::String(with_keys))
                    }
                    _ => (key.clone(), value.clone()),
                })
                .collect()
        }
        _ => imported.clone(),
    }
}

/// The services in `json`, none if it isn't a list of objects
fn services(json: &str) -> Vec<Value> {
    match serde_json::from_str::<Vec<Value>>(json) {
        Ok(list) if list.iter().all(Value::is_object) => list,
        _ => Vec::new(),
    }
}

/// The services list `json` with each service's key replaced by `key` (given the service and its key).
fn services_with_keys(json: &str, key: impl Fn(&Value, &str) -> String) -> String {
    let Ok(mut list) = serde_json::from_str::<Vec<Value>>(json) else {
        return json.to_string();
    };
    for service in &mut list {
        if !service.is_object() {
            continue;
        }
        let new = key(service, &opt_string(service, "key"));
        service.as_object_mut().unwrap().insert("key".into(), Value::String(new));
    }
    Value::Array(list).to_string()
}

fn encode(value: &PrefValue) -> Value {
    match value {
        PrefValue::String(s) => Value::String(s.clone()),
        PrefValue::Boolean(b) => Value::Bool(*b),
        PrefValue::Int(i) => Value::from(*i),
        PrefValue::Long(l) => Value::from(*l),
        PrefValue::Float(f) => Value::from(f64::from(*f)),
        PrefValue::StringSet(set) => sorted(set),
    }
}

fn decode(value: &Value) -> Option<PrefValue> {
    Some(match value {
        Value::String(s) => PrefValue::String(s.clone()),
        Value::Bool(b) => PrefValue::Boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(l) => i32::try_from(l).map_or(PrefValue::Long(l), PrefValue::Int),
            None => {
                let d = n.as_f64()?;
                if d % 1.0 == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&d) {
                    PrefValue::Int(d as i32)
                } else {
                    PrefValue::Float(d as f32)
                }
            }
        },
        Value::Array(list) => PrefValue::StringSet(
            list.iter()
                .map(|v| match v {
                    Value::Null => String::new(),
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .collect(),
        ),
        _ => return None,
    })
}

#[cfg(test)]
#[path = "settings_backup_tests.rs"]
mod tests;
