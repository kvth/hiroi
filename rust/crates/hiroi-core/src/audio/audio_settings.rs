//! Port of the Kotlin core's `audio/AudioSettings.kt`.

use std::sync::Arc;

use serde_json::Value;

use super::local_audio::{self, LocalAudioStore};
use super::word_audio::{AudioSource, WordAudio};
use crate::settings::key_value_store::KeyValueStore;
use crate::translation::online_translation::Http;

pub const FALLBACK_SOUNDS: [&str; 3] = ["none", "click", "bloop"];

/// Word audio settings, as Yomitan's (settings → Audio).
pub struct AudioSettings<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> AudioSettings<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        AudioSettings { prefs }
    }

    /// Show a 🔊 button with each result
    pub fn enabled(&self) -> bool {
        self.prefs.get_boolean("enabled", true)
    }

    pub fn set_enabled(&self, value: bool) {
        self.prefs.edit().put_boolean("enabled", value).apply()
    }

    /// Tried in this order; Yomitan's default is JapanesePod101 alone.
    pub fn sources(&self) -> Vec<AudioSource> {
        self.prefs
            .get_string("sources", None)
            .and_then(|text| {
                serde_json::from_str::<Vec<Value>>(&text)
                    .ok()?
                    .iter()
                    .map(AudioSource::from_json)
                    .collect()
            })
            .unwrap_or_else(|| vec![AudioSource::new("jpod101")])
    }

    pub fn set_sources(&self, value: &[AudioSource]) {
        let json = Value::Array(value.iter().map(AudioSource::to_json).collect());
        self.prefs.edit().put_string("sources", Some(&json.to_string())).apply()
    }

    /// The order of the local audio database's sources (LocalAudio): nhk16, jpod…
    pub fn local_order(&self) -> Vec<String> {
        self.prefs
            .get_string("local_order", None)
            .map(|text| text.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
            .unwrap_or_else(local_audio::default_order)
    }

    pub fn set_local_order(&self, value: &[String]) {
        self.prefs.edit().put_string("local_order", Some(&value.join(","))).apply()
    }

    /// Makes the local audio database the first source, once for each database (`key`: its file's
    /// size and time), so one that's removed from the sources stays removed; true if it did.
    pub fn offer_local(&self, key: &str) -> bool {
        if self.prefs.get_string("local_offered", None).as_deref() == Some(key) {
            return false;
        }
        self.prefs.edit().put_string("local_offered", Some(key)).apply();
        let sources = self.sources();
        if sources.iter().any(|s| s.type_ == "local") {
            return false;
        }
        self.set_sources(&std::iter::once(AudioSource::new("local")).chain(sources).collect::<Vec<_>>());
        true
    }

    /// Word audio over `http`, with `local` the local audio database (if there is one) and its
    /// sources in [local_order](Self::local_order) (as it is now: Kotlin reads it on each use)
    pub fn word_audio<H: Http>(
        &self,
        http: H,
        local: impl Fn() -> Option<Arc<dyn LocalAudioStore>> + Send + Sync + 'static,
    ) -> WordAudio<H> {
        WordAudio::new(http).with_local(local).with_local_order(self.local_order())
    }

    /// In percent
    pub fn volume(&self) -> i32 {
        self.prefs.get_int("volume", 100)
    }

    pub fn set_volume(&self, value: i32) {
        self.prefs.edit().put_int("volume", value.clamp(0, 100)).apply()
    }

    /// Play the first result's audio as soon as the results show
    pub fn auto_play(&self) -> bool {
        self.prefs.get_boolean("auto_play", false)
    }

    pub fn set_auto_play(&self, value: bool) {
        self.prefs.edit().put_boolean("auto_play", value).apply()
    }

    /// What plays when no source has audio: "none", "click" or "bloop", Yomitan's fallback sounds
    pub fn fallback_sound(&self) -> String {
        self.prefs
            .get_string("fallback", None)
            .filter(|f| FALLBACK_SOUNDS.contains(&f.as_str()))
            .unwrap_or_else(|| "none".into())
    }

    pub fn set_fallback_sound(&self, value: &str) {
        self.prefs.edit().put_string("fallback", Some(value)).apply()
    }
}
