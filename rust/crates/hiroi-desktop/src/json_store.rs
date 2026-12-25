//! A settings group kept in a JSON file, as SharedPreferences keeps one on Android (the Kotlin
//! app's JsonStore.kt, the same files): read once, written anew (by way of a file beside it) with
//! each [Editor::apply](hiroi_core::settings::key_value_store::Editor::apply).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use hiroi_core::settings::key_value_store::{Change, Editor, KeyValueStore, StringSet};
use hiroi_core::settings::settings_backup::PrefValue;
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::Value as Json;

/// A value as the file has it (Kotlin's `Any`: org.json's String, Boolean, Integer/Long/Double,
/// and a JSONArray read as a set of strings)
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Boolean(bool),
    Int(i64),
    Double(f64),
    Set(StringSet),
}

pub struct JsonStore {
    file: PathBuf,
    values: Mutex<HashMap<String, Value>>,
}

impl JsonStore {
    /// The group in `file`, read now; nothing if it's missing or unreadable
    pub fn new(file: impl Into<PathBuf>) -> JsonStore {
        let file = file.into();
        let values = read(&file).unwrap_or_default();
        JsonStore {
            file,
            values: Mutex::new(values),
        }
    }

    fn values(&self) -> std::sync::MutexGuard<'_, HashMap<String, Value>> {
        self.values.lock().unwrap_or_else(|it| it.into_inner())
    }

    /// All its values, as SharedPreferences' all gives them (for settings backups)
    pub fn all(&self) -> HashMap<String, Value> {
        self.values().clone()
    }

    /// Everything gone, as SharedPreferences' `edit().clear().apply()`
    pub fn clear(&self) {
        self.commit(Vec::new(), true);
    }

    /// Takes `values` in as a settings backup has them, after clearing everything it had if `clear`
    pub fn put_all(&self, values: &IndexMap<String, PrefValue>, clear: bool) {
        let changes = values
            .iter()
            .map(|(key, value)| {
                let value = match value {
                    PrefValue::String(it) => Value::String(it.clone()),
                    PrefValue::Boolean(it) => Value::Boolean(*it),
                    PrefValue::Int(it) => Value::Int(i64::from(*it)),
                    PrefValue::Long(it) => Value::Int(*it),
                    PrefValue::Float(it) => Value::Double(f64::from(*it)),
                    PrefValue::StringSet(it) => Value::Set(it.clone()),
                };
                (key.clone(), Some(value))
            })
            .collect();
        self.commit(changes, clear);
    }

    /// Takes `changes` in (None removes a key), after clearing it all if `clear`, and writes the file
    fn commit(&self, changes: Vec<(String, Option<Value>)>, clear: bool) {
        let mut values = self.values();
        if clear {
            values.clear();
        }
        for (key, value) in changes {
            match value {
                Some(value) => values.insert(key, value),
                None => values.remove(&key),
            };
        }
        if let Err(error) = write(&self.file, &values) {
            log::error!("Can't write {}: {error}", self.file.display());
        }
    }
}

fn read(file: &Path) -> Option<HashMap<String, Value>> {
    if !file.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let Ok(Json::Object(json)) = serde_json::from_str::<Json>(&text) else {
        log::warn!("{} isn't a settings file", file.display());
        return None;
    };
    let mut values = HashMap::new();
    for (key, value) in json {
        let value = match value {
            Json::String(it) => Value::String(it),
            Json::Bool(it) => Value::Boolean(it),
            Json::Number(n) => match n.as_i64() {
                Some(it) => Value::Int(it),
                None => Value::Double(n.as_f64().unwrap_or(0.0)),
            },
            Json::Array(items) => Value::Set(
                items
                    .into_iter()
                    .map(|it| match it {
                        Json::String(s) => s,
                        other => other.to_string(),
                    })
                    .collect(),
            ),
            // org.json would keep it as a JSONObject, which no getter reads
            Json::Null | Json::Object(_) => continue,
        };
        values.insert(key, value);
    }
    Some(values)
}

/// The values as org.json's `toString(1)` writes them (a space per level), sets sorted
fn write(file: &Path, values: &HashMap<String, Value>) -> std::io::Result<()> {
    let mut keys: Vec<&String> = values.keys().collect();
    keys.sort();
    let mut json = serde_json::Map::new();
    for key in keys {
        let value = match &values[key] {
            Value::String(it) => Json::from(it.as_str()),
            Value::Boolean(it) => Json::from(*it),
            Value::Int(it) => Json::from(*it),
            Value::Double(it) => Json::from(*it),
            Value::Set(set) => {
                let mut items: Vec<&String> = set.iter().collect();
                items.sort();
                Json::from(items.into_iter().map(|it| Json::from(it.as_str())).collect::<Vec<_>>())
            }
        };
        json.insert(key.clone(), value);
    }
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" "));
    Json::Object(json).serialize(&mut serializer).map_err(std::io::Error::other)?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::write(&part, out)?;
    std::fs::rename(&part, file)
}

impl KeyValueStore for JsonStore {
    fn get_string(&self, key: &str, default: Option<&str>) -> Option<String> {
        match self.values().get(key) {
            Some(Value::String(it)) => Some(it.clone()),
            _ => default.map(str::to_owned),
        }
    }

    fn get_string_set(&self, key: &str, default: Option<&StringSet>) -> Option<StringSet> {
        match self.values().get(key) {
            Some(Value::Set(it)) => Some(it.clone()),
            _ => default.cloned(),
        }
    }

    fn get_boolean(&self, key: &str, default: bool) -> bool {
        match self.values().get(key) {
            Some(Value::Boolean(it)) => *it,
            _ => default,
        }
    }

    fn get_int(&self, key: &str, default: i32) -> i32 {
        // Number.toInt(): a long's low 32 bits, a double cut toward zero
        match self.values().get(key) {
            Some(Value::Int(it)) => *it as i32,
            Some(Value::Double(it)) => *it as i32,
            _ => default,
        }
    }

    fn edit(&self) -> Editor<'_> {
        Editor::new(self)
    }

    fn apply(&self, changes: Vec<Change>) {
        let changes = changes
            .into_iter()
            .map(|change| match change {
                Change::PutString(key, value) => (key, value.map(Value::String)),
                Change::PutStringSet(key, value) => (key, value.map(Value::Set)),
                Change::PutBoolean(key, value) => (key, Some(Value::Boolean(value))),
                Change::PutInt(key, value) => (key, Some(Value::Int(i64::from(value)))),
                Change::Remove(key) => (key, None),
            })
            .collect();
        self.commit(changes, false);
    }
}

#[cfg(test)]
#[path = "json_store_tests.rs"]
pub(crate) mod tests;
