//! Port of the Kotlin core's `dictionary/DictionaryKind.kt`.

/// What a term dictionary's entries are, beyond the language of its definitions: words, names
/// (JMnedict), grammar points (DOJG, Bunpro) or encyclopedia articles (Wikipedia, Pixiv). Yomitan's
/// index.json doesn't say, so it's [detected](DictionaryKind::detect), and can be set by hand
/// (`DictionarySettings.setKind`). A kind other than words has its own [tab](DictionaryKind::tab)
/// (`ResultTabs`), and names and encyclopedias show only for text no word matches as much of
/// ([only_without_words](DictionaryKind::only_without_words)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DictionaryKind {
    Words,
    Names,
    Grammar,
    Encyclopedia,
}

const NAME_TITLES: [&str; 6] = ["jmnedict", "enamdict", "names", "人名", "地名", "名前"];
const ENCYCLOPEDIA_TITLES: [&str; 5] = ["wikipedia", "dbpedia", "pixiv", "encyclopedia", "百科"];
const GRAMMAR_TITLES: [&str; 5] = ["grammar", "文法", "文型", "bunpro", "dojg"];
const GRAMMAR_DESCRIPTIONS: [&str; 3] = ["grammar", "文法", "文型"];

/// How many of a dictionary's terms have a name's tag for it to be a name dictionary, at least
const NAMES_SHARE: f64 = 0.5;

impl DictionaryKind {
    /// Every kind, in their order (Kotlin's `entries`)
    pub const ENTRIES: [DictionaryKind; 4] = [
        DictionaryKind::Words,
        DictionaryKind::Names,
        DictionaryKind::Grammar,
        DictionaryKind::Encyclopedia,
    ];

    pub fn id(self) -> &'static str {
        match self {
            DictionaryKind::Words => "words",
            DictionaryKind::Names => "names",
            DictionaryKind::Grammar => "grammar",
            DictionaryKind::Encyclopedia => "encyclopedia",
        }
    }

    pub fn tab(self) -> Option<&'static str> {
        match self {
            DictionaryKind::Words => None,
            DictionaryKind::Names => Some("名前"),
            DictionaryKind::Grammar => Some("文法"),
            DictionaryKind::Encyclopedia => Some("百科"),
        }
    }

    /// Its entries show only for text no word of another kind matches as much of: 春 is a word, not the name Haru
    pub fn only_without_words(self) -> bool {
        matches!(self, DictionaryKind::Names | DictionaryKind::Encyclopedia)
    }

    pub fn of(id: Option<&str>) -> Option<DictionaryKind> {
        let id = id?;
        Self::ENTRIES.into_iter().find(|k| k.id() == id)
    }

    /// The kind of a dictionary by its `title`, its index.json's `description`, and `name_share`:
    /// how many of its terms have a name's tag (category "name", as JMnedict's fem, surname,
    /// place). The title goes first, as descriptions mention much; words if nothing tells.
    pub fn detect(title: &str, description: &str, name_share: f64) -> DictionaryKind {
        fn has_any(text: &str, words: &[&str]) -> bool {
            let text = text.to_lowercase();
            words.iter().any(|w| text.contains(w))
        }
        if has_any(title, &NAME_TITLES) {
            DictionaryKind::Names
        } else if has_any(title, &ENCYCLOPEDIA_TITLES) {
            DictionaryKind::Encyclopedia
        } else if has_any(title, &GRAMMAR_TITLES) {
            DictionaryKind::Grammar
        } else if name_share >= NAMES_SHARE {
            DictionaryKind::Names
        } else if has_any(description, &GRAMMAR_DESCRIPTIONS) {
            DictionaryKind::Grammar
        } else {
            DictionaryKind::Words
        }
    }
}

#[cfg(test)]
#[path = "dictionary_kind_tests.rs"]
mod tests;
