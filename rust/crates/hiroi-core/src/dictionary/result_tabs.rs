//! Port of the Kotlin core's `dictionary/ResultTabs.kt`.
//!
//! The tabs results can be shown in: each term dictionary is in one, by the language of its
//! definitions unless it was put in another (`DictionarySettings.tabs`), and 漢字 shows the
//! words' kanji. A tab shows the same results in the same order, with only its definitions.

pub const KANJI: &str = "漢字";

/// Japanese definitions: a Japanese–Japanese dictionary (国語辞典)
pub const JAPANESE: &str = "国語";

/// The tab of a dictionary with definitions in `language` (its index.json's targetLanguage):
/// 国語 for Japanese, else the language's code (EN, DE). Without one, the language its `title`
/// names ([TITLE_LANGUAGES]: Wadoku's 和独大辞典, JMdict (German)), else `latin` tells:
/// definitions in Latin letters count as English, others as Japanese.
pub fn for_language(language: Option<&str>, latin: bool, title: &str) -> String {
    let code = language
        .map(|l| l.trim().to_lowercase().split('-').next().unwrap_or("").to_string())
        .filter(|c| !c.is_empty())
        .or_else(|| {
            let t = title.to_lowercase();
            TITLE_LANGUAGES
                .iter()
                .find(|(_, words)| words.iter().any(|w| t.contains(w)))
                .map(|(code, _)| code.to_string())
        })
        .unwrap_or_else(|| if latin { "en" } else { "ja" }.to_string());
    if code == "ja" { JAPANESE.to_string() } else { code.to_uppercase() }
}

/// Languages a dictionary's title names, for dictionaries whose index.json doesn't say (neither
/// Wadoku's does, nor JMdict's in other languages than English): 和独 as 和英 is for English, or
/// the language's name, in English or itself
const TITLE_LANGUAGES: [(&str, &[&str]); 10] = [
    ("de", &["和独", "独和", "german", "deutsch"]),
    ("fr", &["和仏", "仏和", "french", "français"]),
    ("es", &["和西", "西和", "spanish", "español"]),
    ("it", &["和伊", "伊和", "italian", "italiano"]),
    ("pt", &["和葡", "葡和", "portuguese", "português"]),
    ("ru", &["和露", "露和", "russian", "русский"]),
    ("nl", &["和蘭", "dutch", "nederlands"]),
    ("sv", &["swedish", "svenska"]),
    ("hu", &["hungarian", "magyar"]),
    ("sl", &["slovenian", "slovene"]),
];

/// The country whose flag stands for a language's tab (English's is the US's, Japanese's
/// Japan's), and the language's name in English (Java's `Locale.getDisplayLanguage(ENGLISH)`)
const FLAG_COUNTRIES: [(&str, &str, &str); 28] = [
    ("ja", "JP", "Japanese"),
    ("en", "US", "English"),
    ("de", "DE", "German"),
    ("fr", "FR", "French"),
    ("es", "ES", "Spanish"),
    ("it", "IT", "Italian"),
    ("pt", "PT", "Portuguese"),
    ("nl", "NL", "Dutch"),
    ("ru", "RU", "Russian"),
    ("uk", "UA", "Ukrainian"),
    ("pl", "PL", "Polish"),
    ("cs", "CZ", "Czech"),
    ("sv", "SE", "Swedish"),
    ("no", "NO", "Norwegian"),
    ("nb", "NO", "Norwegian Bokmål"),
    ("da", "DK", "Danish"),
    ("fi", "FI", "Finnish"),
    ("hu", "HU", "Hungarian"),
    ("el", "GR", "Greek"),
    ("tr", "TR", "Turkish"),
    ("zh", "CN", "Chinese"),
    ("ko", "KR", "Korean"),
    ("vi", "VN", "Vietnamese"),
    ("th", "TH", "Thai"),
    ("id", "ID", "Indonesian"),
    ("ar", "SA", "Arabic"),
    ("he", "IL", "Hebrew"),
    ("hi", "IN", "Hindi"),
];

/// A language's tab as a flag, with the language's name for screen readers
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Flag {
    pub emoji: String,
    pub language: String,
}

impl Flag {
    pub fn new(emoji: impl Into<String>, language: impl Into<String>) -> Self {
        Flag {
            emoji: emoji.into(),
            language: language.into(),
        }
    }
}

/// How `tab` shows: a language's tab ([for_language]) as a flag (🇺🇸 for EN, 🇯🇵 for 国語) with
/// the language's name for screen readers; other tabs, and languages without a flag here, as
/// their name. None for a name.
pub fn flag(tab: &str) -> Option<Flag> {
    let language = if tab == JAPANESE {
        "ja".to_string()
    } else if tab.chars().all(|c| c.is_ascii_uppercase()) {
        tab.to_lowercase()
    } else {
        return None;
    };
    let &(_, country, name) = FLAG_COUNTRIES.iter().find(|(l, _, _)| *l == language)?;
    let emoji: String = country.chars().filter_map(|c| char::from_u32(0x1F1E6 + (c as u32 - 'A' as u32))).collect();
    Some(Flag::new(emoji, name))
}

/// `name` as a tab's name: without spaces, since a result lists its tabs separated by them; None if nothing's left
pub fn clean(name: Option<&str>) -> Option<String> {
    let name: String = name?.chars().filter(|c| !c.is_whitespace()).collect();
    (!name.is_empty() && name != KANJI).then_some(name)
}

#[cfg(test)]
#[path = "result_tabs_tests.rs"]
mod tests;
