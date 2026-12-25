//! Port of the Kotlin core's `translation/Lfm2Model.kt`.
//!
//! Liquid AI's LFM2-350M-ENJP-MT, a small language model made to translate between Japanese and
//! English, which Hiroi runs on the phone (Llm in the app) for single sentences: it translates
//! casual speech, slang and names better than Firefox's models, in a second or two. In the APK
//! unless it's built without (-Phiroi.lfm2=false); the build downloads it from Hugging Face (LFM
//! Open License v1.0).

use super::translation_service::TargetLanguage;

/// Where the APK has it, stored uncompressed
pub const ASSET: &str = "lfm2/model.gguf";

/// At most this many tokens of translation: a long sentence's, with room to spare
pub const MAX_TOKENS: usize = 512;

const JAPANESE: &str = TargetLanguage::JAPANESE;
const ENGLISH: &str = "en";

/// A step of a translation: by LFM2 or by Firefox's models, `from` → `to`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Step {
    pub lfm2: bool,
    pub from: String,
    pub to: String,
}

impl Step {
    pub fn new(lfm2: bool, from: &str, to: &str) -> Self {
        Step {
            lfm2,
            from: from.into(),
            to: to.into(),
        }
    }
}

/// How `source` → `target` goes: LFM2 between Japanese and English, and Firefox's models
/// between English and another language (Japanese → English → German, German → English →
/// Japanese); none where neither side is Japanese.
pub fn steps(source: &str, target: &str) -> Option<Vec<Step>> {
    if source == target {
        None
    } else if source == JAPANESE && target == ENGLISH {
        Some(vec![Step::new(true, JAPANESE, ENGLISH)])
    } else if source == ENGLISH && target == JAPANESE {
        Some(vec![Step::new(true, ENGLISH, JAPANESE)])
    } else if source == JAPANESE {
        Some(vec![Step::new(true, JAPANESE, ENGLISH), Step::new(false, ENGLISH, target)])
    } else if target == JAPANESE {
        Some(vec![Step::new(false, source, ENGLISH), Step::new(true, ENGLISH, JAPANESE)])
    } else {
        None
    }
}

/// What LFM2 has to be told to translate into `target`; it translates nothing without it.
pub fn system_prompt(target: &str) -> &'static str {
    if target == JAPANESE {
        "Translate to Japanese."
    } else {
        "Translate to English."
    }
}

/// The model's answer as the translation: it sometimes starts a line with "- " as subtitles
/// do, which isn't in the text.
pub fn clean(answer: &str) -> String {
    let trimmed = answer.trim();
    trimmed.strip_prefix("- ").unwrap_or(trimmed).trim().to_string()
}

#[cfg(test)]
#[path = "lfm2_model_tests.rs"]
mod tests;
