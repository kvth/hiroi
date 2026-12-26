//! Port of the Kotlin core's `translation/TranslationSettings.kt`.

use serde_json::Value;

use super::translation_service::{TargetLanguage, TranslationService};
use crate::settings::key_value_store::KeyValueStore;

pub const PREFS: &str = "translation";

pub const FORMALITY_DEFAULT: &str = "default";
pub const FORMALITY_MORE: &str = "more";
pub const FORMALITY_LESS: &str = "less";
pub const FORMALITIES: [&str; 3] = [FORMALITY_DEFAULT, FORMALITY_MORE, FORMALITY_LESS];

/// What translation uses. Kept out of backups: the services may have API keys.
pub struct TranslationSettings<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> TranslationSettings<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        TranslationSettings { prefs }
    }

    /// Tried in this order until one has a translation; by default Firefox's models on the phone.
    pub fn services(&self) -> Vec<TranslationService> {
        self.prefs
            .get_string("services", None)
            .and_then(|text| {
                let list: Vec<Value> = serde_json::from_str(&text).ok()?;
                list.iter().map(TranslationService::from_json).collect::<Option<Vec<_>>>()
            })
            .unwrap_or_else(|| vec![TranslationService::new("firefox")])
    }

    pub fn set_services(&self, value: &[TranslationService]) {
        let json = Value::Array(value.iter().map(TranslationService::to_json).collect());
        self.prefs.edit().put_string("services", Some(&json.to_string())).apply()
    }

    /// The language to translate into, as an ISO 639-1 code
    pub fn target(&self) -> String {
        TargetLanguage::of(&self.prefs.get_string("target", Some("en")).unwrap_or_else(|| "en".into()))
            .code
            .to_string()
    }

    pub fn set_target(&self, value: &str) {
        self.prefs.edit().put_string("target", Some(value)).apply()
    }

    /// The other languages translations are offered in, each with a button of its own beside
    /// [Self::target]'s: German unless chosen otherwise. In [TargetLanguage::ALL]'s order, without
    /// the target itself, which stays the one translated into in the background, by gestures and
    /// for cards.
    pub fn more_targets(&self) -> Vec<String> {
        let chosen = self.prefs.get_string_set("more_targets", None);
        let target = self.target();
        TargetLanguage::ALL
            .iter()
            .map(|it| it.code)
            .filter(|code| *code != target && chosen.as_ref().map_or(*code == "de", |set| set.contains(*code)))
            .map(String::from)
            .collect()
    }

    pub fn set_more_targets(&self, value: &[&str]) {
        let set = value.iter().map(|it| it.to_string()).collect();
        self.prefs.edit().put_string_set("more_targets", Some(set)).apply()
    }

    /// Every language translated into: [Self::target] first, then [Self::more_targets]
    pub fn targets(&self) -> Vec<String> {
        let mut all = vec![self.target()];
        all.extend(self.more_targets());
        all
    }

    /// Translate what the panel shows right away, without a tap (never by sending it to an app)
    pub fn auto(&self) -> bool {
        self.prefs.get_boolean("auto", false)
    }

    pub fn set_auto(&self, value: bool) {
        self.prefs.edit().put_boolean("auto", value).apply()
    }

    /// Translate every box with LFM2 in the background as soon as the overlay opens, one after
    /// another, and show its translation instead of Firefox's models' wherever it's there: on by
    /// default, where LFM2 runs.
    pub fn background(&self) -> bool {
        self.prefs.get_boolean("background_lfm2", true)
    }

    pub fn set_background(&self, value: bool) {
        self.prefs.edit().put_boolean("background_lfm2", value).apply()
    }

    /// How formal DeepL's translation is, where the language has a difference ([FORMALITIES]):
    /// Japanese (です・ます or not), German, French and others; DeepL's own choice by default.
    pub fn formality(&self) -> String {
        self.prefs
            .get_string("formality", None)
            .filter(|f| FORMALITIES.contains(&f.as_str()))
            .unwrap_or_else(|| FORMALITY_DEFAULT.into())
    }

    pub fn set_formality(&self, value: &str) {
        self.prefs.edit().put_string("formality", Some(value)).apply()
    }

    /// The Translate page's other language, translated into from Japanese and from into Japanese; the panel's by default
    pub fn page_language(&self) -> String {
        let code = self.prefs.get_string("page_language", None).unwrap_or_else(|| self.target());
        TargetLanguage::of(&code).code.to_string()
    }

    pub fn set_page_language(&self, value: &str) {
        self.prefs.edit().put_string("page_language", Some(value)).apply()
    }

    /// The Translate page shows every service's translation, not only the first one's
    pub fn compare(&self) -> bool {
        self.prefs.get_boolean("compare", false)
    }

    pub fn set_compare(&self, value: bool) {
        self.prefs.edit().put_boolean("compare", value).apply()
    }

    /// The translation app chosen for "app": the intent action it takes, and its activity (Android's flattened component name)
    pub fn app_component(&self) -> Option<(String, String)> {
        let action = self.prefs.get_string("app_action", None)?;
        let component = self.prefs.get_string("app_component", None)?;
        Some((action, component))
    }

    pub fn set_app_component(&self, value: Option<(&str, &str)>) {
        let edit = self.prefs.edit();
        match value {
            None => edit.remove("app_action").remove("app_component"),
            Some((action, component)) => edit
                .put_string("app_action", Some(action))
                .put_string("app_component", Some(component)),
        }
        .apply()
    }
}

#[cfg(test)]
#[path = "translation_settings_tests.rs"]
mod tests;
