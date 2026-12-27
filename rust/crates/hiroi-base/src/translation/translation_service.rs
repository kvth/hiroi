//! Port of the Kotlin core's `translation/TranslationService.kt`.

use serde_json::{Value, json};

use crate::org_json::opt_string;

/// Where translations come from: `type_` is "firefox" (Firefox's models, on the phone), "lfm2"
/// (LFM2, on the phone, single sentences), "deepl" (DeepL's API, with the user's `key`),
/// "libretranslate" (a LibreTranslate server at `url`, with a `key` if it wants one), "custom" (a
/// URL with {text}, {source} and {target}) or "app" (sends the text to a translation app instead
/// of showing a translation).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TranslationService {
    pub type_: String,
    pub url: String,
    pub key: String,
}

pub const TYPES: [&str; 6] = ["firefox", "lfm2", "deepl", "libretranslate", "custom", "app"];

/// Hiroi translated on the phone with Google's ML Kit before, now with Firefox's models.
const MLKIT: &str = "mlkit";

impl TranslationService {
    pub fn new(type_: &str) -> Self {
        TranslationService {
            type_: type_.into(),
            ..Default::default()
        }
    }

    pub fn with_url(mut self, url: &str) -> Self {
        self.url = url.into();
        self
    }

    pub fn with_key(mut self, key: &str) -> Self {
        self.key = key.into();
        self
    }

    pub fn to_json(&self) -> Value {
        json!({"type": self.type_, "url": self.url, "key": self.key})
    }

    /// Shows its translation in Hiroi (not "app"), so it can also fill a card.
    pub fn in_place(&self) -> bool {
        self.type_ != "app"
    }

    /// The service in `o`; None without a "type" (where org.json's `getString` throws)
    pub fn from_json(o: &Value) -> Option<Self> {
        let type_ = o.get("type")?.as_str()?;
        Some(TranslationService {
            type_: if type_ == MLKIT { "firefox".into() } else { type_.into() },
            url: opt_string(o, "url"),
            key: opt_string(o, "key"),
        })
    }
}

/// A language to translate into, by its ISO 639-1 code; all are there in Firefox's models and DeepL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetLanguage {
    pub code: &'static str,
    pub name: &'static str,
}

impl TargetLanguage {
    pub const ALL: [TargetLanguage; 16] = [
        TargetLanguage {
            code: "en",
            name: "English",
        },
        TargetLanguage {
            code: "de",
            name: "Deutsch",
        },
        TargetLanguage {
            code: "fr",
            name: "Français",
        },
        TargetLanguage {
            code: "es",
            name: "Español",
        },
        TargetLanguage {
            code: "it",
            name: "Italiano",
        },
        TargetLanguage {
            code: "pt",
            name: "Português",
        },
        TargetLanguage {
            code: "nl",
            name: "Nederlands",
        },
        TargetLanguage {
            code: "pl",
            name: "Polski",
        },
        TargetLanguage {
            code: "cs",
            name: "Čeština",
        },
        TargetLanguage {
            code: "sv",
            name: "Svenska",
        },
        TargetLanguage {
            code: "tr",
            name: "Türkçe",
        },
        TargetLanguage {
            code: "ru",
            name: "Русский",
        },
        TargetLanguage {
            code: "uk",
            name: "Українська",
        },
        TargetLanguage {
            code: "id",
            name: "Bahasa Indonesia",
        },
        TargetLanguage {
            code: "ko",
            name: "한국어",
        },
        TargetLanguage {
            code: "zh",
            name: "中文（简体）",
        },
    ];

    /// The language translated from, or into on the Translate page
    pub const JAPANESE: &'static str = "ja";

    /// The language of `code`, English if it isn't one
    pub fn of(code: &str) -> TargetLanguage {
        Self::ALL.iter().copied().find(|l| l.code == code).unwrap_or(Self::ALL[0])
    }
}

/// Why a service gave no translation, to show as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationException(pub String);

impl std::fmt::Display for TranslationException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TranslationException {}

impl TranslationException {
    pub fn new(message: impl Into<String>) -> Self {
        TranslationException(message.into())
    }

    pub fn message(&self) -> &str {
        &self.0
    }
}
