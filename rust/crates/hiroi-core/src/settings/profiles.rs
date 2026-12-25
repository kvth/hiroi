//! Port of the Kotlin core's `settings/Profiles.kt`.
//!
//! Kotlin's `object ActiveProfile` is the submodule [active_profile].

use std::sync::Mutex;

use serde_json::{Value, json};

use super::key_value_store::{KeyValueStore, StringSet};
use crate::org_json::coerce_int;

/// A profile: a set of Hiroi's settings of its own, as Yomitan's; `apps` are the packages it's used for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    pub id: i32,
    pub name: String,
    pub apps: StringSet,
}

impl Profile {
    pub fn new(id: i32, name: &str) -> Self {
        Profile {
            id,
            name: name.into(),
            apps: StringSet::new(),
        }
    }
}

/// The settings file profiles are kept in; it isn't a profile's own
pub const PREFS: &str = "profiles";
pub const DEFAULT_NAME: &str = "Default";

const KEY_LIST: &str = "list";
const KEY_DEFAULT: &str = "default";
const KEY_EDITED: &str = "edited";
const KEY_NEXT: &str = "next_id";

/// The list last parsed, and the JSON it's from
static PARSED: Mutex<Option<(String, Vec<Profile>)>> = Mutex::new(None);

/// The name of settings file `name` of profile `id`: profile 0's is the file's own name
pub fn file(name: &str, id: i32) -> String {
    if id == 0 { name.to_string() } else { format!("{name}.profile{id}") }
}

/// `name`, or `name` 2, 3… if another profile has it
pub fn unique_name(name: &str, others: &[Profile]) -> String {
    if !others.iter().any(|p| p.name == name) {
        return name.to_string();
    }
    (2..)
        .map(|i| format!("{name} {i}"))
        .find(|n| !others.iter().any(|p| &p.name == n))
        .unwrap()
}

/// Settings profiles, as Yomitan's: each has its own copy of every settings file
/// (SettingsBackup's FILES: Anki, audio, marks, translation, sharing, results) and its own order
/// and switches of the dictionaries, which are shared. Lookups use the [default](Self::default)
/// one, or the one an app is listed in, as Yomitan's profile conditions choose one by the page's
/// address; the settings pages show the one being [edited](Self::edited).
///
/// Profile 0 has the settings files' own names, so the settings from before there were profiles
/// are its; the others' have their id after them ([file]). Ids aren't used again.
pub struct Profiles<'a> {
    prefs: &'a dyn KeyValueStore,
}

fn default_list() -> Vec<Profile> {
    vec![Profile::new(0, DEFAULT_NAME)]
}

/// A profile of the list; None where Kotlin's org.json throws (Kotlin then fails, this falls back to the default list)
fn profile_of(o: &Value) -> Option<Profile> {
    let id = o
        .get("id")
        .filter(|v| v.is_number() || v.as_str().is_some_and(|s| s.trim().parse::<f64>().is_ok()))?;
    let apps = match o.get("apps") {
        Some(Value::Array(a)) => a.iter().map(|s| s.as_str().map(str::to_string)).collect::<Option<StringSet>>()?,
        _ => StringSet::new(),
    };
    Some(Profile {
        id: coerce_int(Some(id), 0) as i32,
        name: o.get("name")?.as_str()?.to_string(),
        apps,
    })
}

impl<'a> Profiles<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        Profiles { prefs }
    }

    /// The profiles, in the order they were added; read for every settings file opened, so parsed once per change
    pub fn list(&self) -> Vec<Profile> {
        let Some(json) = self.prefs.get_string(KEY_LIST, None) else {
            return default_list();
        };
        if let Some((of, list)) = &*PARSED.lock().unwrap()
            && *of == json
        {
            return list.clone();
        }
        let Ok(array) = serde_json::from_str::<Vec<Value>>(&json) else {
            return default_list();
        };
        let Some(list) = array.iter().map(profile_of).collect::<Option<Vec<_>>>() else {
            return default_list();
        };
        let list = if list.is_empty() { default_list() } else { list };
        *PARSED.lock().unwrap() = Some((json, list.clone()));
        list
    }

    fn save(&self, list: &[Profile]) {
        let json: Vec<Value> = list
            .iter()
            .map(|p| {
                let mut apps: Vec<&String> = p.apps.iter().collect();
                apps.sort();
                json!({"id": p.id, "name": p.name, "apps": apps})
            })
            .collect();
        self.prefs
            .edit()
            .put_string(KEY_LIST, Some(&Value::Array(json).to_string()))
            .apply()
    }

    pub fn get(&self, id: i32) -> Option<Profile> {
        self.list().into_iter().find(|p| p.id == id)
    }

    /// The profile lookups use, unless the app they're in is listed in another's [Profile::apps]
    pub fn default(&self) -> i32 {
        let list = self.list();
        let id = self.prefs.get_int(KEY_DEFAULT, 0);
        if list.iter().any(|p| p.id == id) { id } else { list[0].id }
    }

    pub fn set_default(&self, value: i32) {
        self.prefs.edit().put_int(KEY_DEFAULT, value).apply()
    }

    /// The profile the settings pages show, as Yomitan's "Configuring profile"
    pub fn edited(&self) -> i32 {
        let id = self.prefs.get_int(KEY_EDITED, 0);
        if self.list().iter().any(|p| p.id == id) {
            id
        } else {
            self.default()
        }
    }

    pub fn set_edited(&self, value: i32) {
        self.prefs.edit().put_int(KEY_EDITED, value).apply()
    }

    /// The profile for a lookup in app `app` (a package name): the first one listing it, else the default one
    pub fn for_app(&self, app: Option<&str>) -> i32 {
        app.and_then(|a| self.list().into_iter().find(|p| p.apps.contains(a)).map(|p| p.id))
            .unwrap_or_else(|| self.default())
    }

    /// Adds a profile called `name`; its settings are copied by the caller.
    pub fn add(&self, name: &str) -> Profile {
        let mut list = self.list();
        let id = self
            .prefs
            .get_int(KEY_NEXT, 1)
            .max(list.iter().map(|p| p.id).max().unwrap_or(0) + 1);
        self.prefs.edit().put_int(KEY_NEXT, id + 1).apply();
        let name = name.trim();
        let profile = Profile::new(id, &unique_name(if name.is_empty() { DEFAULT_NAME } else { name }, &list));
        list.push(profile.clone());
        self.save(&list);
        profile
    }

    pub fn rename(&self, id: i32, name: &str) {
        let list = self.list();
        let clean = name.trim();
        if clean.is_empty() {
            return;
        }
        let others: Vec<Profile> = list.iter().filter(|p| p.id != id).cloned().collect();
        let renamed: Vec<Profile> = list
            .into_iter()
            .map(|p| {
                if p.id == id {
                    Profile {
                        name: unique_name(clean, &others),
                        ..p
                    }
                } else {
                    p
                }
            })
            .collect();
        self.save(&renamed)
    }

    /// Lists `apps` for profile `id`; an app is in one profile at most, so other profiles lose it.
    pub fn set_apps(&self, id: i32, apps: &StringSet) {
        let list: Vec<Profile> = self
            .list()
            .into_iter()
            .map(|p| {
                if p.id == id {
                    Profile { apps: apps.clone(), ..p }
                } else {
                    let rest = p.apps.iter().filter(|a| !apps.contains(*a)).cloned().collect();
                    Profile { apps: rest, ..p }
                }
            })
            .collect();
        self.save(&list)
    }

    /// Removes profile `id`, unless it's the only one; its settings files are cleared by the caller. Returns whether it was removed.
    pub fn remove(&self, id: i32) -> bool {
        let list = self.list();
        if list.len() < 2 || !list.iter().any(|p| p.id == id) {
            return false;
        }
        let rest: Vec<Profile> = list.into_iter().filter(|p| p.id != id).collect();
        self.save(&rest);
        if self.prefs.get_int(KEY_DEFAULT, 0) == id {
            self.set_default(rest[0].id);
        }
        if self.prefs.get_int(KEY_EDITED, 0) == id {
            self.set_edited(self.default());
        }
        true
    }

    /// Puts `profiles` in place of all profiles, the first the default one and the one edited; ids are taken as they are.
    pub fn replace_all(&self, profiles: &[Profile]) {
        assert!(!profiles.is_empty(), "no profiles");
        self.save(profiles);
        let next = self
            .prefs
            .get_int(KEY_NEXT, 1)
            .max(profiles.iter().map(|p| p.id).max().unwrap() + 1);
        self.prefs.edit().put_int(KEY_NEXT, next).apply();
        self.set_default(profiles[0].id);
        self.set_edited(profiles[0].id);
    }

    /// A free id for [replace_all](Self::replace_all), counting from the ones given out before
    /// (Kotlin's default `taken` is none)
    pub fn new_id(&self, taken: &[i32]) -> i32 {
        let highest = self.list().iter().map(|p| p.id).chain(taken.iter().copied()).max().unwrap();
        let id = self.prefs.get_int(KEY_NEXT, 1).max(highest + 1);
        self.prefs.edit().put_int(KEY_NEXT, id + 1).apply();
        id
    }
}

/// The profile settings are read for: the one of the screen in front last that's still showing
/// (the overlay's, for the app it's over; the settings pages', the one edited), else the default
/// one. Each screen [use_profile]s its profile when it's made, [Use::resume]s it each time it's
/// in front and [Use::release]s it once it's hidden.
pub mod active_profile {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// The uses, by their own id (Kotlin's object identity), and their profile
    static USES: Mutex<Vec<(u64, i32)>> = Mutex::new(Vec::new());
    static NEXT: AtomicU64 = AtomicU64::new(0);

    /// A screen's use of a profile
    #[derive(Debug)]
    pub struct Use {
        id: u64,
        pub profile: i32,
    }

    impl Use {
        /// Puts `profile` in use again, before those used since (its screen is in front again)
        pub fn resume(&self) {
            let mut uses = USES.lock().unwrap();
            uses.retain(|(id, _)| *id != self.id);
            uses.push((self.id, self.profile));
        }

        /// Stops using `profile`; settings are then read for the one used before.
        pub fn release(&self) {
            USES.lock().unwrap().retain(|(id, _)| *id != self.id);
        }
    }

    /// Kotlin's `ActiveProfile.use`
    pub fn use_profile(profile: i32) -> Use {
        let used = Use {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            profile,
        };
        USES.lock().unwrap().push((used.id, profile));
        used
    }

    /// The profile in use, or `default` if none is
    pub fn current(default: impl FnOnce() -> i32) -> i32 {
        let last = USES.lock().unwrap().last().map(|(_, profile)| *profile);
        last.unwrap_or_else(default)
    }
}

#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;
