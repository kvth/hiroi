//! Port of the Kotlin core's `settings/SearchHistory.kt`.

use std::sync::LazyLock;

use regex::Regex;

use super::key_value_store::KeyValueStore;

/// The settings file it's kept in
pub const PREFS: &str = "search_history";

/// How many searches it keeps
pub const MAX: usize = 100;

const KEY_LIST: &str = "list";

static LINE_BREAKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\t\r\n]+").unwrap());

/// `query` as it was searched (in kana if typed in romaji), `word` and `reading` its first result's
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Entry {
    pub query: String,
    pub word: String,
    pub reading: String,
}

impl Entry {
    pub fn new(query: &str, word: &str, reading: &str) -> Self {
        Entry {
            query: query.into(),
            word: word.into(),
            reading: reading.into(),
        }
    }

    /// Kotlin's `Entry(query)`: without a result
    pub fn of_query(query: &str) -> Self {
        Self::new(query, "", "")
    }
}

/// The searches made on the search page that found something, the latest first, for the list it
/// shows while nothing is typed. All profiles share it, and it isn't part of the settings file.
pub struct SearchHistory<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> SearchHistory<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        SearchHistory { prefs }
    }

    pub fn list(&self) -> Vec<Entry> {
        let Some(text) = self.prefs.get_string(KEY_LIST, None) else {
            return Vec::new();
        };
        text.split('\n')
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('\t').collect();
                let part = |i: usize| parts.get(i).copied().unwrap_or("");
                (!parts[0].is_empty()).then(|| Entry::new(parts[0], part(1), part(2)))
            })
            .collect()
    }

    /// Puts `entry` first, instead of an older one for its query and the one for `replacing` (a query it was typed on from)
    pub fn add(&self, entry: &Entry, replacing: Option<&str>) {
        let new = Entry {
            query: clean(&entry.query),
            word: clean(&entry.word),
            reading: clean(&entry.reading),
        };
        if new.query.is_empty() {
            return;
        }
        let rest: Vec<Entry> = self
            .list()
            .into_iter()
            .filter(|e| e.query != new.query && Some(e.query.as_str()) != replacing)
            .collect();
        self.save(std::iter::once(new).chain(rest).collect())
    }

    /// Forgets the search for `query`
    pub fn remove(&self, query: &str) {
        self.save(self.list().into_iter().filter(|e| e.query != query).collect())
    }

    /// Forgets every search
    pub fn clear(&self) {
        self.prefs.edit().remove(KEY_LIST).apply()
    }

    fn save(&self, entries: Vec<Entry>) {
        let lines: Vec<String> = entries
            .iter()
            .take(MAX)
            .map(|e| format!("{}\t{}\t{}", e.query, e.word, e.reading))
            .collect();
        self.prefs.edit().put_string(KEY_LIST, Some(&lines.join("\n"))).apply()
    }
}

fn clean(text: &str) -> String {
    LINE_BREAKS.replace_all(text, " ").trim().to_string()
}

#[cfg(test)]
#[path = "search_history_tests.rs"]
mod tests;
