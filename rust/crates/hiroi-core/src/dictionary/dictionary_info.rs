//! Port of the Kotlin core's `dictionary/DictionaryInfo.kt`.

/// `frequencies`: how many frequency values it has (terms and kanji); `frequency_mode` as its
/// index.json says, if it does. `forms`: how many of its terms are forms of other words
/// (`Yomitan.FormOf`); None if it was imported before Hiroi counted them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DictionaryInfo {
    pub id: i64,
    pub title: String,
    pub revision: String,
    pub terms: i32,
    pub meta: i32,
    pub kanji: i32,
    pub frequencies: i32,
    pub frequency_mode: Option<String>,
    pub enabled: bool,
    pub images: i32,
    pub forms: Option<i32>,
}

impl DictionaryInfo {
    /// With Kotlin's defaults for the rest: no frequencies, no mode, enabled, no images, forms unknown
    pub fn new(id: i64, title: impl Into<String>, revision: impl Into<String>, terms: i32, meta: i32, kanji: i32) -> Self {
        DictionaryInfo {
            id,
            title: title.into(),
            revision: revision.into(),
            terms,
            meta,
            kanji,
            frequencies: 0,
            frequency_mode: None,
            enabled: true,
            images: 0,
            forms: None,
        }
    }
}

/// What a dictionary's tag in the results says about it when tapped, as in Yomitan: its title,
/// revision, and its index.json's `author`, `description` and `url` (empty if it has none); how
/// many `terms`, `kanji` and `frequencies` it has.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct DictionarySummary {
    pub title: String,
    pub revision: String,
    pub author: String,
    pub description: String,
    pub url: String,
    pub terms: i32,
    pub kanji: i32,
    pub frequencies: i32,
}

impl DictionarySummary {
    pub fn new(title: impl Into<String>, revision: impl Into<String>) -> Self {
        DictionarySummary {
            title: title.into(),
            revision: revision.into(),
            ..Default::default()
        }
    }
}
