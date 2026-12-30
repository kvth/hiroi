//! Port of the Kotlin core's `settings/KanjiPageSettings.kt`.

use indexmap::IndexMap;
use serde_json::{Map, Value};

use super::key_value_store::KeyValueStore;

pub const JLPT: &str = "jlpt";
pub const RADICALS: &str = "radicals";
pub const WRITE: &str = "write";
pub const PRACTICE: &str = "practice";
pub const TABS: [&str; 4] = [JLPT, RADICALS, WRITE, PRACTICE];

/// The kanji page's: the tab it was left on, the levels the kanji are by, the grid or the list, and the names you gave radicals
pub struct KanjiPageSettings<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> KanjiPageSettings<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        KanjiPageSettings { prefs }
    }

    /// [JLPT], [RADICALS], [WRITE] or [PRACTICE]
    pub fn tab(&self) -> String {
        self.prefs
            .get_string("tab", None)
            .filter(|t| TABS.contains(&t.as_str()))
            .unwrap_or_else(|| JLPT.into())
    }

    pub fn set_tab(&self, value: &str) {
        self.prefs.edit().put_string("tab", Some(value)).apply()
    }

    /// The kanji by Kanken level, not by JLPT level
    pub fn kanken(&self) -> bool {
        self.prefs.get_boolean("kanken", false)
    }

    pub fn set_kanken(&self, value: bool) {
        self.prefs.edit().put_boolean("kanken", value).apply()
    }

    /// The kanji by level as a list with words, not a grid
    pub fn list(&self) -> bool {
        self.prefs.get_boolean("list", false)
    }

    pub fn set_list(&self, value: bool) {
        self.prefs.edit().put_boolean("list", value).apply()
    }

    /// Your names for radicals ("box" for 口), to find them by, by radical
    pub fn nicknames(&self) -> IndexMap<String, Vec<String>> {
        let Some(text) = self.prefs.get_string("nicknames", None) else {
            return IndexMap::new();
        };
        let parsed = || -> Option<IndexMap<String, Vec<String>>> {
            let json: Map<String, Value> = serde_json::from_str(&text).ok()?;
            json.into_iter()
                .map(|(key, names)| {
                    let names = names
                        .as_array()?
                        .iter()
                        .map(|n| n.as_str().map(str::to_string))
                        .collect::<Option<Vec<_>>>()?;
                    Some((key, names))
                })
                .collect()
        };
        parsed().unwrap_or_default()
    }

    pub fn set_nicknames(&self, value: &IndexMap<String, Vec<String>>) {
        let json: Map<String, Value> = value
            .iter()
            .filter(|(_, names)| !names.is_empty())
            .map(|(radical, names)| (radical.clone(), Value::from(names.clone())))
            .collect();
        self.prefs
            .edit()
            .put_string("nicknames", Some(&Value::Object(json).to_string()))
            .apply()
    }
}
