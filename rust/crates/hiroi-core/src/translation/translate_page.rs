//! Port of the Kotlin core's `translation/TranslatePage.kt`.

use serde_json::{Value, json};

use super::translation_service::TargetLanguage;
use crate::settings::key_value_store::KeyValueStore;

/// The Translate page translates between Japanese and one other language, either way: which way
/// comes from the text typed, as DeepL's app tells the language as you type.
pub mod translate_direction {
    use super::TargetLanguage;
    use crate::screen_text::{is_digit, is_letter_or_digit};

    /// The language `text` is in, Japanese or `other`: Japanese with kana in it, or kanji
    /// without kana unless `other` is Chinese; text in neither (none yet) counts as Japanese.
    pub fn source_of(text: &str, other: &str) -> String {
        let source = if text.chars().any(is_kana) {
            TargetLanguage::JAPANESE
        } else if text.chars().any(is_han) {
            if other == "zh" { other } else { TargetLanguage::JAPANESE }
        } else if text.chars().any(is_letter) {
            other
        } else {
            TargetLanguage::JAPANESE
        };
        source.to_string()
    }

    /// Kotlin's `Char.isLetter()`
    fn is_letter(c: char) -> bool {
        is_letter_or_digit(c) && !is_digit(c)
    }

    fn is_kana(c: char) -> bool {
        matches!(c, 'ぁ'..='ヿ') && c != '・' || matches!(c, 'ㇰ'..='ㇿ' | 'ｦ'..='ﾝ')
    }

    fn is_han(c: char) -> bool {
        matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' | '々')
    }
}

pub const PREFS: &str = "translate_history";
pub const MAX: usize = 100;
const KEY: &str = "entries";

/// An entry of the [TranslationHistory]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Entry {
    pub text: String,
    pub translation: String,
    pub source: String,
    pub target: String,
}

impl Entry {
    pub fn new(text: &str, translation: &str, source: &str, target: &str) -> Self {
        Entry {
            text: text.into(),
            translation: translation.into(),
            source: source.into(),
            target: target.into(),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"text": self.text, "translation": self.translation, "source": self.source, "target": self.target})
    }

    /// None where a field isn't a string (org.json's `getString` throws)
    pub fn from_json(o: &Value) -> Option<Self> {
        let get = |key: &str| o.get(key)?.as_str().map(str::to_string);
        Some(Entry {
            text: get("text")?,
            translation: get("translation")?,
            source: get("source")?,
            target: get("target")?,
        })
    }
}

/// What was translated on the Translate page, newest first, to go back to: kept on the phone
/// only, at most [MAX] of them, each text once.
pub struct TranslationHistory<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> TranslationHistory<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        TranslationHistory { prefs }
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.prefs
            .get_string(KEY, None)
            .and_then(|text| {
                serde_json::from_str::<Vec<Value>>(&text)
                    .ok()?
                    .iter()
                    .map(Entry::from_json)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `entry` first; it takes the place of the same text's and of `replacing`'s (the text it was typed on from)
    pub fn add(&self, entry: Entry, replacing: Option<&str>) {
        let rest: Vec<Entry> = self
            .entries()
            .into_iter()
            .filter(|e| e.text != entry.text && Some(e.text.as_str()) != replacing)
            .collect();
        self.save(std::iter::once(entry).chain(rest).collect())
    }

    pub fn remove(&self, text: &str) {
        self.save(self.entries().into_iter().filter(|e| e.text != text).collect())
    }

    pub fn clear(&self) {
        self.save(Vec::new())
    }

    fn save(&self, entries: Vec<Entry>) {
        let json = Value::Array(entries.iter().take(MAX).map(Entry::to_json).collect());
        self.prefs.edit().put_string(KEY, Some(&json.to_string())).apply()
    }
}

#[cfg(test)]
#[path = "translate_page_tests.rs"]
mod tests;
