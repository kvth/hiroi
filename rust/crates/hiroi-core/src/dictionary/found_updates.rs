//! Port of the Kotlin core's `dictionary/FoundUpdates.kt`.

use std::collections::HashSet;

use indexmap::IndexMap;
use serde_json::{Value as Json, json};

use crate::dictionary::dictionary_info::DictionaryInfo;
use crate::dictionary::dictionary_updates::Update;
use crate::org_json;
use crate::settings::key_value_store::KeyValueStore;

const KEY: &str = "found";

/// A week in milliseconds
pub const WEEK: i64 = 7 * 24 * 60 * 60 * 1000;

/// An `update` of dictionary `id`, found when it was at `revision`
struct Found {
    id: i64,
    revision: String,
    update: Update,
}

struct State {
    checked: i64,
    found: Vec<Found>,
}

/// The updates the last checks found, kept until they're installed, so the dictionaries page can
/// show them after a restart, and when the last check of all dictionaries was, for the weekly one.
/// Each is kept with the revision its dictionary had when checked: once that changes (updated, or
/// imported again) or the dictionary is gone, the update isn't offered any more.
///
/// It's kept apart from the settings (and their backup), as it names dictionaries by their id on
/// this phone.
pub struct FoundUpdates<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> FoundUpdates<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        FoundUpdates { prefs }
    }

    fn load(&self) -> State {
        let empty = State { checked: 0, found: Vec::new() };
        let Some(text) = self.prefs.get_string(KEY, None) else { return empty };
        let Ok(Json::Object(json)) = serde_json::from_str::<Json>(&text) else { return empty };
        let found = match json.get("found") {
            Some(Json::Array(list)) => list
                .iter()
                .filter_map(|o| match o {
                    Json::Object(o) => Some(Found {
                        id: org_json::coerce_int(o.get("id"), 0),
                        revision: org_json::text(o.get("revision")),
                        update: Update::new(org_json::text(o.get("latest")), org_json::text(o.get("downloadUrl"))),
                    }),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        State {
            checked: org_json::coerce_int(json.get("checked"), 0),
            found,
        }
    }

    fn save(&self, state: &State) {
        let found: Vec<Json> = state
            .found
            .iter()
            .map(|f| json!({"id": f.id, "revision": f.revision, "latest": f.update.revision, "downloadUrl": f.update.download_url}))
            .collect();
        let mut text = String::new();
        crate::dictionary::yomitan::write_json(&json!({"checked": state.checked, "found": found}), &mut text);
        self.prefs.edit().put_string(KEY, Some(&text)).apply()
    }

    /// When all dictionaries were last checked, in milliseconds since 1970; 0 if never
    pub fn checked(&self) -> i64 {
        self.load().checked
    }

    /// Whether the weekly check is due at `now`: a week after the last check of all dictionaries, or never checked
    pub fn due(&self, now: i64) -> bool {
        let checked = self.checked();
        checked == 0 || !(0..WEEK).contains(&(now - checked))
    }

    /// The updates still to install, by dictionary id, of the `installed` dictionaries, in their order
    pub fn pending(&self, installed: &[DictionaryInfo]) -> IndexMap<i64, Update> {
        let mut found: IndexMap<i64, Found> = IndexMap::new();
        for f in self.load().found {
            // Kotlin's associateBy: the last for an id
            found.insert(f.id, f);
        }
        installed
            .iter()
            .filter_map(|info| found.get(&info.id).filter(|f| f.revision == info.revision).map(|f| (info.id, f.update.clone())))
            .collect()
    }

    /// Keeps what a check of `checked_dictionaries` `found`, in place of what earlier checks found
    /// for them; `all` if that was all of them, then `now` is the time of the last check.
    pub fn record(&self, checked_dictionaries: &[DictionaryInfo], found: &[(DictionaryInfo, Update)], all: bool, now: i64) {
        let state = self.load();
        let ids: HashSet<i64> = checked_dictionaries.iter().map(|d| d.id).collect();
        let mut kept: Vec<Found> = state.found.into_iter().filter(|f| !ids.contains(&f.id)).collect();
        kept.extend(found.iter().map(|(info, update)| Found {
            id: info.id,
            revision: info.revision.clone(),
            update: update.clone(),
        }));
        self.save(&State {
            checked: if all { now } else { state.checked },
            found: kept,
        })
    }

    /// Forgets dictionary `id`'s update, once it's installed
    pub fn remove(&self, id: i64) {
        let state = self.load();
        self.save(&State {
            checked: state.checked,
            found: state.found.into_iter().filter(|f| f.id != id).collect(),
        })
    }
}

#[cfg(test)]
#[path = "found_updates_tests.rs"]
mod tests;
