//! Port of the Kotlin core's test helper `settings/MemoryStore.kt` (the app's tests have it now),
//! public so that every module's tests (and the desktop's) can use it.

use std::collections::HashMap;
use std::sync::Mutex;

use super::key_value_store::{Change, Editor, KeyValueStore, StringSet};

#[derive(Debug, Clone, PartialEq)]
enum Value {
    String(Option<String>),
    StringSet(Option<StringSet>),
    Boolean(bool),
    Int(i32),
}

/// Settings kept in memory, for tests
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: Mutex<HashMap<String, Value>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn get<T>(&self, key: &str, read: impl FnOnce(Option<&Value>) -> T) -> T {
        read(self.values.lock().unwrap().get(key))
    }
}

/// A value of another type than asked for is a programming error, as Kotlin's cast throws
fn wrong_type(key: &str, value: &Value) -> ! {
    panic!("{key} holds {value:?}")
}

impl KeyValueStore for MemoryStore {
    fn get_string(&self, key: &str, default: Option<&str>) -> Option<String> {
        self.get(key, |v| match v {
            None => default.map(str::to_string),
            Some(Value::String(s)) => s.clone(),
            Some(Value::StringSet(None)) => None,
            Some(other) => wrong_type(key, other),
        })
    }

    fn get_string_set(&self, key: &str, default: Option<&StringSet>) -> Option<StringSet> {
        self.get(key, |v| match v {
            None => default.cloned(),
            Some(Value::StringSet(s)) => s.clone(),
            Some(Value::String(None)) => None,
            Some(other) => wrong_type(key, other),
        })
    }

    fn get_boolean(&self, key: &str, default: bool) -> bool {
        self.get(key, |v| match v {
            None | Some(Value::String(None)) | Some(Value::StringSet(None)) => default,
            Some(Value::Boolean(b)) => *b,
            Some(other) => wrong_type(key, other),
        })
    }

    fn get_int(&self, key: &str, default: i32) -> i32 {
        self.get(key, |v| match v {
            None | Some(Value::String(None)) | Some(Value::StringSet(None)) => default,
            Some(Value::Int(i)) => *i,
            Some(other) => wrong_type(key, other),
        })
    }

    fn edit(&self) -> Editor<'_> {
        Editor::new(self)
    }

    fn apply(&self, changes: Vec<Change>) {
        let mut values = self.values.lock().unwrap();
        for change in changes {
            match change {
                Change::PutString(k, v) => values.insert(k, Value::String(v)),
                Change::PutStringSet(k, v) => values.insert(k, Value::StringSet(v)),
                Change::PutBoolean(k, v) => values.insert(k, Value::Boolean(v)),
                Change::PutInt(k, v) => values.insert(k, Value::Int(v)),
                Change::Remove(k) => values.remove(&k),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_values_until_removed() {
        let store = MemoryStore::new();
        assert_eq!(store.get_string("a", Some("x")), Some("x".to_string()));
        let set: StringSet = ["b", "a"].into_iter().map(String::from).collect();
        store
            .edit()
            .put_string("a", Some("y"))
            .put_int("n", 3)
            .put_boolean("b", true)
            .put_string_set("s", Some(set.clone()))
            .apply();
        assert_eq!(store.get_string("a", Some("x")), Some("y".to_string()));
        assert_eq!(store.get_int("n", 0), 3);
        assert!(store.get_boolean("b", false));
        assert_eq!(store.get_string_set("s", None), Some(set));
        // A null kept is null, not the default, as Kotlin's `key in values`
        store.edit().put_string("a", None).remove("n").apply();
        assert_eq!(store.get_string("a", Some("x")), None);
        assert_eq!(store.get_int("n", 7), 7);
        // Not applied, not kept
        let _ = store.edit().put_int("n", 1);
        assert_eq!(store.get_int("n", 7), 7);
    }
}
