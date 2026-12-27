//! Port of the Kotlin core's `settings/RecentApps.kt`.

use super::key_value_store::KeyValueStore;

/// The settings file it's kept in
pub const PREFS: &str = "recent_apps";

/// How many apps it keeps
pub const MAX: usize = 20;

const KEY_LIST: &str = "list";

/// The apps Hiroi was opened over last, the latest first, so the lists of apps to pick from (a
/// profile's, the marks') start with them. It keeps apps without a launcher icon too, such as the
/// system's notifications. All profiles share it, and it isn't part of the settings file.
pub struct RecentApps<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> RecentApps<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        RecentApps { prefs }
    }

    pub fn list(&self) -> Vec<String> {
        self.prefs
            .get_string(KEY_LIST, None)
            .map(|text| text.split('\n').filter(|a| !a.is_empty()).map(str::to_string).collect())
            .unwrap_or_default()
    }

    /// Puts `app` (a package name) first
    pub fn add(&self, app: &str) {
        if crate::screen_text::is_blank(app) || app.contains('\n') {
            return;
        }
        let list = self.list();
        if list.first().map(String::as_str) == Some(app) {
            return;
        }
        // Kotlin's `list - app` takes out every one
        let apps: Vec<&str> = std::iter::once(app)
            .chain(list.iter().map(String::as_str).filter(|a| *a != app))
            .take(MAX)
            .collect();
        self.prefs.edit().put_string(KEY_LIST, Some(&apps.join("\n"))).apply()
    }
}

#[cfg(test)]
#[path = "recent_apps_tests.rs"]
mod tests;
