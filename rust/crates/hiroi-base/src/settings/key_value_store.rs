//! Port of the Kotlin core's `settings/KeyValueStore.kt`.

use indexmap::IndexSet;

/// A set of strings kept under one key. Insertion-ordered, as Kotlin's `toSet()`.
pub type StringSet = IndexSet<String>;

/// Where a group of settings is kept (anki, audio, marks…): SharedPreferences on Android. It's the
/// part of SharedPreferences' API the settings classes use, so they're the same on any platform.
///
/// Kotlin's `Editor` interface is the [`Editor`] struct here: it collects the [`Change`]s and hands
/// them to [`KeyValueStore::apply`] together, so a platform implements only `apply`.
pub trait KeyValueStore: Send + Sync {
    fn get_string(&self, key: &str, default: Option<&str>) -> Option<String>;

    fn get_string_set(&self, key: &str, default: Option<&StringSet>) -> Option<StringSet>;

    fn get_boolean(&self, key: &str, default: bool) -> bool;

    fn get_int(&self, key: &str, default: i32) -> i32;

    /// Changes that take effect together with [`Editor::apply`]. Implementations are one line,
    /// `Editor::new(self)`.
    fn edit(&self) -> Editor<'_>;

    /// Makes `changes` take effect, in order, together
    fn apply(&self, changes: Vec<Change>);
}

/// One change of an [`Editor`]
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    PutString(String, Option<String>),
    PutStringSet(String, Option<StringSet>),
    PutBoolean(String, bool),
    PutInt(String, i32),
    Remove(String),
}

/// Changes that take effect together with [`Editor::apply`]
#[must_use = "changes take effect only with apply()"]
pub struct Editor<'a> {
    store: &'a dyn KeyValueStore,
    changes: Vec<Change>,
}

impl<'a> Editor<'a> {
    pub fn new(store: &'a dyn KeyValueStore) -> Self {
        Editor {
            store,
            changes: Vec::new(),
        }
    }

    pub fn put_string(mut self, key: &str, value: Option<&str>) -> Self {
        self.changes.push(Change::PutString(key.to_string(), value.map(str::to_string)));
        self
    }

    pub fn put_string_set(mut self, key: &str, value: Option<StringSet>) -> Self {
        self.changes.push(Change::PutStringSet(key.to_string(), value));
        self
    }

    pub fn put_boolean(mut self, key: &str, value: bool) -> Self {
        self.changes.push(Change::PutBoolean(key.to_string(), value));
        self
    }

    pub fn put_int(mut self, key: &str, value: i32) -> Self {
        self.changes.push(Change::PutInt(key.to_string(), value));
        self
    }

    pub fn remove(mut self, key: &str) -> Self {
        self.changes.push(Change::Remove(key.to_string()));
        self
    }

    pub fn apply(self) {
        self.store.apply(self.changes)
    }
}
