//! Port of the Kotlin core's `dictionary/Translator.kt`.
//!
//! Positions in text ([LookupResult::start], `end`, a lookup's `start` and `until`) are char
//! (code point) indices. Internal sort keys that compare lengths use UTF-16 lengths, as Kotlin's
//! `String.length` does, so that results sort exactly as on Kotlin.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use indexmap::{IndexMap, IndexSet};
use regex::Regex;

use crate::dictionary::dictionary_images::DictionaryMedia;
use crate::dictionary::dictionary_kind::DictionaryKind;
use crate::dictionary::dictionary_settings::DictionaryOptions;
use crate::dictionary::meanings;
use crate::dictionary::spelling;
use crate::dictionary::yomitan::{self, Forms, KanjiEntry, TagInfo, TermEntry, TermMeta};
use crate::japanese::deinflector::{self, Deinflection};
use crate::japanese::{fuseji, japanese, mazegaki, romaji, text_variants};

/// Where lookups find their entries: the dictionaries (`DictionaryDb`), or a test's own.
pub trait DictionaryStore {
    /// Entries whose expression or reading is one of `forms`; their glossaries may be left out ([DictionaryStore::with_glossaries]).
    fn find_terms(&self, forms: &[&str]) -> Vec<TermEntry>;

    /// `entries`, in the same order, with their glossaries. The searches can leave those out
    /// (empty), so that only the results that are shown read theirs: they're the big part of a
    /// dictionary, and most entries a lookup finds don't make it into the results.
    fn with_glossaries(&self, entries: Vec<TermEntry>) -> Vec<TermEntry> {
        entries
    }

    fn find_term_meta(&self, expressions: &[&str]) -> Vec<TermMeta>;

    /// The dictionaries turned on that have forms of other words among their terms
    /// ([yomitan::FormOf]): only their entries' glossaries are read to tell those apart.
    fn dictionaries_with_forms(&self) -> HashSet<String> {
        HashSet::new()
    }

    /// The dictionaries turned on whose sequence numbers don't tell words apart, all their terms
    /// having the same one (`DictionaryFile.numbered`): an entry's isn't its word's.
    fn unnumbered_dictionaries(&self) -> HashSet<String> {
        HashSet::new()
    }

    /// The term dictionaries lookups search (turned on), by title, in their order
    fn term_dictionary_titles(&self) -> Vec<String> {
        Vec::new()
    }

    fn find_kanji(&self, character: &str) -> Vec<KanjiEntry>;

    /// Kanji meta bank rows (frequencies) for `character`; [TermMeta::expression] is the character.
    fn find_kanji_meta(&self, _character: &str) -> Vec<TermMeta> {
        Vec::new()
    }

    /// Image `path` of `dictionary`, if the dictionary came with it.
    fn find_media(&self, _dictionary: &str, _path: &str) -> Option<DictionaryMedia> {
        None
    }

    /// What the tags `names` of `dictionary` mean, from its tag bank; unknown tags are left out.
    fn find_tags(&self, _dictionary: &str, _names: &[&str]) -> Vec<TagInfo> {
        Vec::new()
    }

    /// `dictionary`'s entries with one of `sequences` (its related terms, for "Group related terms").
    fn find_terms_by_sequence(&self, _dictionary: &str, _sequences: &[i64]) -> Vec<TermEntry> {
        Vec::new()
    }

    /// Up to `limit` entries of the dictionaries turned on whose expression or reading starts
    /// with `affix`, or ends with it if `suffix`; the shortest first.
    fn find_terms_by_affix(&self, _affix: &str, _suffix: bool, _limit: usize) -> Vec<TermEntry> {
        Vec::new()
    }

    /// The keys (expressions and readings) of the dictionaries turned on that start with `affix`,
    /// or end with it if `suffix`, and that `accepts`, up to `limit` of each. A suffix search only searches
    /// dictionaries that are ready for one ([DictionaryStore::find_terms_by_affix] makes them so): it's for lookups,
    /// which mustn't wait for that.
    fn find_keys(&self, _affix: &str, _suffix: bool, _limit: usize, _accepts: &dyn Fn(&str) -> bool) -> Vec<String> {
        Vec::new()
    }

    /// The keys (expressions and readings) with `text` in them, anywhere, of the dictionaries turned
    /// on whose title `searched` takes; each once. Every key is looked at.
    fn find_keys_with(&self, _text: &str, _searched: &dyn Fn(&str) -> bool) -> Vec<String> {
        Vec::new()
    }

    /// Up to `limit` entries of the dictionaries turned on whose expression or reading
    /// `wildcard` matches ([Wildcard::matches]); the shortest first. Without text at the start
    /// or the end of the pattern, every key is looked at.
    fn find_terms_matching(&self, _wildcard: &Wildcard, _limit: usize) -> Vec<TermEntry> {
        Vec::new()
    }

    /// Up to `limit` entries of the dictionaries turned on whose definitions have the words of
    /// `query` ([meanings::words]), the last as the start of a word too; each with how well it fits,
    /// lower fitting better. Only dictionaries with definitions in Latin letters have them.
    fn find_terms_by_meaning(&self, _query: &str, _limit: usize) -> Vec<(TermEntry, i32)> {
        Vec::new()
    }

    /// How many terms' definitions have each of `words` in the dictionaries turned on, those that any have
    fn meaning_word_counts(&self, _words: &[&str]) -> IndexMap<String, i32> {
        IndexMap::new()
    }

    /// Those of `forms` that are a term's expression or reading in a dictionary turned on
    fn existing_forms(&self, _forms: &[&str]) -> HashSet<String> {
        HashSet::new()
    }
}

macro_rules! delegate_store {
    ($($t:tt)*) => {
        $($t)* {
            fn find_terms(&self, forms: &[&str]) -> Vec<TermEntry> { (**self).find_terms(forms) }
            fn with_glossaries(&self, entries: Vec<TermEntry>) -> Vec<TermEntry> { (**self).with_glossaries(entries) }
            fn find_term_meta(&self, expressions: &[&str]) -> Vec<TermMeta> { (**self).find_term_meta(expressions) }
            fn dictionaries_with_forms(&self) -> HashSet<String> { (**self).dictionaries_with_forms() }
            fn unnumbered_dictionaries(&self) -> HashSet<String> { (**self).unnumbered_dictionaries() }
            fn term_dictionary_titles(&self) -> Vec<String> { (**self).term_dictionary_titles() }
            fn find_kanji(&self, character: &str) -> Vec<KanjiEntry> { (**self).find_kanji(character) }
            fn find_kanji_meta(&self, character: &str) -> Vec<TermMeta> { (**self).find_kanji_meta(character) }
            fn find_media(&self, dictionary: &str, path: &str) -> Option<DictionaryMedia> { (**self).find_media(dictionary, path) }
            fn find_tags(&self, dictionary: &str, names: &[&str]) -> Vec<TagInfo> { (**self).find_tags(dictionary, names) }
            fn find_terms_by_sequence(&self, dictionary: &str, sequences: &[i64]) -> Vec<TermEntry> { (**self).find_terms_by_sequence(dictionary, sequences) }
            fn find_terms_by_affix(&self, affix: &str, suffix: bool, limit: usize) -> Vec<TermEntry> { (**self).find_terms_by_affix(affix, suffix, limit) }
            fn find_keys(&self, affix: &str, suffix: bool, limit: usize, accepts: &dyn Fn(&str) -> bool) -> Vec<String> { (**self).find_keys(affix, suffix, limit, accepts) }
            fn find_keys_with(&self, text: &str, searched: &dyn Fn(&str) -> bool) -> Vec<String> { (**self).find_keys_with(text, searched) }
            fn find_terms_matching(&self, wildcard: &Wildcard, limit: usize) -> Vec<TermEntry> { (**self).find_terms_matching(wildcard, limit) }
            fn find_terms_by_meaning(&self, query: &str, limit: usize) -> Vec<(TermEntry, i32)> { (**self).find_terms_by_meaning(query, limit) }
            fn meaning_word_counts(&self, words: &[&str]) -> IndexMap<String, i32> { (**self).meaning_word_counts(words) }
            fn existing_forms(&self, forms: &[&str]) -> HashSet<String> { (**self).existing_forms(forms) }
        }
    };
}

delegate_store!(impl<T: DictionaryStore + ?Sized> DictionaryStore for &T);
delegate_store!(impl<T: DictionaryStore + ?Sized> DictionaryStore for Box<T>);
delegate_store!(impl<T: DictionaryStore + ?Sized> DictionaryStore for Arc<T>);

/// Kotlin's `String.length`: UTF-16 units, for sort keys that must order as on Kotlin
pub(crate) fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Kotlin's `String.compareTo`: by UTF-16 units
fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

// Kotlin's HashSet/HashMap order, in hiroi-base: OCR orders by it too
pub(crate) use hiroi_base::java_hash;

// ---- Wildcard -------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    /// Any characters, at least this many
    Any(usize),
    One,
}

/// A wildcard search, as Akebi's: * (or ＊) stands for any number of characters, a run of n of
/// them for at least n - 1 (** for one or more), and ? (or ？) for exactly one, anywhere in
/// `query`: 食べ* finds the words starting with 食べ, *べる those ending in べる, *感謝* those
/// with 感謝 in them, 食?る 食べる and 食える, without deinflecting. Without `question_marks` (text
/// from another app, which can be a question: 本当？), only asterisks are wildcards.
#[derive(Debug, Clone)]
pub struct Wildcard {
    pub query: String,
    pub question_marks: bool,
    parts: Vec<Part>,
    regex: OnceLock<Regex>,
}

impl PartialEq for Wildcard {
    fn eq(&self, other: &Self) -> bool {
        self.query == other.query && self.question_marks == other.question_marks
    }
}

impl Eq for Wildcard {}

fn is_star(c: char) -> bool {
    c == '*' || c == '＊'
}

impl Wildcard {
    /// Kotlin's constructor, with question marks as wildcards
    pub fn new(query: impl Into<String>) -> Self {
        Self::with_question_marks(query, true)
    }

    pub fn with_question_marks(query: impl Into<String>, question_marks: bool) -> Self {
        let query = query.into();
        let chars: Vec<char> = query.chars().collect();
        let is_question = |c: char| question_marks && (c == '?' || c == '？');
        let mut parts = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if is_star(c) {
                let mut n = 0;
                while i < chars.len() && is_star(chars[i]) {
                    n += 1;
                    i += 1;
                }
                parts.push(Part::Any(n - 1));
            } else if is_question(c) {
                parts.push(Part::One);
                i += 1;
            } else {
                let start = i;
                while i < chars.len() && !is_star(chars[i]) && !is_question(chars[i]) {
                    i += 1;
                }
                parts.push(Part::Text(chars[start..i].iter().collect()));
            }
        }
        Wildcard {
            query,
            question_marks,
            parts,
            regex: OnceLock::new(),
        }
    }

    /// The wildcard search `query` asks for; None if it has no wildcard.
    pub fn parse(query: &str) -> Option<Wildcard> {
        Self::parse_with(query, true)
    }

    /// [Wildcard::parse]; without `question_marks`, None if it has no asterisk.
    pub fn parse_with(query: &str, question_marks: bool) -> Option<Wildcard> {
        let wildcard = Wildcard::with_question_marks(query, question_marks);
        wildcard.parts.iter().any(|p| !matches!(p, Part::Text(_))).then_some(wildcard)
    }

    /// The text before the first wildcard, which a word has to start with; empty if the query starts with one
    pub fn prefix(&self) -> &str {
        match self.parts.first() {
            Some(Part::Text(t)) => t,
            _ => "",
        }
    }

    /// The text after the last wildcard, which a word has to end with; empty if the query ends with one
    pub fn suffix(&self) -> &str {
        match self.parts.last() {
            Some(Part::Text(t)) => t,
            _ => "",
        }
    }

    /// The longest text without wildcards (the first of them), which the result spans; empty if there's none
    pub fn literal(&self) -> &str {
        let mut best: Option<&str> = None;
        for p in &self.parts {
            if let Part::Text(t) = p
                && best.is_none_or(|b| utf16_len(t) > utf16_len(b))
            {
                best = Some(t);
            }
        }
        best.unwrap_or("")
    }

    /// Where [Wildcard::literal] starts in `query` (a char index)
    pub fn start(&self) -> usize {
        let literal = self.literal();
        if literal.is_empty() {
            return 0;
        }
        self.query.find(literal).map_or(0, |b| char_len(&self.query[..b]))
    }

    /// Words starting with [Wildcard::prefix] and nothing more asked for: Yomitan's own wildcard search, the dictionaries' keys in order
    pub fn prefix_only(&self) -> bool {
        self.parts.len() == 2 && matches!(self.parts[0], Part::Text(_)) && self.parts[1] == Part::Any(0)
    }

    /// Words ending with [Wildcard::suffix] and nothing more asked for
    pub fn suffix_only(&self) -> bool {
        self.parts.len() == 2 && self.parts[0] == Part::Any(0) && matches!(self.parts[1], Part::Text(_))
    }

    fn regex(&self) -> &Regex {
        self.regex.get_or_init(|| {
            // A character is one code point (𠮟 too), as Rust's regex reads them
            let mut pattern = String::from("(?s)^(?:");
            for part in &self.parts {
                match part {
                    Part::Text(t) => pattern.push_str(&regex::escape(t)),
                    Part::Any(min) => pattern.push_str(&format!(".{{{min},}}")),
                    Part::One => pattern.push('.'),
                }
            }
            pattern.push_str(")$");
            Regex::new(&pattern).expect("an escaped pattern")
        })
    }

    /// Whether `text` (a word or its reading) is what `query` asks for
    pub fn matches(&self, text: &str) -> bool {
        self.regex().is_match(text)
    }
}

// ---- Grouping, sorting ----------------------------------------------------------------------

/// How results are grouped, as Yomitan's "Result grouping mode": `mode` "split" (every definition
/// on its own), "group" (term-reading pairs), "term" (by term, whatever the reading) or "merge"
/// (related terms: entries of `main_dictionary` with the same sequence number, with the
/// definitions of the `secondary` dictionaries for their headwords).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grouping {
    pub mode: String,
    pub main_dictionary: String,
    pub secondary: HashSet<String>,
}

impl Default for Grouping {
    fn default() -> Self {
        Grouping {
            mode: "group".to_string(),
            main_dictionary: String::new(),
            secondary: HashSet::new(),
        }
    }
}

impl Grouping {
    pub const MODES: [&'static str; 4] = ["split", "group", "term", "merge"];

    pub fn new(mode: &str) -> Self {
        Self::full(mode, "", &[])
    }

    pub fn with_main(mode: &str, main_dictionary: &str) -> Self {
        Self::full(mode, main_dictionary, &[])
    }

    pub fn full(mode: &str, main_dictionary: &str, secondary: &[&str]) -> Self {
        Grouping {
            mode: mode.to_string(),
            main_dictionary: main_dictionary.to_string(),
            secondary: secondary.iter().map(|s| s.to_string()).collect(),
        }
    }
}

/// Sorting results by frequency: by one frequency dictionary, as Yomitan's "Frequency sorting
/// dictionary" (`ascending` for ranks); or, as the `average` of the lists of ranks in
/// `dictionaries`, by the harmonic mean of each one's lowest value, as the average frequency tag
/// shows it (lower first). `kana_in_word_lists`: lists of words (a kanji card's, "Words with"…)
/// count a word's ranks in kana (㋕) too, not only its spelling's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrequencySort {
    pub dictionaries: Vec<String>,
    pub ascending: bool,
    pub average: bool,
    pub kana_in_word_lists: bool,
}

impl FrequencySort {
    /// One frequency dictionary (Kotlin's second constructor)
    pub fn new(dictionary: &str, ascending: bool) -> Self {
        Self::of(vec![dictionary.to_string()], ascending)
    }

    pub fn of(dictionaries: Vec<String>, ascending: bool) -> Self {
        FrequencySort {
            dictionaries,
            ascending,
            average: false,
            kana_in_word_lists: false,
        }
    }

    /// The value of `m` for `reading` this sorting counts: none if it's a rank in kana and only the spelling's count ([FrequencySort::rank]).
    fn value(m: &TermMeta, reading: Option<&str>, written: bool) -> Option<i32> {
        let f = yomitan::frequency(m, reading)?;
        if written && f.in_kana() && m.expression.chars().any(japanese::is_kanji) {
            return None;
        }
        f.value
    }

    /// A word's number by this sorting, from its frequency `meta` for `reading` (any reading if
    /// None): one list's lowest value for ranks, its highest for occurrence counts; for the
    /// `average`, the harmonic mean of the lowest ranks of the lists that have the word. With
    /// `written`, a word with kanji has only its spelling's values, not its ranks in kana
    /// ([yomitan::Frequency::in_kana]: 上手い's 740㋕, how common うまい is). None if none has it.
    pub fn rank(&self, meta: &[TermMeta], reading: Option<&str>, written: bool) -> Option<i32> {
        let listed = meta.iter().filter(|m| self.dictionaries.contains(&m.dictionary));
        if self.average {
            // Each list's lowest positive value, the lists in the order they come in (as Kotlin's groupBy)
            let mut lists: Vec<(&str, Option<i32>)> = Vec::new();
            for m in listed {
                let v = Self::value(m, reading, written).filter(|&v| v > 0);
                let at = match lists.iter().position(|(d, _)| *d == m.dictionary) {
                    Some(at) => at,
                    None => {
                        lists.push((&m.dictionary, None));
                        lists.len() - 1
                    }
                };
                if let Some(v) = v {
                    lists[at].1 = Some(lists[at].1.map_or(v, |x| x.min(v)));
                }
            }
            let ranks: Vec<i32> = lists.iter().filter_map(|l| l.1).collect();
            return if ranks.is_empty() { None } else { Some(yomitan::harmonic_mean(&ranks)) };
        }
        let values = listed.filter_map(|m| Self::value(m, reading, written));
        if self.ascending { values.min() } else { values.max() }
    }

    /// A word's place by this sorting ([FrequencySort::rank]), the commonest lowest; None if no list has it
    pub fn order(&self, meta: &[TermMeta], reading: Option<&str>, written: bool) -> Option<i64> {
        self.rank(meta, reading, written).map(|r| if self.ascending { r as i64 } else { -(r as i64) })
    }

    /// How common the lists have `term` by its reading together, in its spelling, not only in kana,
    /// to tell a word's readings apart: the sum of 1/rank over them, about how often each has it, so
    /// a list without it counts against it. The average leaves that list out, and a list that
    /// doesn't tell readings apart ranks them all as one, so 今日 would be こんにち, which only such a list has.
    fn together(&self, term: &TermGroup) -> f64 {
        let mut lists: HashMap<&str, i32> = HashMap::new();
        for m in term.meta.iter().filter(|m| self.dictionaries.contains(&m.dictionary)) {
            if let Some(v) = Self::value(m, Some(&term.reading), true).filter(|&v| v > 0) {
                lists.entry(&m.dictionary).and_modify(|least| *least = v.min(*least)).or_insert(v);
            }
        }
        // Added up in one order, as the sum depends on it
        self.dictionaries.iter().filter_map(|d| lists.get(d.as_str())).map(|&v| 1.0 / v as f64).sum()
    }

    /// Whether a result found for `source` is ranked by its spelling's values only
    /// ([FrequencySort::rank]'s written): text with kanji is that spelling; text in kana is the word in kana
    /// too, as common as the better of the two.
    pub fn written(source: &str) -> bool {
        source.chars().any(japanese::is_kanji)
    }
}

// ---- Results --------------------------------------------------------------------------------

/// A result's headword; `primary`: the scanned text matched it (not only related to it, when grouping related terms).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Headword {
    pub expression: String,
    pub reading: String,
    pub primary: bool,
}

impl Headword {
    pub fn new(expression: impl Into<String>, reading: impl Into<String>) -> Self {
        Headword {
            expression: expression.into(),
            reading: reading.into(),
            primary: true,
        }
    }
}

/// A definition to show: an entry with the headwords it's for, as indices into [TermGroup::headwords].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Definition {
    pub entry: TermEntry,
    pub headword_indices: Vec<usize>,
}

/// A result: entries from one or more dictionaries, by default sharing a headword and reading
/// (`expression`, `reading`); grouped otherwise ([Grouping]), they can have several `headwords`,
/// the first being `expression` and `reading`. `source` is the scanned text they matched;
/// `inflections` the transforms from the headword to `source` (empty if it matched as written);
/// `deinflected` the form that was looked up (the headword, or its reading), and `transformed`
/// `source` as it was read for that (TextVariants: as hiragana, iteration marks spelled out…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermGroup {
    pub expression: String,
    pub reading: String,
    pub source: String,
    pub inflections: Vec<String>,
    pub entries: Vec<TermEntry>,
    pub meta: Vec<TermMeta>,
    pub deinflected: String,
    pub transformed: String,
    pub headwords: Vec<Headword>,
    /// The kanji of `expression`, each as the kanji dictionaries have it, in their order
    pub kanji: Vec<KanjiEntry>,
    /// The headword of the result before this one that this is another spelling of (いつ for 何時), if it is
    pub spelling_of: Option<Headword>,
    /// Found by meaning: its headwords' other entries, that the meaning isn't in (other
    /// dictionaries, other senses), which the result shows folded under `entries` ([TermGroup::full]).
    pub more: Vec<TermEntry>,
}

impl TermGroup {
    /// Kotlin's constructor with its defaults: `deinflected` the expression, `transformed` the
    /// source, the one headword `expression` and `reading`, the rest empty
    pub fn new(
        expression: impl Into<String>,
        reading: impl Into<String>,
        source: impl Into<String>,
        inflections: Vec<String>,
        entries: Vec<TermEntry>,
        meta: Vec<TermMeta>,
    ) -> Self {
        let expression = expression.into();
        let reading = reading.into();
        let source = source.into();
        TermGroup {
            deinflected: expression.clone(),
            transformed: source.clone(),
            headwords: vec![Headword::new(expression.clone(), reading.clone())],
            expression,
            reading,
            source,
            inflections,
            entries,
            meta,
            kanji: Vec::new(),
            spelling_of: None,
            more: Vec::new(),
        }
    }

    /// The whole entry: `entries` followed by `more`, as a lookup of the word would have them, for a card
    pub fn full(&self) -> TermGroup {
        if self.more.is_empty() {
            return self.clone();
        }
        let mut entries = self.entries.clone();
        entries.extend(self.more.iter().cloned());
        TermGroup {
            entries,
            more: Vec::new(),
            ..self.clone()
        }
    }

    /// The headword of `entry` in `headwords`; for one without a reading (Bunpro's ざるを得ない), its term's
    pub fn headword_index(&self, entry: &TermEntry) -> usize {
        self.headwords
            .iter()
            .position(|h| h.expression == entry.expression && h.reading == entry.reading)
            .or_else(|| self.headwords.iter().position(|h| h.expression == entry.expression))
            .unwrap_or(0)
    }

    /// `entries` with their headwords; one that's the same as another (dictionary, tags, glossary) comes once, for both.
    pub fn definitions(&self) -> Vec<Definition> {
        let mut out: IndexMap<(&str, &str, &str), (&TermEntry, Vec<usize>)> = IndexMap::new();
        for entry in &self.entries {
            let definition = out
                .entry((entry.dictionary.as_str(), entry.definition_tags.as_str(), entry.glossary.as_str()))
                .or_insert_with(|| (entry, Vec::new()));
            let index = self.headword_index(entry);
            if !definition.1.contains(&index) {
                definition.1.push(index);
            }
        }
        out.into_values()
            .map(|(entry, mut indices)| {
                indices.sort();
                Definition {
                    entry: entry.clone(),
                    headword_indices: indices,
                }
            })
            .collect()
    }
}

/// `start`..`end` is the longest matched text (char indices).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupResult {
    pub start: usize,
    pub end: usize,
    pub terms: Vec<TermGroup>,
    pub kanji: Vec<KanjiEntry>,
    /// Headings of groups of `terms`, for a search that finds them in several ways ([ResultSection])
    pub sections: Vec<ResultSection>,
}

impl LookupResult {
    pub fn new(start: usize, end: usize, terms: Vec<TermGroup>, kanji: Vec<KanjiEntry>) -> Self {
        LookupResult {
            start,
            end,
            terms,
            kanji,
            sections: Vec::new(),
        }
    }

    /// The other forms of result `index`'s word, as spelled: its other headwords (related terms
    /// grouped), and the results that are its other spellings ([TermGroup::spelling_of]), or the
    /// word and its other spellings when it's one. Not its own spelling, which another reading has too.
    pub fn other_forms(&self, index: usize) -> Vec<String> {
        let Some(term) = self.terms.get(index) else { return Vec::new() };
        let word = |t: &TermGroup| match &t.spelling_of {
            Some(h) => (h.expression.clone(), h.reading.clone()),
            None => (t.expression.clone(), t.reading.clone()),
        };
        let w = word(term);
        let mut forms: Vec<String> = Vec::new();
        let spellings = self.terms.iter().filter(|t| word(t) == w).map(|t| &t.expression);
        for form in term.headwords.iter().map(|h| &h.expression).chain(spellings) {
            if !forms.contains(form) {
                forms.push(form.clone());
            }
        }
        forms.retain(|f| *f != term.expression);
        forms
    }
}

/// A heading (`title`, none if empty) over [terms](LookupResult::terms) from `first` on, `count` of them (-1: up to the next
/// section's, or the end); `words`: what its definitions were searched for, if they were. Shown as small `tiles` that open
/// into the whole result (or search its word, on the search page), or else as results are (only the last section can be,
/// its results first in the terms). Tiles can begin with `results`, those of the results listed as such (by index) that
/// are what was searched itself, which take you to their entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResultSection {
    pub first: usize,
    pub title: String,
    pub words: Vec<String>,
    pub count: i32,
    pub tiles: bool,
    pub results: Vec<usize>,
}

impl ResultSection {
    pub fn new(first: usize, title: impl Into<String>) -> Self {
        ResultSection {
            first,
            title: title.into(),
            words: Vec::new(),
            count: -1,
            tiles: true,
            results: Vec::new(),
        }
    }
}

/// The words with a word in them ([Translator::words_with]): those `starting` with it, `ending` with it, and with it `inside`
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordsWith {
    pub starting: Vec<Headword>,
    pub ending: Vec<Headword>,
    pub inside: Vec<Headword>,
}

impl WordsWith {
    /// Whether other words are searched for with `word` in them: kanji and kana, more than one kana (too many words have one)
    pub fn searched(word: &str) -> bool {
        let Some(first) = word.chars().next() else { return false };
        word.chars().all(|c| japanese::is_kanji(c) || japanese::is_kana_only(c.encode_utf8(&mut [0; 4])))
            && (utf16_len(word) > 1 || japanese::is_kanji(first))
    }
}

/// What [Translator::look_up_latin]'s sections are called: the romaji read as kana, by meaning, a spelling meant instead
pub struct SectionTitles {
    pub japanese: Box<dyn Fn(&str) -> String>,
    pub meaning: String,
    pub did_you_mean: Box<dyn Fn(&str) -> String>,
}

// ---- The translator -------------------------------------------------------------------------

/// The entries a wildcard search sorts its results from, the shortest that match
const MAX_WILDCARD_ENTRIES: usize = 500;

/// The words a search's text may be the start of that it shows ([Translator::look_up_completing]), and the longest text that has them
const MAX_COMPLETIONS: usize = 6;
const MAX_COMPLETED: usize = 8;

/// The keys searched for a censored or mixed spelling's words, in each dictionary
const MAX_KEYS: usize = 200;

/// Particles and the copula, which after a kanji aren't a mixed spelling's kana (本を, 車だ, 変な)
const PARTICLES: &str = "をはがにでともへやかのだなねよ";

/// How many kana a kanji of a mixed spelling may read, at most
const MAX_READING: usize = 5;

/// A censored or mixed spelling's steps: after the text as written and the usual variants of the same length
const CHANGED_SPELLING: i32 = 4;

/// The entries a search by meaning sorts its results from, those fitting best
const MAX_MEANING_ENTRIES: usize = 300;

/// The results a section other than the search by meaning shows ([Translator::look_up_latin])
const MAX_SECTION: usize = 8;

/// Shorter words aren't corrected: too much is one edit away from them
const SHORTEST_CORRECTED: usize = 3;

/// Up to which frequency rank a word counts as common, for which way of reading Latin text comes first
const COMMON_RANK: i64 = 10_000;

/// A dictionary agrees with a result found by meaning if its gloss has at most a word more
/// than the best (AGREEING_FIT); each agreeing is worth a word less (AGREEING_WORTH).
const AGREEING_FIT: i32 = 1 << 4;
const AGREEING_WORTH: i32 = 1 << 4;
const MOST_AGREEING: i32 = 3;

/// An entry the dictionary gives no reading: none (imported as its term) or its term again
/// (Bunpro's ざるを得ない, ざるを得ない). A term of kana is its own reading.
fn without_reading(expression: &str, reading: &str) -> bool {
    reading == expression && !japanese::is_kana_only(expression)
}

fn entry_without_reading(entry: &TermEntry) -> bool {
    without_reading(&entry.expression, &entry.reading)
}

/// `source` as it was read to find `form` (`transformed`, TextVariants), with `steps` changes;
/// `fit`: how well a search by meaning fits it, lower fitting better (0 for others); `fits`:
/// the mixed spelling (Mazegaki) an entry of `form` has to be written as to be one it finds (all, if None).
#[derive(Debug, Clone)]
struct Candidate {
    form: String,
    source: Rc<str>,
    conditions: u32,
    inflections: Vec<String>,
    transformed: Rc<str>,
    steps: i32,
    fit: i32,
    fits: Option<Rc<str>>,
}

impl Candidate {
    fn plain(form: String, source: Rc<str>) -> Self {
        Candidate {
            form,
            transformed: source.clone(),
            source,
            conditions: 0,
            inflections: Vec::new(),
            steps: 0,
            fit: 0,
            fits: None,
        }
    }
}

/// What a lookup reads of the settings and the dictionaries' list, once: Kotlin reads them again
/// each time it needs them, which within one lookup gives the same.
struct Ctx {
    options: DictionaryOptions,
    grouping: Grouping,
    sort: Option<FrequencySort>,
    kinds: OnceCell<HashMap<String, DictionaryKind>>,
    with_forms: OnceCell<HashSet<String>>,
    unnumbered: OnceCell<HashSet<String>>,
    spellings: OnceCell<Option<String>>,
}

/// Hashes what's written to it by its length and first bytes only: entries (the keys of the
/// maps below) carry glossaries of kilobytes, which Java hashes once and caches, and hashing
/// them whole would take a lookup much of its time. Equal entries still hash alike.
#[derive(Default)]
struct EntryHasher(u64);

impl std::hash::Hasher for EntryHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        // FNV-1a over the first bytes and the length
        let mut h = self.0 ^ 0xcbf2_9ce4_8422_2325 ^ (bytes.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for &b in &bytes[..bytes.len().min(48)] {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.0 = h;
    }
}

type EntryBuild = std::hash::BuildHasherDefault<EntryHasher>;

/// Entries and what goes with each, in the order they were put
type EntryMap<V> = IndexMap<TermEntry, V, EntryBuild>;

/// The entries a result is made of, each once (by equality, as Kotlin's maps of entries have
/// them), with the candidate that found it if the text matched it (not only related to it)
type Arena = EntryMap<Option<usize>>;

fn arena_entry(arena: &Arena, i: usize) -> &TermEntry {
    arena.get_index(i).expect("an entry").0
}

/// A result with what it's sorted by besides itself; `exact`: the headword is spelled as it was matched.
struct Sortable {
    term: TermGroup,
    steps: i32,
    exact: bool,
    frequency_order: i64,
    fit: i32,
    length: usize,
    source_length: usize,
    min_priority: i32,
    max_score: i32,
    expression_length: usize,
}

/// Yomitan's order (translator.js, _sortTermDictionaryEntries).
fn order(a: &Sortable, b: &Sortable) -> std::cmp::Ordering {
    b.source_length
        .cmp(&a.source_length)
        .then(a.steps.cmp(&b.steps))
        .then(a.term.inflections.len().cmp(&b.term.inflections.len()))
        .then(b.exact.cmp(&a.exact))
        .then(a.fit.cmp(&b.fit))
        .then(a.frequency_order.cmp(&b.frequency_order))
        .then(a.min_priority.cmp(&b.min_priority))
        .then(b.max_score.cmp(&a.max_score))
        .then(b.expression_length.cmp(&a.expression_length))
        .then_with(|| utf16_cmp(&a.term.expression, &b.term.expression))
        .then(b.term.entries.len().cmp(&a.term.entries.len()))
}

/// The readings of a word, where only their frequency sets them apart, by how common the lists
/// have each together ([FrequencySort::together]), in the places they have among `sorted`
fn sort_readings(sorted: &mut [Sortable], sort: &FrequencySort) {
    let mut words: IndexMap<_, Vec<usize>> = IndexMap::new();
    for (i, s) in sorted.iter().enumerate() {
        let word = (s.term.expression.as_str(), s.source_length, s.steps, s.term.inflections.len(), s.exact, s.fit);
        words.entry(word).or_default().push(i);
    }
    let words: Vec<Vec<usize>> = words.into_values().filter(|places| places.len() > 1).collect();
    for places in words {
        let mut readings: Vec<(f64, TermGroup)> = places.iter().map(|&i| (sort.together(&sorted[i].term), sorted[i].term.clone())).collect();
        readings.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        for (i, (_, term)) in places.into_iter().zip(readings) {
            sorted[i].term = term;
        }
    }
}

/// Entries sorted as a result has them: by their dictionary's priority, then the highest score first
fn sort_entries(entries: &mut [TermEntry]) {
    entries.sort_by(|a, b| a.priority.cmp(&b.priority).then(b.score.cmp(&a.score)));
}

/// Yomitan-style lookup: the longest dictionary word, as written or deinflected, starting at a
/// position. `frequency_sort` gives the frequency dictionary to sort by, if any.
pub struct Translator<S> {
    store: S,
    frequency_sort: Box<dyn Fn() -> Option<FrequencySort> + Send + Sync>,
    grouping: Box<dyn Fn() -> Grouping + Send + Sync>,
    /// Each dictionary's kind, by title ([DictionaryKind]): words if it isn't there
    kinds: Box<dyn Fn() -> HashMap<String, DictionaryKind> + Send + Sync>,
    /// Lookups' options: "Part of speech filtering" and "Use deinflections" per dictionary, the scan length and the number of results
    options: Box<dyn Fn() -> DictionaryOptions + Send + Sync>,
}

impl<S: DictionaryStore> Translator<S> {
    /// A translator with Kotlin's defaults: no frequency sorting, term-reading pairs, every
    /// dictionary of words, Yomitan's options. The `with_*` methods set the rest.
    pub fn new(store: S) -> Self {
        Translator {
            store,
            frequency_sort: Box::new(|| None),
            grouping: Box::new(Grouping::default),
            kinds: Box::new(HashMap::new),
            options: Box::new(DictionaryOptions::default),
        }
    }

    pub fn with_frequency_sort(mut self, f: impl Fn() -> Option<FrequencySort> + Send + Sync + 'static) -> Self {
        self.frequency_sort = Box::new(f);
        self
    }

    pub fn with_grouping(mut self, f: impl Fn() -> Grouping + Send + Sync + 'static) -> Self {
        self.grouping = Box::new(f);
        self
    }

    pub fn with_kinds(mut self, f: impl Fn() -> HashMap<String, DictionaryKind> + Send + Sync + 'static) -> Self {
        self.kinds = Box::new(f);
        self
    }

    pub fn with_options(mut self, f: impl Fn() -> DictionaryOptions + Send + Sync + 'static) -> Self {
        self.options = Box::new(f);
        self
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    fn ctx(&self) -> Ctx {
        Ctx {
            options: (self.options)(),
            grouping: (self.grouping)(),
            sort: (self.frequency_sort)(),
            kinds: OnceCell::new(),
            with_forms: OnceCell::new(),
            unnumbered: OnceCell::new(),
            spellings: OnceCell::new(),
        }
    }

    fn kinds<'c>(&self, ctx: &'c Ctx) -> &'c HashMap<String, DictionaryKind> {
        ctx.kinds.get_or_init(|| (self.kinds)())
    }

    fn named(&self, ctx: &Ctx, dictionary: &str) -> bool {
        self.kinds(ctx).get(dictionary).is_some_and(|k| k.only_without_words())
    }

    fn with_forms<'c>(&self, ctx: &'c Ctx) -> &'c HashSet<String> {
        ctx.with_forms.get_or_init(|| self.store.dictionaries_with_forms())
    }

    fn unnumbered<'c>(&self, ctx: &'c Ctx) -> &'c HashSet<String> {
        ctx.unnumbered.get_or_init(|| self.store.unnumbered_dictionaries())
    }

    /// A lookup of `text` from `start` (a char index), with the results' glossaries, up to the text's end.
    pub fn look_up(&self, text: &str, start: usize) -> Option<LookupResult> {
        self.look_up_with(text, start, true, usize::MAX)
    }

    /// `definitions`: read the results' glossaries (not needed for furigana, say). `until`: no word reaches past it (a selection's end).
    pub fn look_up_with(&self, text: &str, start: usize, definitions: bool, until: usize) -> Option<LookupResult> {
        let chars: Vec<char> = text.chars().collect();
        let first = *chars.get(start)?;
        if !text_variants::scans(first) && !fuseji::is_fuseji(first) {
            return None;
        }
        let ctx = self.ctx();
        // From a Latin letter or digit (Ｔシャツ, ＣＤ, １日) or a censored character (○ね), as Yomitan's
        // popup: only with Japanese text near, and only a word
        let latin = text_variants::is_latin(first) || fuseji::is_fuseji(first);
        // As many characters as Yomitan's "Text scan length" says
        let length = ctx.options.scan_length;
        if latin && !chars[start..chars.len().min(start.saturating_add(length))].iter().any(|&c| japanese::is_japanese(c)) {
            return None;
        }
        let mut end = start;
        let limit = until.min(chars.len());
        while end < limit && end - start < length && (text_variants::scans(chars[end]) || fuseji::is_fuseji(chars[end])) {
            end += 1;
        }

        // Longest source first; within one, as written before its variants, deinflected after both.
        let mut candidates = Vec::new();
        for length in (1..=end - start).rev() {
            let source: Rc<str> = chars[start..start + length].iter().collect::<String>().into();
            for variant in text_variants::of(&source) {
                let transformed: Rc<str> = variant.text.as_str().into();
                for d in deinflector::deinflect(&variant.text) {
                    candidates.push(Candidate {
                        form: d.text,
                        source: source.clone(),
                        conditions: d.conditions,
                        inflections: d.inflections,
                        transformed: transformed.clone(),
                        steps: variant.steps,
                        fit: 0,
                        fits: None,
                    });
                }
            }
        }

        let scanned = &chars[start..end];
        candidates.extend(self.censored(scanned));

        let terms = self.match_candidates(&ctx, candidates, definitions, Some(&|longest| self.mixed(scanned, longest)));
        if latin && terms.is_empty() {
            return None;
        }

        let kanji = if !japanese::is_kanji(first) { Vec::new() } else { self.kanji_entries(first.encode_utf8(&mut [0; 4])) };
        let matched = terms.first().map_or(1, |t| char_len(&t.source));
        Some(LookupResult::new(start, start + matched, terms, kanji))
    }

    /// `character` in the kanji dictionaries, with its frequencies
    fn kanji_entries(&self, character: &str) -> Vec<KanjiEntry> {
        let frequencies: Vec<(String, yomitan::Frequency)> = self
            .store
            .find_kanji_meta(character)
            .into_iter()
            .filter_map(|m| yomitan::frequency(&m, None).map(|f| (m.dictionary, f)))
            .collect();
        let mut kanji = self.store.find_kanji(character);
        for k in &mut kanji {
            k.frequencies = frequencies.clone();
        }
        kanji
    }

    /// Kanji `character` alone: what the kanji dictionaries have for it, no words (a kanji's part, or one built with it)
    pub fn look_up_kanji(&self, character: &str) -> LookupResult {
        LookupResult::new(0, char_len(character), Vec::new(), self.kanji_entries(character))
    }

    /// The results for `candidates`, the best first: the entries of their forms that their
    /// conjugation fits. An entry that's a form of another word ([yomitan::FormOf]: 痛く of 痛い,
    /// "adverbial") finds that word, its rules added to the inflections, as Yomitan's
    /// "Use deinflections"; after all the others, as Yomitan has them.
    fn match_candidates(&self, ctx: &Ctx, candidates: Vec<Candidate>, definitions: bool, more: Option<&dyn Fn(usize) -> Vec<Candidate>>) -> Vec<TermGroup> {
        let mut all = candidates;
        let mut matched: EntryMap<usize> = EntryMap::default();
        let mut via_forms: Vec<Candidate> = Vec::new();
        self.match_into(ctx, &all, 0, &mut matched, Some(&mut via_forms));
        // More candidates, if the longest text these matched calls for them
        if let Some(more) = more {
            let longest = matched.values().map(|&c| char_len(&all[c].source)).max().unwrap_or(0);
            let extra = more(longest);
            if !extra.is_empty() {
                let from = all.len();
                all.extend(extra);
                self.match_into(ctx, &all, from, &mut matched, Some(&mut via_forms));
            }
        }
        if !via_forms.is_empty() {
            let from = all.len();
            all.extend(via_forms);
            self.match_into(ctx, &all, from, &mut matched, None);
        }
        // The candidates' order is their rank
        let rank: Vec<usize> = (0..all.len()).collect();
        self.results(ctx, matched, &all, &rank, definitions, false, false, definitions)
    }

    /// Candidates for the words `text` starts with that have censored characters in it ([fuseji]):
    /// the dictionaries' keys it (or a dictionary form of it) can be with them as any character,
    /// searched for by the text before them, or after them if they come first (only if suffix
    /// search is ready). After the others of the same length (`steps`).
    fn censored(&self, text: &[char]) -> Vec<Candidate> {
        if !text.iter().any(|&c| fuseji::is_fuseji(c)) {
            return Vec::new();
        }
        struct Pattern {
            source: Rc<str>,
            form: Deinflection,
            variant: Rc<str>,
        }
        let mut patterns = Vec::new();
        for length in (2..=text.len()).rev() {
            let source: String = text[..length].iter().collect();
            let hiragana = japanese::to_hiragana(&source);
            let source: Rc<str> = source.into();
            let mut variants: Vec<Rc<str>> = vec![source.clone()];
            if *hiragana != *source {
                variants.push(hiragana.into());
            }
            for variant in variants {
                for form in deinflector::deinflect(&variant) {
                    if fuseji::is_censored(&form.text) {
                        patterns.push(Pattern {
                            source: source.clone(),
                            form,
                            variant: variant.clone(),
                        });
                    }
                }
            }
        }
        let mut groups: IndexMap<(String, bool), Vec<&Pattern>> = IndexMap::new();
        for p in &patterns {
            let prefix: String = p.form.text.chars().take_while(|&c| !fuseji::is_fuseji(c)).collect();
            let affix = if !prefix.is_empty() {
                (prefix, false)
            } else {
                let mut last: Vec<char> = p.form.text.chars().rev().take_while(|&c| !fuseji::is_fuseji(c)).collect();
                last.reverse();
                (last.into_iter().collect(), true)
            };
            groups.entry(affix).or_default().push(p);
        }
        let mut out = Vec::new();
        for ((affix, suffix), group) in &groups {
            let keys = self.store.find_keys(affix, *suffix, MAX_KEYS, &|key| group.iter().any(|p| fuseji::matches(&p.form.text, key)));
            for p in group {
                for key in &keys {
                    if fuseji::matches(&p.form.text, key) {
                        out.push(Candidate {
                            form: key.clone(),
                            source: p.source.clone(),
                            conditions: p.form.conditions,
                            inflections: p.form.inflections.clone(),
                            transformed: p.variant.clone(),
                            steps: CHANGED_SPELLING,
                            fit: 0,
                            fits: None,
                        });
                    }
                }
            }
        }
        out
    }

    /// Candidates for the words `text` starts with that it writes with some kanji in kana
    /// ([mazegaki]: 改ざん, ぼう大), if the `longest` text other candidates matched doesn't go past its
    /// first run of kanji or of kana (two or more): the spellings starting with its kanji, or the
    /// readings starting with its kana, whose entries it fits. After the others of the same length.
    fn mixed(&self, text: &[char], longest: usize) -> Vec<Candidate> {
        if text.is_empty() {
            return Vec::new();
        }
        let kana_first = mazegaki::is_kana(text[0]);
        let lead_len = text.iter().take_while(|&&c| mazegaki::is_kana(c) == kana_first && (kana_first || japanese::is_kanji(c))).count();
        if longest > lead_len || lead_len == text.len() || kana_first && lead_len < 2 {
            return Vec::new();
        }
        // A particle after a kanji is no kana for another (本を, 日に): the lookup found the word
        if !kana_first && PARTICLES.contains(text[lead_len]) {
            return Vec::new();
        }
        let lead: String = text[..lead_len].iter().collect();
        struct Form {
            source: Rc<str>,
            form: Deinflection,
            length: usize,
            kanji: usize,
        }
        let mut forms = Vec::new();
        for length in (lead_len + 1..=text.len()).rev() {
            let source: Rc<str> = text[..length].iter().collect::<String>().into();
            for form in deinflector::deinflect(&source) {
                let f = &form.text;
                if f.starts_with(&lead) && f.chars().any(japanese::is_kanji) && f.chars().any(mazegaki::is_kana) {
                    forms.push(Form {
                        source: source.clone(),
                        length: utf16_len(f),
                        kanji: f.chars().filter(|&c| japanese::is_kanji(c)).count(),
                        form,
                    });
                }
            }
        }
        if forms.is_empty() {
            return Vec::new();
        }
        // A spelling has a kanji for each of the text's kana it doesn't have, so it's shorter; a reading longer
        let fits = |key: &str, form: &Form| {
            let key_length = utf16_len(key);
            if kana_first {
                key_length > form.length && key_length <= form.length + MAX_READING * form.kanji
            } else {
                key_length < form.length && key.chars().any(japanese::is_kanji)
            }
        };
        let affix = if kana_first { japanese::to_hiragana(&lead) } else { lead };
        let keys = self.store.find_keys(&affix, false, MAX_KEYS, &|key| forms.iter().any(|f| fits(key, f)));
        let mut out = Vec::new();
        for f in &forms {
            let text: Rc<str> = f.form.text.as_str().into();
            for key in keys.iter().filter(|k| fits(k, f)) {
                out.push(Candidate {
                    form: key.clone(),
                    source: f.source.clone(),
                    conditions: f.form.conditions,
                    inflections: f.form.inflections.clone(),
                    transformed: text.clone(),
                    steps: CHANGED_SPELLING,
                    fit: 0,
                    fits: Some(text.clone()),
                });
            }
        }
        out
    }

    /// Puts each entry of `all[from..]`'s forms that the candidate's conjugation fits into `matched`,
    /// with the first (best) candidate that found it (any, if its dictionary takes any part of
    /// speech). Entries that are forms of other words go in with their other definitions only, if
    /// they have any; the words they're forms of go to `via_forms` as candidates (unless None).
    fn match_into(&self, ctx: &Ctx, all: &[Candidate], from: usize, matched: &mut EntryMap<usize>, mut via_forms: Option<&mut Vec<Candidate>>) {
        let candidates = &all[from..];
        let asked: IndexSet<&str> = candidates.iter().map(|c| c.form.as_str()).collect();
        let asked: Vec<&str> = asked.into_iter().collect();
        let found = self.store.find_terms(&asked);
        let mut by_form: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, entry) in found.iter().enumerate() {
            by_form.entry(entry.expression.as_str()).or_default().push(i);
            if entry.reading != entry.expression {
                by_form.entry(entry.reading.as_str()).or_default().push(i);
            }
        }
        let options = &ctx.options;
        // The entries in the order they're first matched, with the candidate that did (later ones
        // would only put them again, which leaves them as they are)
        let mut first: Vec<Option<usize>> = vec![None; found.len()];
        let mut order: Vec<usize> = Vec::new();
        // Each candidate with each entry it finds, in order
        let mut passes: Vec<(usize, usize)> = Vec::new();
        for (k, candidate) in candidates.iter().enumerate() {
            let Some(entries) = by_form.get(candidate.form.as_str()) else { continue };
            for &i in entries {
                let entry = &found[i];
                if let Some(text) = &candidate.fits
                    && !mazegaki::matches(text, &entry.expression, &entry.reading)
                {
                    continue;
                }
                if !options.parts_of_speech_filter_off.contains(&entry.dictionary)
                    && !deinflector::accepts(candidate.conditions, &entry.rules)
                    && !deinflector::accepts_word(
                        candidate.conditions,
                        &entry.rules,
                        &entry.expression,
                        &entry.reading,
                        &format!("{} {}", entry.term_tags, entry.definition_tags),
                    )
                {
                    continue;
                }
                if first[i].is_none() {
                    first[i] = Some(from + k);
                    order.push(i);
                }
                passes.push((k, i));
            }
        }
        // Only the entries a candidate finds need telling whether they're forms of other words
        // (Kotlin reads all those found: the same results, with fewer glossaries read)
        let mut forms = self.forms(ctx, &found, &order);
        for (k, i) in passes {
            let candidate = &candidates[k];
            let entry = &found[i];
            {
                let Some(split) = &forms[i] else { continue };
                if options.deinflections_off.contains(&entry.dictionary) {
                    continue;
                }
                if let Some(via) = via_forms.as_deref_mut() {
                    for form in &split.forms {
                        let mut inflections = candidate.inflections.clone();
                        inflections.extend(form.rules.iter().cloned());
                        via.push(Candidate {
                            form: form.term.clone(),
                            source: candidate.source.clone(),
                            conditions: form_conditions(&candidate.form, &form.term),
                            inflections,
                            transformed: candidate.transformed.clone(),
                            steps: candidate.steps,
                            fit: 0,
                            fits: None,
                        });
                    }
                }
            }
        }
        let mut found: Vec<Option<TermEntry>> = found.into_iter().map(Some).collect();
        for i in order {
            let mut entry = found[i].take().expect("matched once");
            let candidate = first[i].expect("matched");
            match forms[i].take() {
                None => {
                    matched.entry(entry).or_insert(candidate);
                }
                Some(split) => {
                    if let Some(rest) = split.rest {
                        entry.glossary = rest;
                        matched.entry(entry).or_insert(candidate);
                    }
                }
            }
        }
    }

    /// Of `entries` (those at `which`), those of dictionaries with forms of other words
    /// ([DictionaryStore::dictionaries_with_forms]), their glossaries read and split
    /// ([yomitan::forms]); None for the others.
    fn forms(&self, ctx: &Ctx, entries: &[TermEntry], which: &[usize]) -> Vec<Option<Forms>> {
        let mut out: Vec<Option<Forms>> = vec![None; entries.len()];
        let dictionaries = self.with_forms(ctx);
        if dictionaries.is_empty() {
            return out;
        }
        let mut some: IndexMap<&TermEntry, Vec<usize>, EntryBuild> = IndexMap::default();
        for &i in which {
            let e = &entries[i];
            if dictionaries.contains(&e.dictionary) {
                some.entry(e).or_default().push(i);
            }
        }
        if some.is_empty() {
            return out;
        }
        let read = self.store.with_glossaries(some.keys().map(|&e| e.clone()).collect());
        for ((_, at), full) in some.iter().zip(read) {
            let split = split_forms(full.glossary);
            for &i in &at[1..] {
                out[i] = Some(split.clone());
            }
            out[at[0]] = Some(split);
        }
        out
    }

    /// `matched` without the forms of other words: an entry that's only such forms is left out,
    /// one with other definitions too keeps those. (Lookups ([Translator::match_into]) have done this already.)
    fn without_forms(&self, ctx: &Ctx, matched: EntryMap<usize>) -> EntryMap<usize> {
        let dictionaries = self.with_forms(ctx);
        if dictionaries.is_empty() {
            return matched;
        }
        let unread: Vec<TermEntry> = matched
            .keys()
            .filter(|e| e.glossary.is_empty() && dictionaries.contains(&e.dictionary))
            .cloned()
            .collect();
        if unread.is_empty() {
            return matched;
        }
        let all: Vec<usize> = (0..unread.len()).collect();
        let forms = self.forms(ctx, &unread, &all);
        let split: HashMap<&TermEntry, &Forms, EntryBuild> = unread.iter().zip(&forms).filter_map(|(e, f)| f.as_ref().map(|f| (e, f))).collect();
        let mut out: EntryMap<usize> = EntryMap::default();
        for (entry, candidate) in &matched {
            match split.get(entry) {
                None => {
                    out.insert(entry.clone(), *candidate);
                }
                Some(forms) => {
                    if let Some(rest) = &forms.rest {
                        let mut copy = entry.clone();
                        copy.glossary = rest.clone();
                        out.entry(copy).or_insert(*candidate);
                    }
                }
            }
        }
        out
    }

    /// A search of text in Latin letters, in sections as Akebi's: the word `kana` is all of, if it's
    /// the text typed as romaji; the words of `query`'s meaning; and if neither finds anything, the
    /// words of spellings one edit away ([Translator::correct_meaning]) and, if `correct_romaji`, of romaji one
    /// edit away ([Translator::romaji_corrections]), the romaji first if the text reads as kana. Failing all that,
    /// the words `kana` starts with. The result spans `query`.
    pub fn look_up_latin(&self, query: &str, kana: Option<&str>, correct_romaji: bool, titles: &SectionTitles) -> LookupResult {
        struct Section {
            title: String,
            terms: Vec<TermGroup>,
            words: Vec<String>,
        }
        let mut sections: Vec<Section> = Vec::new();
        let mut partial: Vec<TermGroup> = Vec::new();
        let mut japanese: Option<Section> = None;
        if let Some(kana) = kana {
            let found = self.look_up(kana, 0).map(|r| r.terms).unwrap_or_default();
            let length = char_len(kana);
            if found.iter().any(|t| char_len(&t.source) == length) {
                japanese = Some(Section {
                    title: (titles.japanese)(kana),
                    terms: found.into_iter().filter(|t| char_len(&t.source) == length).take(MAX_SECTION).collect(),
                    words: Vec::new(),
                });
            } else {
                partial = found;
            }
        }
        let meaning = Some(self.look_up_meaning(query).terms).filter(|t| !t.is_empty()).map(|terms| Section {
            title: titles.meaning.clone(),
            terms,
            words: meanings::words(query),
        });
        // Japanese first if it's a common word (taberu, neko), else what the meaning finds (house, not 法施)
        let mut keyed: Vec<(i32, Section)> = Vec::new();
        if let Some(j) = japanese {
            keyed.push((if self.common(&j.terms) { 0 } else { 2 }, j));
        }
        if let Some(m) = meaning {
            keyed.push((1, m));
        }
        keyed.sort_by_key(|(k, _)| *k);
        sections.extend(keyed.into_iter().map(|(_, s)| s));
        if sections.is_empty() {
            let by_meaning = self.correct_meaning(query).and_then(|spelling| {
                let terms = self.look_up_meaning(&spelling).terms;
                (!terms.is_empty()).then(|| Section {
                    title: (titles.did_you_mean)(&spelling),
                    terms: terms.into_iter().take(MAX_SECTION).collect(),
                    words: meanings::words(&spelling),
                })
            });
            let by_romaji = if !correct_romaji {
                None
            } else {
                let forms = self.look_up_forms(&self.romaji_corrections(query), query);
                (!forms.is_empty()).then(|| Section {
                    title: (titles.did_you_mean)(&forms[0].reading),
                    terms: forms.into_iter().take(MAX_SECTION).collect(),
                    words: Vec::new(),
                })
            };
            // The same for what it might have been meant as: tbaemono as 食べ物, but hosue as house, not ホセ
            let mut keyed: Vec<(i32, Section)> = Vec::new();
            let no_meaning = by_meaning.is_none();
            if let Some(r) = by_romaji {
                keyed.push((if kana.is_some() && self.common(&r.terms) || no_meaning { 0 } else { 2 }, r));
            }
            if let Some(m) = by_meaning {
                keyed.push((1, m));
            }
            keyed.sort_by_key(|(k, _)| *k);
            sections.extend(keyed.into_iter().map(|(_, s)| s));
        }
        if sections.is_empty() && !partial.is_empty() {
            sections.push(Section {
                title: (titles.japanese)(kana.expect("partial results of kana")),
                terms: partial,
                words: Vec::new(),
            });
        }
        let mut terms = Vec::new();
        let mut headings = Vec::new();
        for section in sections {
            let mut heading = ResultSection::new(terms.len(), section.title);
            heading.words = section.words;
            headings.push(heading);
            terms.extend(section.terms);
        }
        LookupResult {
            start: 0,
            end: char_len(query),
            terms,
            kanji: Vec::new(),
            sections: headings,
        }
    }

    /// `expression` read `reading` (any reading if None) alone, as a link to one word asks for: a
    /// lookup of it, without the other words it finds (other readings, shorter words); all of
    /// them if none is that word (a link to a word the dictionaries have no more).
    pub fn look_up_word(&self, expression: &str, reading: Option<&str>) -> Option<LookupResult> {
        let mut found = self.look_up(expression, 0)?;
        let wanted = reading.map(japanese::to_hiragana);
        let fits = |term: &TermGroup| {
            term.headwords
                .iter()
                .any(|h| h.expression == expression && wanted.as_ref().is_none_or(|w| japanese::to_hiragana(&h.reading) == *w))
        };
        if found.terms.iter().any(fits) {
            found.terms.retain(fits);
        }
        Some(found)
    }

    /// A lookup of `text` from `start` for the search page, as Akebi's search: if the text from
    /// there is a short word or the start of one ([Translator::completes]), the words it's the start of come
    /// first as tiles under `title` (up to MAX_COMPLETIONS of them, the commonest first, without
    /// the results' own: by the frequency list results are sorted by, else by the dictionaries'
    /// scores and how much they say), then the results as usual. The tiles begin with the results
    /// that are all of the text from there ([ResultSection::results]), so the words typed show
    /// among them, not only below. The results are first in the result's terms, so what takes the
    /// first result (the history, auto-played audio) takes theirs. `title` is told whether there
    /// are such results.
    pub fn look_up_completing(&self, text: &str, start: usize, title: impl Fn(&str, bool) -> String) -> Option<LookupResult> {
        let found = self.look_up(text, start);
        let typed: String = text.chars().skip(start).collect();
        if !Self::completes(&typed) {
            return found;
        }
        let mut completions: Vec<TermGroup> = {
            let shown: HashSet<(&str, &str)> = found
                .as_ref()
                .map(|f| f.terms.iter().map(|t| (t.expression.as_str(), t.reading.as_str())).collect())
                .unwrap_or_default();
            // The commonest by the frequency list results are sorted by, else by the dictionaries' scores (★), then the
            // one with the most to say (十分 before 十一, both ★ in JMdict), then the shortest
            self.look_up_wildcard(&typed, false)
                .terms
                .into_iter()
                .filter(|t| !shown.contains(&(t.expression.as_str(), t.reading.as_str())) && t.expression != typed && t.reading != typed)
                .collect()
        };
        self.sort_commonest_first(&mut completions);
        completions.truncate(MAX_COMPLETIONS);
        if completions.is_empty() {
            return found;
        }
        let mut base = found.unwrap_or_else(|| LookupResult::new(start, char_len(text), Vec::new(), Vec::new()));
        let itself: Vec<usize> = (0..base.terms.len()).filter(|&i| base.terms[i].source == typed).collect();
        let count = base.terms.len();
        let completed = completions.len();
        base.terms.extend(completions);
        base.sections = vec![
            ResultSection {
                count: completed as i32,
                results: itself.clone(),
                ..ResultSection::new(count, title(&typed, !itself.is_empty()))
            },
            ResultSection {
                count: count as i32,
                tiles: false,
                ..ResultSection::new(0, "")
            },
        ];
        Some(base)
    }

    /// Words the commonest first: by frequency as results are sorted (by their spellings' ranks,
    /// not in kana, unless [FrequencySort::kana_in_word_lists]), else by the dictionaries' scores (★),
    /// then the one with the most to say (十分 before 十一, both ★ in JMdict), then the shortest
    fn sort_commonest_first(&self, terms: &mut Vec<TermGroup>) {
        let sort = (self.frequency_sort)();
        let written = sort.as_ref().is_none_or(|s| !s.kana_in_word_lists);
        let mut keyed: Vec<((i64, i32, usize, usize), TermGroup)> = terms
            .drain(..)
            .map(|t| {
                let key = (
                    frequency_order(&t, sort.as_ref(), written),
                    t.entries.iter().map(|e| e.score).max().unwrap_or(i32::MIN),
                    t.entries.iter().map(|e| utf16_len(&e.glossary)).sum::<usize>(),
                    utf16_len(&t.expression),
                );
                (key, t)
            })
            .collect();
        keyed.sort_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)).then(a.3.cmp(&b.3)));
        terms.extend(keyed.into_iter().map(|(_, t)| t));
    }

    /// The other words with `word` in them, as written (by reading, する would have 鋭い), for a result's "Words with" row:
    /// those that start with it, end with it and have it inside (neither at the start nor the end),
    /// up to `limit` each (one more if there are more), the commonest first ([Translator::sort_commonest_first]) of
    /// those a wildcard search finds; each word once, in the first of these it's in. None for a
    /// word of one kana, which too many words have ([WordsWith::searched]).
    pub fn words_with(&self, word: &str, limit: usize) -> WordsWith {
        if !WordsWith::searched(word) {
            return WordsWith::default();
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut words = |terms: Vec<TermGroup>, fits: &dyn Fn(&str) -> bool| -> Vec<Headword> {
            let mut terms: Vec<TermGroup> = terms.into_iter().filter(|t| t.expression != word && fits(&t.expression)).collect();
            self.sort_commonest_first(&mut terms);
            let mut distinct: HashSet<String> = HashSet::new();
            let out: Vec<Headword> = terms
                .into_iter()
                .filter(|t| !seen.contains(&t.expression))
                .filter(|t| distinct.insert(t.expression.clone()))
                .take(limit + 1)
                .map(|t| Headword::new(t.expression, t.reading))
                .collect();
            seen.extend(out.iter().map(|h| h.expression.clone()));
            out
        };
        let starting = words(self.look_up_wildcard(word, false).terms, &|e| e.starts_with(word));
        let ending = words(self.look_up_wildcard(word, true).terms, &|e| e.ends_with(word));
        let pattern = Wildcard::new(format!("**{word}**"));
        let inside = words(self.look_up_wildcard_pattern(&pattern).terms, &|e| {
            // Kotlin's indexOf(word, 1): from the second character on
            let skip = e.chars().next().map_or(0, char::len_utf8);
            e[skip..].find(word).is_some_and(|i| skip + i + word.len() < e.len())
        });
        WordsWith { starting, ending, inside }
    }

    /// Whether `typed` is what a word may be the start of: kanji and kana, not too long (a
    /// sentence is no word's start), and more than one kana (too many words start with one).
    fn completes(typed: &str) -> bool {
        utf16_len(typed) <= MAX_COMPLETED && WordsWith::searched(typed)
    }

    /// Common words written with `kanji`, wherever they have it, for a kanji's row on the kanji
    /// page: the first `limit` of [Translator::all_words_with], each with its commonest reading.
    pub fn common_words_with(&self, kanji: &str, limit: usize) -> Vec<Headword> {
        let words = self.all_words_with(kanji);
        let (terms, _) = self.next_of_words(&words, 0, limit);
        terms.into_iter().map(|t| Headword::new(t.expression, t.reading)).collect()
    }

    /// The next `limit` of `words` from number `from` on that the dictionaries have as words of
    /// their own, as results, each by one reading ([Translator::results_of_words]);
    /// and the number to go on from.
    pub fn next_of_words(&self, words: &[String], from: usize, limit: usize) -> (Vec<TermGroup>, usize) {
        let mut out = Vec::new();
        let mut at = from.min(words.len());
        while out.len() < limit && at < words.len() {
            let some = &words[at..words.len().min(at + limit - out.len())];
            at += some.len();
            out.extend(self.results_of_words(some));
        }
        (out, at)
    }

    /// `words` as results, each by its commonest reading, in their order; without those that are
    /// only another spelling of one of them, as results are put together
    fn results_of_words(&self, words: &[String]) -> Vec<TermGroup> {
        let forms: Vec<&str> = words.iter().map(String::as_str).collect();
        let order: HashMap<&str, usize> = forms.iter().enumerate().map(|(i, w)| (*w, i)).collect();
        let found = self.store.find_terms(&forms).into_iter().filter(|e| order.contains_key(e.expression.as_str())).collect();
        let mut terms = self.wildcard_results(found, "", |_| true).terms;
        self.sort_commonest_first(&mut terms);
        // As results have a word's readings; by one list or none, what more lists know comes first
        match (self.frequency_sort)().filter(|s| s.average) {
            Some(sort) => terms.sort_by(|a, b| sort.together(b).total_cmp(&sort.together(a))),
            None => terms.sort_by_key(|t| std::cmp::Reverse(lists_with(t))),
        }
        let mut seen = HashSet::new();
        terms.retain(|t| seen.insert(t.expression.clone()));
        terms.sort_by_key(|t| order.get(t.expression.as_str()).copied().unwrap_or(usize::MAX));
        terms
    }

    /// Every word written with `kanji`, wherever it has it, for a kanji card's "More words": the
    /// commonest first ([Translator::commonest_first]), those no list ranks after them, the
    /// shortest first; without a frequency list the shortest (MAX_WILDCARD_ENTRIES) by the
    /// dictionaries' scores ([Translator::sort_commonest_first]), then the rest. Not `kanji` itself.
    /// From the dictionaries of words: names, encyclopedias and grammar are only searched if there
    /// are no others (a scope of a name dictionary).
    pub fn all_words_with(&self, kanji: &str) -> Vec<String> {
        let kinds = (self.kinds)();
        let of_words = |title: &str| kinds.get(title).copied().unwrap_or(DictionaryKind::Words) == DictionaryKind::Words;
        let any = self.store.term_dictionary_titles().iter().any(|t| of_words(t));
        let mut words = self.store.find_keys_with(kanji, &|title| !any || of_words(title));
        words.retain(|w| w != kanji);
        words.sort_by_cached_key(|w| char_len(w));
        if (self.frequency_sort)().is_some() {
            return self.commonest_first(&words);
        }
        let mut terms = self.results_of_words(&words[..words.len().min(MAX_WILDCARD_ENTRIES)]);
        self.sort_commonest_first(&mut terms);
        let sorted: IndexSet<String> = terms.into_iter().map(|t| t.expression).chain(words).collect();
        sorted.into_iter().collect()
    }

    /// `words` the commonest first, as results are sorted (by one frequency list or the lists'
    /// average), whichever reading of a word ranks best, by their spellings' ranks (not in kana,
    /// unless [FrequencySort::kana_in_word_lists]); those no list ranks after them, as they were. As
    /// they are without a frequency list.
    pub fn commonest_first(&self, words: &[String]) -> Vec<String> {
        if words.len() < 2 {
            return words.to_vec();
        }
        let Some(sort) = (self.frequency_sort)() else { return words.to_vec() };
        let distinct: IndexSet<&str> = words.iter().map(String::as_str).collect();
        let distinct: Vec<&str> = distinct.into_iter().collect();
        let mut by_word: IndexMap<String, Vec<TermMeta>> = IndexMap::new();
        for m in self.store.find_term_meta(&distinct) {
            by_word.entry(m.expression.clone()).or_default().push(m);
        }
        let order: HashMap<&str, i64> = by_word
            .iter()
            .filter_map(|(word, meta)| sort.order(meta, None, !sort.kana_in_word_lists).map(|o| (word.as_str(), o)))
            .collect();
        if order.is_empty() {
            return words.to_vec();
        }
        let mut sorted = words.to_vec();
        sorted.sort_by_key(|w| order.get(w.as_str()).copied().unwrap_or(i64::MAX));
        sorted
    }

    /// Whether the first of `terms` is a common word, as the frequency dictionary results are
    /// sorted by ranks it (COMMON_RANK); without one (or with occurrence counts) it counts as one.
    fn common(&self, terms: &[TermGroup]) -> bool {
        let Some(sort) = (self.frequency_sort)() else { return true };
        if !sort.ascending {
            return true;
        }
        frequency_order(&terms[0], Some(&sort), FrequencySort::written(&terms[0].source)) <= COMMON_RANK
    }

    /// `query` with each of its words ([meanings::words]) that no definition has spelled as the
    /// most common spelling one edit away that some have (wter → water); None if none is changed.
    pub fn correct_meaning(&self, query: &str) -> Option<String> {
        let words = meanings::words(query);
        if words.is_empty() {
            return None;
        }
        let asked: Vec<&str> = words.iter().map(String::as_str).collect();
        let known = self.store.meaning_word_counts(&asked);
        let mut changed = false;
        let corrected: Vec<String> = words
            .iter()
            .map(|word| {
                if known.contains_key(word) || utf16_len(word) < SHORTEST_CORRECTED {
                    return word.clone();
                }
                let edits = spelling::edits(word);
                let edits: Vec<&str> = edits.iter().map(String::as_str).collect();
                let counts = self.store.meaning_word_counts(&edits);
                // The first of the most common, as Kotlin's maxByOrNull
                let mut best: Option<(&String, i32)> = None;
                for (w, &c) in &counts {
                    if best.is_none_or(|(_, b)| c > b) {
                        best = Some((w, c));
                    }
                }
                match best {
                    Some((w, _)) => {
                        changed = true;
                        w.clone()
                    }
                    None => word.clone(),
                }
            })
            .collect();
        changed.then(|| corrected.join(" "))
    }

    /// The kana of the romaji one edit away from `romaji` (tbaeru → たべる) that are a word, or
    /// a conjugation of one, in a dictionary: hiragana, and katakana for words written in it.
    pub fn romaji_corrections(&self, romaji: &str) -> Vec<String> {
        let word = romaji.to_lowercase();
        if utf16_len(&word) < SHORTEST_CORRECTED || word.chars().any(|c| !c.is_ascii_lowercase()) {
            return Vec::new();
        }
        let mut kana: IndexSet<String> = IndexSet::new();
        for edit in spelling::edits(&word) {
            let k = romaji::to_kana(&edit);
            if !k.is_empty() && !k.chars().any(|c| c.is_ascii_lowercase()) {
                let katakana = japanese::to_katakana(&k);
                kana.insert(k);
                kana.insert(katakana);
            }
        }
        let forms: Vec<Vec<String>> = kana.iter().map(|k| deinflector::deinflect(k).into_iter().map(|d| d.text).collect()).collect();
        let all: IndexSet<&str> = forms.iter().flatten().map(String::as_str).collect();
        let all: Vec<&str> = all.into_iter().collect();
        let existing = self.store.existing_forms(&all);
        kana.iter()
            .zip(&forms)
            .filter(|(_, f)| f.iter().any(|f| existing.contains(f)))
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// The words `forms` are, or conjugations of, sorted as other results; `source` is what was searched
    fn look_up_forms(&self, forms: &[String], source: &str) -> Vec<TermGroup> {
        if forms.is_empty() {
            return Vec::new();
        }
        let source: Rc<str> = source.into();
        let mut candidates = Vec::new();
        for form in forms {
            for d in deinflector::deinflect(form) {
                candidates.push(Candidate {
                    conditions: d.conditions,
                    inflections: d.inflections,
                    ..Candidate::plain(d.text, source.clone())
                });
            }
        }
        let ctx = self.ctx();
        self.match_candidates(&ctx, candidates, true, None)
    }

    /// A wildcard search ([Wildcard]): the words starting with `affix`, or ending with it if
    /// `suffix`, as written (not deinflected), the shortest first, then sorted as other results.
    /// The result spans `affix`.
    pub fn look_up_wildcard(&self, affix: &str, suffix: bool) -> LookupResult {
        let found = self.store.find_terms_by_affix(affix, suffix, MAX_WILDCARD_ENTRIES);
        self.wildcard_results(found, affix, |e| if suffix { e.ends_with(affix) } else { e.starts_with(affix) })
    }

    /// A wildcard search ([Wildcard]): the words, or their readings, the pattern matches, as
    /// written (not deinflected), the shortest first, then sorted as other results. The result
    /// spans the pattern's [Wildcard::literal], which the results' source is.
    pub fn look_up_wildcard_pattern(&self, wildcard: &Wildcard) -> LookupResult {
        if wildcard.prefix_only() {
            return self.look_up_wildcard(wildcard.prefix(), false);
        }
        if wildcard.suffix_only() {
            return self.look_up_wildcard(wildcard.suffix(), true);
        }
        let found = self.store.find_terms_matching(wildcard, MAX_WILDCARD_ENTRIES);
        self.wildcard_results(found, wildcard.literal(), |e| wildcard.matches(e))
    }

    /// The results of a wildcard search that found `found`, each by its expression if that `matches`, else by its reading
    fn wildcard_results(&self, found: Vec<TermEntry>, source: &str, matches: impl Fn(&str) -> bool) -> LookupResult {
        let source_rc: Rc<str> = source.into();
        let mut matched: EntryMap<usize> = EntryMap::default();
        let mut candidates: IndexMap<String, Candidate> = IndexMap::new();
        for entry in found {
            let form = if matches(&entry.expression) { &entry.expression } else { &entry.reading };
            let c = match candidates.get_index_of(form.as_str()) {
                Some(c) => c,
                None => candidates.insert_full(form.clone(), Candidate::plain(form.clone(), source_rc.clone())).0,
            };
            matched.insert(entry, c);
        }
        let all: Vec<Candidate> = candidates.into_values().collect();
        let rank: Vec<usize> = (0..all.len()).collect();
        let ctx = self.ctx();
        let terms = self.results(&ctx, matched, &all, &rank, true, false, true, false);
        LookupResult::new(0, char_len(source), terms, Vec::new())
    }

    /// A search by meaning: the words whose definitions have the words of `query` (English,
    /// German…), those whose definition is more nearly just those words first, then sorted as
    /// other results. The result spans `query`.
    pub fn look_up_meaning(&self, query: &str) -> LookupResult {
        let source: Rc<str> = query.into();
        let mut fits: EntryMap<i32> = EntryMap::default();
        for (entry, fit) in self.store.find_terms_by_meaning(query, MAX_MEANING_ENTRIES) {
            fits.insert(entry, fit);
        }
        let mut all = Vec::with_capacity(fits.len());
        let mut matched: EntryMap<usize> = EntryMap::default();
        for (i, (entry, fit)) in fits.into_iter().enumerate() {
            all.push(Candidate {
                fit,
                ..Candidate::plain(entry.expression.clone(), source.clone())
            });
            matched.insert(entry, i);
        }
        let mut by_fit: Vec<usize> = (0..all.len()).collect();
        by_fit.sort_by_key(|&c| all[c].fit);
        let mut rank = vec![0; all.len()];
        for (r, &c) in by_fit.iter().enumerate() {
            rank[c] = r;
        }
        let ctx = self.ctx();
        LookupResult::new(0, char_len(query), self.results(&ctx, matched, &all, &rank, true, true, false, false), Vec::new())
    }

    /// The results for the `found` entries, each with the candidate that found it; `rank`: the
    /// candidates' order, best first. `definitions`: with their glossaries; `more`: with their
    /// headwords' other entries too ([TermGroup::more]); `other_spellings`: with the words' spellings
    /// the text didn't match ([Translator::with_other_spellings]).
    #[allow(clippy::too_many_arguments)]
    fn results(
        &self,
        ctx: &Ctx,
        found: EntryMap<usize>,
        candidates: &[Candidate],
        rank: &[usize],
        definitions: bool,
        more: bool,
        shortest_first: bool,
        other_spellings: bool,
    ) -> Vec<TermGroup> {
        let matched = self.without_names(ctx, candidates, self.without_forms(ctx, found));
        let mut arena: Arena = matched.into_iter().map(|(e, c)| (e, Some(c))).collect();
        let all: Vec<usize> = (0..arena.len()).collect();
        let groups = self.group(ctx, &mut arena, &all, &ctx.grouping);
        let arena = &arena;
        let expressions: IndexSet<&str> = groups.iter().flatten().map(|&i| arena_entry(arena, i).expression.as_str()).collect();
        let mut expressions: Vec<&str> = expressions.into_iter().collect();
        // Kotlin's HashSet: the meta comes in its order
        java_hash::order(&mut expressions);
        let meta = if expressions.is_empty() { Vec::new() } else { self.store.find_term_meta(&expressions) };
        let sort = ctx.sort.as_ref();
        let candidate_of = |i: usize| *arena.get_index(i).expect("an entry").1;
        let mut sorted: Vec<Sortable> = Vec::with_capacity(groups.len());
        for group in &groups {
            // The best candidate of the entries the text matched (related ones it didn't)
            let Some(candidate) = group.iter().filter_map(|&i| candidate_of(i)).min_by_key(|&c| rank[c]) else { continue };
            let candidate = &candidates[candidate];
            let group_entries: Vec<&TermEntry> = group.iter().map(|&i| arena_entry(arena, i)).collect();
            // Each headword once, primary if any of its entries is
            let mut headwords: IndexMap<(&str, &str), Headword> = IndexMap::new();
            for (&i, e) in group.iter().zip(&group_entries) {
                let primary = candidate_of(i).is_some();
                headwords
                    .entry((&e.expression, &e.reading))
                    .and_modify(|h| h.primary |= primary)
                    .or_insert_with(|| Headword {
                        expression: e.expression.clone(),
                        reading: e.reading.clone(),
                        primary,
                    });
            }
            let headwords: Vec<Headword> = headwords.into_values().collect();
            let mut headwords = self.with_readings(ctx, self.folded_kana_readings(ctx, headwords, &group_entries), &group_entries);
            headwords.sort_by_key(|h| !h.primary);
            let first = &headwords[0];
            let names: HashSet<&str> = headwords.iter().map(|h| h.expression.as_str()).collect();
            let mut entries: Vec<TermEntry> = group_entries.iter().map(|&e| e.clone()).collect();
            sort_entries(&mut entries);
            let mut term_meta: Vec<TermMeta> = meta.iter().filter(|m| names.contains(m.expression.as_str())).cloned().collect();
            term_meta.sort_by_key(|m| m.priority);
            // Found by meaning, any spelling is as good (食べる and 喰べる)
            let exact = candidate.fit > 0 || candidate.form == first.expression;
            let term = TermGroup {
                expression: first.expression.clone(),
                reading: first.reading.clone(),
                source: candidate.source.to_string(),
                inflections: candidate.inflections.clone(),
                entries,
                meta: term_meta,
                deinflected: candidate.form.clone(),
                transformed: candidate.transformed.to_string(),
                headwords,
                kanji: Vec::new(),
                spelling_of: None,
                more: Vec::new(),
            };
            let frequency_order = frequency_order(&term, sort, FrequencySort::written(&term.source));
            let fit = agreed(group, arena, candidates, candidate.fit);
            sorted.push(Sortable {
                steps: candidate.steps,
                exact,
                frequency_order,
                fit,
                length: char_len(&candidate.form),
                source_length: utf16_len(&term.source),
                min_priority: term.entries.iter().map(|e| e.priority).min().unwrap_or(i32::MAX),
                max_score: term.entries.iter().map(|e| e.score).max().unwrap_or(i32::MIN),
                expression_length: utf16_len(&term.expression),
                term,
            });
        }
        if shortest_first {
            sorted.sort_by(|a, b| a.length.cmp(&b.length).then_with(|| order(a, b)));
        } else {
            sorted.sort_by(order);
        }
        if let Some(sort) = sort.filter(|s| s.average) {
            sort_readings(&mut sorted, sort);
        }
        let words: Vec<TermGroup> = sorted.into_iter().map(|s| s.term).collect();
        let words = if other_spellings { self.with_other_spellings(ctx, words) } else { words };
        let mut shown = self.spellings_after_words(ctx, words);
        // As many words as there can be results, each with its spellings
        let mut count = 0;
        let keep = shown
            .iter()
            .take_while(|t| {
                if t.spelling_of.is_some() {
                    return true;
                }
                count += 1;
                count <= ctx.options.max_results
            })
            .count();
        shown.truncate(keep);
        if !definitions {
            return shown;
        }
        let others = if more { self.other_entries(ctx, &shown) } else { Vec::new() };
        let mut entries: IndexSet<TermEntry, EntryBuild> = IndexSet::default();
        for e in shown.iter().flat_map(|t| &t.entries).chain(others.iter().flatten()) {
            if !entries.contains(e) {
                entries.insert(e.clone());
            }
        }
        // Related entries (grouped by sequence) can be forms of other words too: only their other definitions show.
        let with_forms = self.with_forms(ctx);
        let read = self.store.with_glossaries(entries.iter().cloned().collect());
        let full: Vec<Option<TermEntry>> = read
            .into_iter()
            .map(|mut read| {
                if with_forms.contains(&read.dictionary) {
                    read.glossary = split_forms(read.glossary).rest?;
                }
                Some(read)
            })
            .collect();
        let read_of = |e: &TermEntry| entries.get_index_of(e).and_then(|i| full[i].clone());
        let mut kanji: HashMap<char, Vec<KanjiEntry>> = HashMap::new();
        let mut out = Vec::with_capacity(shown.len());
        for (i, mut term) in shown.into_iter().enumerate() {
            let read: Vec<TermEntry> = term.entries.iter().filter_map(read_of).collect();
            if read.is_empty() {
                continue;
            }
            let folded: Vec<TermEntry> = others.get(i).map(|o| o.iter().filter_map(read_of).collect()).unwrap_or_default();
            let chars: IndexSet<char> = term.expression.chars().filter(|&c| japanese::is_kanji(c)).collect();
            let mut of_word = Vec::new();
            for c in chars {
                let entries = kanji.entry(c).or_insert_with(|| self.kanji_entries(c.encode_utf8(&mut [0; 4])));
                of_word.extend(entries.iter().cloned());
            }
            term.entries = read;
            term.kanji = of_word;
            term.more = folded;
            out.push(term);
        }
        out
    }

    /// For each of `terms` (found by meaning), the entries of its headwords that it doesn't have:
    /// those of other dictionaries, and other senses, sorted as its own. Not those of names and
    /// encyclopedias ([DictionaryKind::only_without_words]), as a lookup of the word leaves them out.
    fn other_entries(&self, ctx: &Ctx, terms: &[TermGroup]) -> Vec<Vec<TermEntry>> {
        if terms.is_empty() {
            return Vec::new();
        }
        let asked: IndexSet<&str> = terms.iter().flat_map(|t| &t.headwords).map(|h| h.expression.as_str()).collect();
        let asked: Vec<&str> = asked.into_iter().collect();
        let found: Vec<TermEntry> = self.store.find_terms(&asked).into_iter().filter(|e| !self.named(ctx, &e.dictionary)).collect();
        terms
            .iter()
            .map(|term| {
                let headwords: HashSet<(&str, &str)> = term.headwords.iter().map(|h| (h.expression.as_str(), h.reading.as_str())).collect();
                // Those without a reading for a term it has one reading of
                let mut counts: HashMap<&str, usize> = HashMap::new();
                for h in &term.headwords {
                    *counts.entry(&h.expression).or_default() += 1;
                }
                let have: HashSet<&TermEntry> = term.entries.iter().collect();
                let mut seen: HashSet<&TermEntry> = HashSet::new();
                let mut out: Vec<TermEntry> = found
                    .iter()
                    .filter(|e| {
                        (headwords.contains(&(e.expression.as_str(), e.reading.as_str()))
                            || entry_without_reading(e) && counts.get(e.expression.as_str()) == Some(&1))
                            && !have.contains(e)
                    })
                    .filter(|e| seen.insert(e))
                    .cloned()
                    .collect();
                sort_entries(&mut out);
                out
            })
            .collect()
    }

    /// `matched` without the entries of names and encyclopedias ([DictionaryKind::only_without_words])
    /// for text a word of another dictionary matches as much of: 春 is a word, not the name Haru,
    /// but 田中 is a name if no word is 田中.
    fn without_names(&self, ctx: &Ctx, candidates: &[Candidate], matched: EntryMap<usize>) -> EntryMap<usize> {
        if !matched.keys().any(|e| self.named(ctx, &e.dictionary)) {
            return matched;
        }
        let Some(longest_word) = matched
            .iter()
            .filter(|(e, _)| !self.named(ctx, &e.dictionary))
            .map(|(_, &c)| utf16_len(&candidates[c].source))
            .max()
        else {
            return matched;
        };
        matched
            .into_iter()
            .filter(|(e, c)| !self.named(ctx, &e.dictionary) || utf16_len(&candidates[*c].source) > longest_word)
            .collect()
    }

    /// `terms` with each one that's another spelling of an earlier one ([Translator::spellings_dictionary]'s entries
    /// of the same sequence, read the same: 何時 of いつ, 逼る of 迫る) moved to follow it, marked as such
    /// ([TermGroup::spelling_of]), in their order. Among homophones they'd be hard to find.
    fn spellings_after_words(&self, ctx: &Ctx, terms: Vec<TermGroup>) -> Vec<TermGroup> {
        let Some(dictionary) = self.spellings_dictionary(ctx) else { return terms };
        // A term's keys in the order of Kotlin's HashSet of them: a term whose keys are of two
        // words is a spelling of the first word they find in it
        let keys = |term: &TermGroup| -> Vec<(i64, String)> {
            let mut keys: Vec<(i64, String)> = Vec::new();
            for e in term.entries.iter().filter(|e| e.dictionary == *dictionary && e.sequence >= 0) {
                let key = (e.sequence, japanese::to_hiragana(&e.reading));
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            java_hash::order(&mut keys);
            keys
        };
        let mut words: Vec<(TermGroup, Vec<TermGroup>)> = Vec::new();
        let mut word_of: HashMap<(i64, String), usize> = HashMap::new();
        for mut term in terms {
            let keys = keys(&term);
            if let Some(&word) = keys.iter().find_map(|k| word_of.get(k)) {
                let (main, spellings) = &mut words[word];
                term.spelling_of = Some(Headword::new(main.expression.clone(), main.reading.clone()));
                spellings.push(term);
                continue;
            }
            for key in keys {
                word_of.entry(key).or_insert(words.len());
            }
            words.push((term, Vec::new()));
        }
        let mut out = Vec::new();
        for (word, spellings) in words {
            out.push(word);
            out.extend(spellings);
        }
        out
    }

    /// The dictionary whose sequences tell a word's spellings ([Translator::with_other_spellings], [Translator::spellings_after_words]):
    /// the main dictionary ([Grouping::main_dictionary]) if one is set, else the first word dictionary
    /// that numbers its entries, Jitendex's or JMdict's, whose sequence is a word's entry, the forms its
    /// forms table lists. Only its: 漢検漢字辞典 gives 撒く, 巻く, 蒔く… one sequence as homophones, which
    /// aren't spellings of one word, and 和独辞典 numbers all its terms 0 ([DictionaryStore::unnumbered_dictionaries]).
    fn spellings_dictionary<'c>(&self, ctx: &'c Ctx) -> Option<&'c String> {
        ctx.spellings
            .get_or_init(|| {
                let titles = self.store.term_dictionary_titles();
                let unnumbered = self.unnumbered(ctx);
                let main = &ctx.grouping.main_dictionary;
                if titles.contains(main) && !unnumbered.contains(main) {
                    return Some(main.clone());
                }
                let kinds = self.kinds(ctx);
                titles
                    .into_iter()
                    .find(|t| !unnumbered.contains(t) && kinds.get(t).copied().unwrap_or(DictionaryKind::Words) == DictionaryKind::Words)
            })
            .as_ref()
    }

    /// `words` followed by the other spellings of those that can show that the text didn't match
    /// (足が付く of 足がつく, 逼る of 迫る): [Translator::spellings_dictionary]'s entries of the same sequence, read the
    /// same, as it lists them, each spelling's entries in all dictionaries, as found the way its word
    /// was. [Translator::spellings_after_words] puts them after their words. Not when grouping related terms, which
    /// makes them the results' headwords.
    fn with_other_spellings(&self, ctx: &Ctx, mut words: Vec<TermGroup>) -> Vec<TermGroup> {
        let grouping = &ctx.grouping;
        if grouping.mode == "merge" || words.is_empty() {
            return words;
        }
        let Some(dictionary) = self.spellings_dictionary(ctx) else { return words };
        let key = |expression: &str, reading: &str| (expression.to_string(), japanese::to_hiragana(reading));
        // Each word by its entries' sequence and reading, the first word for each
        let mut word_of: IndexMap<(i64, String), usize> = IndexMap::new();
        for (w, word) in words.iter().enumerate().take(ctx.options.max_results) {
            for entry in &word.entries {
                if entry.dictionary == *dictionary && entry.sequence >= 0 {
                    word_of.entry((entry.sequence, japanese::to_hiragana(&entry.reading))).or_insert(w);
                }
            }
        }
        if word_of.is_empty() {
            return words;
        }
        // The results' headwords, and their entries (one without a reading isn't a spelling of its own)
        let mut have: HashSet<(String, String)> = HashSet::new();
        for word in &words {
            for h in &word.headwords {
                have.insert(key(&h.expression, &h.reading));
            }
            for e in &word.entries {
                have.insert(key(&e.expression, &e.reading));
            }
        }
        let sequences: IndexSet<i64> = word_of.keys().map(|(s, _)| *s).collect();
        let sequences: Vec<i64> = sequences.into_iter().collect();
        let mut spelling_of: IndexMap<(String, String), usize> = IndexMap::new();
        for entry in self.store.find_terms_by_sequence(dictionary, &sequences) {
            let Some(&word) = word_of.get(&(entry.sequence, japanese::to_hiragana(&entry.reading))) else { continue };
            let spelling = key(&entry.expression, &entry.reading);
            if !have.contains(&spelling) {
                spelling_of.entry(spelling).or_insert(word);
            }
        }
        if spelling_of.is_empty() {
            return words;
        }
        let asked: IndexSet<&str> = spelling_of.keys().map(|(e, _)| e.as_str()).collect();
        let asked: Vec<&str> = asked.into_iter().collect();
        let entries: Vec<TermEntry> = self
            .store
            .find_terms(&asked)
            .into_iter()
            .filter(|e| spelling_of.contains_key(&key(&e.expression, &e.reading)) && !self.named(ctx, &e.dictionary))
            .collect();
        if entries.is_empty() {
            return words;
        }
        let expressions: IndexSet<&str> = entries.iter().map(|e| e.expression.as_str()).collect();
        let mut expressions: Vec<&str> = expressions.into_iter().collect();
        java_hash::order(&mut expressions);
        let meta = self.store.find_term_meta(&expressions);
        // Entries the store gave twice, alike in all (row and dictionary too), come once
        let mut arena: Arena = Arena::default();
        for e in entries {
            arena.entry(e).or_insert(None);
        }
        let all: Vec<usize> = (0..arena.len()).collect();
        let groups = self.group(ctx, &mut arena, &all, grouping);
        // Not one of another dictionary's entries alone (without grouping), which wouldn't be a spelling of the word
        let mut spellings: Vec<(usize, TermGroup)> = Vec::new();
        for group in &groups {
            let group_entries: Vec<&TermEntry> = group.iter().map(|&i| arena_entry(&arena, i)).collect();
            if !group_entries
                .iter()
                .any(|e| e.dictionary == *dictionary && word_of.contains_key(&(e.sequence, japanese::to_hiragana(&e.reading))))
            {
                continue;
            }
            let first = group_entries[0];
            let order = spelling_of.get_index_of(&key(&first.expression, &first.reading)).expect("a spelling");
            let word = &words[spelling_of[order]];
            let names: HashSet<&str> = group_entries.iter().map(|e| e.expression.as_str()).collect();
            let mut entries: Vec<TermEntry> = group_entries.iter().map(|&e| e.clone()).collect();
            sort_entries(&mut entries);
            let mut term_meta: Vec<TermMeta> = meta.iter().filter(|m| names.contains(m.expression.as_str())).cloned().collect();
            term_meta.sort_by_key(|m| m.priority);
            let mut term = TermGroup::new(first.expression.clone(), first.reading.clone(), word.source.clone(), word.inflections.clone(), entries, term_meta);
            term.deinflected = word.deinflected.clone();
            term.transformed = word.transformed.clone();
            spellings.push((order, term));
        }
        // In the order of their words, and of the spellings in the dictionary
        spellings.sort_by_key(|(order, _)| *order);
        words.extend(spellings.into_iter().map(|(_, t)| t));
        words
    }

    /// The matched `entries` in groups, one per result, as Yomitan's result grouping mode groups them.
    fn group(&self, ctx: &Ctx, arena: &mut Arena, entries: &[usize], grouping: &Grouping) -> Vec<Vec<usize>> {
        match grouping.mode.as_str() {
            "split" => entries.iter().map(|&i| vec![i]).collect(),
            "term" => {
                let mut by: IndexMap<&str, Vec<usize>> = IndexMap::new();
                for &i in entries {
                    by.entry(arena_entry(arena, i).expression.as_str()).or_default().push(i);
                }
                by.into_values().collect()
            }
            "merge" => {
                let related = self.related(arena, entries, grouping);
                let joined = self.joined_kana_readings(ctx, arena, related);
                self.joined_without_reading(ctx, arena, joined)
            }
            _ => {
                let groups = group_by_headword(arena, entries.iter().copied());
                let joined = self.joined_kana_readings(ctx, arena, groups);
                self.joined_without_reading(ctx, arena, joined)
            }
        }
    }

    /// `groups` with each group of one term and reading joined to a group with that term read the
    /// same in the other script ([folds_into]): Babylon's 寿司 read スシ, which Jitendex reads すし.
    fn joined_kana_readings(&self, ctx: &Ctx, arena: &Arena, groups: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let entry = |i: usize| arena_entry(arena, i);
        let kana = japanese::to_hiragana;
        // The groups by the terms they have, with the readings as hiragana
        let mut with_term: HashMap<(&str, String), Vec<usize>> = HashMap::new();
        for (g, group) in groups.iter().enumerate() {
            for &i in group {
                let e = entry(i);
                if !entry_without_reading(e) {
                    let list = with_term.entry((e.expression.as_str(), kana(&e.reading))).or_default();
                    if !list.contains(&g) {
                        list.push(g);
                    }
                }
            }
        }
        if !with_term.values().any(|l| l.len() > 1) {
            return groups;
        }
        let dictionary = self.spellings_dictionary(ctx);
        let mut joined = groups.clone();
        let mut gone: HashSet<usize> = HashSet::new();
        for (g, group) in groups.iter().enumerate() {
            let first = entry(group[0]);
            if entry_without_reading(first) || group.iter().any(|&i| entry(i).expression != first.expression || entry(i).reading != first.reading) {
                continue;
            }
            let listed_in = |list: &[usize], reading: &str| {
                list.iter().any(|&i| {
                    let e = entry(i);
                    dictionary.is_some_and(|d| e.dictionary == *d) && e.expression == first.expression && e.reading == reading
                })
            };
            let first_kana = kana(&first.reading);
            let targets = &with_term[&(first.expression.as_str(), first_kana.clone())];
            let target = targets.iter().filter(|&&t| t != g && !gone.contains(&t)).find_map(|&t| {
                let other = groups[t]
                    .iter()
                    .map(|&i| entry(i))
                    .find(|e| e.expression == first.expression && kana(&e.reading) == first_kana && e.reading != first.reading)?;
                folds_into(&first.reading, &other.reading, |r| listed_in(if r == first.reading { group } else { &groups[t] }, r)).then_some(t)
            });
            let Some(target) = target else { continue };
            // As Kotlin: the group as it was, not what joined it meanwhile
            joined[target].extend(group.iter().copied());
            gone.insert(g);
        }
        joined.into_iter().enumerate().filter(|(g, _)| !gone.contains(g)).map(|(_, j)| j).collect()
    }

    /// `headwords` without those that went into another of the same term ([folds_into]: 寿司 read スシ into すし); that one is primary if they were
    fn folded_kana_readings(&self, ctx: &Ctx, headwords: Vec<Headword>, entries: &[&TermEntry]) -> Vec<Headword> {
        if headwords.len() < 2 {
            return headwords;
        }
        // Each headword's, by index: the one it goes into
        let mut folded: Vec<Option<usize>> = vec![None; headwords.len()];
        for (k, h) in headwords.iter().enumerate() {
            folded[k] = headwords.iter().position(|o| {
                o.expression == h.expression
                    && o.reading != h.reading
                    && japanese::to_hiragana(&o.reading) == japanese::to_hiragana(&h.reading)
                    && folds_into(&h.reading, &o.reading, |r| {
                        let dictionary = self.spellings_dictionary(ctx);
                        entries
                            .iter()
                            .any(|e| dictionary.is_some_and(|d| e.dictionary == *d) && e.expression == h.expression && e.reading == r)
                    })
            });
        }
        if folded.iter().all(Option::is_none) {
            return headwords;
        }
        let primary: HashSet<Headword> = headwords
            .iter()
            .zip(&folded)
            .filter_map(|(h, f)| f.filter(|_| h.primary).map(|f| headwords[f].clone()))
            .collect();
        headwords
            .into_iter()
            .zip(folded)
            .filter_map(|(h, f)| match f {
                Some(_) => None,
                None if primary.contains(&h) => Some(Headword { primary: true, ..h }),
                None => Some(h),
            })
            .collect()
    }

    /// `groups` with each group of entries without a reading ([without_reading]: Bunpro's
    /// ざるを得ない) joined to the group with a reading for that term (Jitendex's ざるを得ない,
    /// ざるをえない), the word they're of. If several groups have the term with a reading, the one
    /// the entries' definitions give ([yomitan::reading_hints]: Babylon's 迫る says "Hira=せまる", not せる), else
    /// only if they're readings of one word ([one_word]: 以下, いか and いげ), the one the dictionary scores
    /// highest; not for different words (上: うえ, かみ, じょう), as which of them it is can't be told.
    fn joined_without_reading(&self, ctx: &Ctx, arena: &Arena, groups: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let entry = |i: usize| arena_entry(arena, i);
        let term = |group: &[usize]| -> Option<&str> {
            let t = entry(group[0]).expression.as_str();
            group.iter().all(|&i| entry_without_reading(entry(i)) && entry(i).expression == t).then_some(t)
        };
        if !groups.iter().any(|g| term(g).is_some()) {
            return groups;
        }
        // The groups with a reading by their terms
        let mut with_reading: HashMap<&str, Vec<usize>> = HashMap::new();
        for (g, group) in groups.iter().enumerate() {
            let terms: IndexSet<&str> = group.iter().map(|&i| entry(i)).filter(|e| !entry_without_reading(e)).map(|e| e.expression.as_str()).collect();
            for t in terms {
                with_reading.entry(t).or_default().push(g);
            }
        }
        let mut joined = groups.clone();
        let mut gone: HashSet<usize> = HashSet::new();
        for (g, group) in groups.iter().enumerate() {
            let Some(term) = term(group) else { continue };
            let Some(targets) = with_reading.get(term) else { continue };
            let target = if targets.len() == 1 {
                targets[0]
            } else {
                let readings: Vec<Vec<&TermEntry>> = targets
                    .iter()
                    .map(|&t| groups[t].iter().map(|&i| entry(i)).filter(|e| e.expression == term && !entry_without_reading(e)).collect())
                    .collect();
                let read = self.store.with_glossaries(group.iter().map(|&i| entry(i).clone()).collect());
                let hints: HashSet<String> = read.iter().flat_map(|e| yomitan::reading_hints(&e.glossary)).collect();
                let hinted: Vec<usize> = (0..readings.len()).filter(|&r| hints.contains(&japanese::to_hiragana(&readings[r][0].reading))).collect();
                if hinted.len() == 1 {
                    targets[hinted[0]]
                } else if !one_word(&readings, self.unnumbered(ctx)) {
                    continue;
                } else {
                    // The first of the highest scored, as Kotlin's maxBy
                    let score = |r: usize| readings[r].iter().map(|e| e.score).max().unwrap_or(i32::MIN);
                    let mut best = 0;
                    for r in 1..readings.len() {
                        if score(r) > score(best) {
                            best = r;
                        }
                    }
                    targets[best]
                }
            };
            joined[target].extend(group.iter().copied());
            gone.insert(g);
        }
        joined.into_iter().enumerate().filter(|(g, _)| !gone.contains(g)).map(|(_, j)| j).collect()
    }

    /// `headwords` without those without a reading ([without_reading]) whose term other headwords
    /// have with a reading: one, or readings of one word ([one_word]) in `entries`; the first of
    /// them is primary if they were.
    fn with_readings(&self, ctx: &Ctx, headwords: Vec<Headword>, entries: &[&TermEntry]) -> Vec<Headword> {
        let reading_less = |h: &Headword| without_reading(&h.expression, &h.reading);
        if !headwords.iter().any(reading_less) {
            return headwords;
        }
        let mut by_term: IndexMap<&str, Vec<&Headword>> = IndexMap::new();
        for h in headwords.iter().filter(|h| !reading_less(h)) {
            by_term.entry(&h.expression).or_default().push(h);
        }
        let with_reading: HashMap<&str, &Headword> = by_term
            .iter()
            .filter(|(_, same)| {
                same.len() == 1 || {
                    let readings: Vec<Vec<&TermEntry>> = same
                        .iter()
                        .map(|h| entries.iter().copied().filter(|e| e.expression == h.expression && e.reading == h.reading).collect())
                        .collect();
                    one_word(&readings, self.unnumbered(ctx))
                }
            })
            .map(|(t, same)| (*t, same[0]))
            .collect();
        let primary: HashSet<Headword> = headwords
            .iter()
            .filter(|h| reading_less(h) && h.primary)
            .filter_map(|h| with_reading.get(h.expression.as_str()).map(|&w| w.clone()))
            .collect();
        let keep: Vec<bool> = headwords.iter().map(|h| !reading_less(h) || !with_reading.contains_key(h.expression.as_str())).collect();
        headwords
            .into_iter()
            .zip(keep)
            .filter_map(|(h, keep)| {
                if !keep {
                    None
                } else if !reading_less(&h) && primary.contains(&h) {
                    Some(Headword { primary: true, ..h })
                } else {
                    Some(h)
                }
            })
            .collect()
    }

    /// Yomitan's "Group related terms" (translator.js, _getRelatedDictionaryEntries): the main
    /// dictionary's entries grouped by sequence number, with its other entries of that sequence
    /// (other spellings and readings); entries of other dictionaries join a group with the same
    /// headword (term and reading), and the secondary dictionaries are searched for its headwords
    /// too. What's left is grouped by term and reading.
    fn related(&self, arena: &mut Arena, entries: &[usize], grouping: &Grouping) -> Vec<Vec<usize>> {
        let mut by_sequence: IndexMap<i64, Vec<usize>> = IndexMap::new();
        let mut ungrouped: IndexSet<usize> = IndexSet::new();
        for &i in entries {
            let e = arena_entry(arena, i);
            if e.dictionary == grouping.main_dictionary && e.sequence >= 0 {
                by_sequence.entry(e.sequence).or_default().push(i);
            } else {
                ungrouped.insert(i);
            }
        }
        if by_sequence.is_empty() {
            return group_by_headword(arena, ungrouped.into_iter());
        }
        let sequences: Vec<i64> = by_sequence.keys().copied().collect();
        for entry in self.store.find_terms_by_sequence(&grouping.main_dictionary, &sequences) {
            let sequence = entry.sequence;
            if !by_sequence.contains_key(&sequence) {
                continue;
            }
            let i = match arena.get_index_of(&entry) {
                Some(i) => i,
                None => arena.insert_full(entry, None).0,
            };
            let group = by_sequence.get_mut(&sequence).expect("a group");
            if !group.contains(&i) {
                group.push(i);
            }
            ungrouped.shift_remove(&i);
        }
        // The groups by headword (Yomitan compares readings as hiragana)
        let key = |e: &TermEntry| (e.expression.clone(), japanese::to_hiragana(&e.reading));
        let mut targets: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (g, group) in by_sequence.values().enumerate() {
            for &i in group {
                let list = targets.entry(key(arena_entry(arena, i))).or_default();
                if !list.contains(&g) {
                    list.push(g);
                }
            }
        }
        let join = |i: usize, arena: &Arena, by_sequence: &mut IndexMap<i64, Vec<usize>>| -> bool {
            let Some(groups) = targets.get(&key(arena_entry(arena, i))) else { return false };
            for &g in groups {
                let group = &mut by_sequence[g];
                if !group.contains(&i) {
                    group.push(i);
                }
            }
            true
        };
        ungrouped.retain(|&i| !join(i, arena, &mut by_sequence));
        if !grouping.secondary.is_empty() {
            let terms: IndexSet<&str> = targets.keys().map(|(t, _)| t.as_str()).collect();
            let terms: Vec<&str> = terms.into_iter().collect();
            for entry in self.store.find_terms(&terms) {
                if !grouping.secondary.contains(&entry.dictionary) {
                    continue;
                }
                let i = match arena.get_index_of(&entry) {
                Some(i) => i,
                None => arena.insert_full(entry, None).0,
            };
                if join(i, arena, &mut by_sequence) {
                    ungrouped.shift_remove(&i);
                }
            }
        }
        let mut out: Vec<Vec<usize>> = by_sequence.into_values().collect();
        out.extend(group_by_headword(arena, ungrouped.into_iter()));
        out
    }
}

/// `entries` grouped by term and reading, in the order they come
fn group_by_headword(arena: &Arena, entries: impl Iterator<Item = usize>) -> Vec<Vec<usize>> {
    let mut by: IndexMap<(&str, &str), Vec<usize>> = IndexMap::new();
    for i in entries {
        let e = arena_entry(arena, i);
        by.entry((&e.expression, &e.reading)).or_default().push(i);
    }
    by.into_values().collect()
}

/// How well a result found by meaning fits, `best` being its best fitting entry's fit: better
/// for every other dictionary that defines it about as well (食べる, "to eat" in three of them),
/// as much as a word less in its gloss each, up to MOST_AGREEING. 0 for other results.
fn agreed(group: &[usize], arena: &Arena, candidates: &[Candidate], best: i32) -> i32 {
    if best <= 0 {
        return 0;
    }
    let fit = lenient(best);
    let mut agreeing: Vec<&str> = Vec::new();
    for &i in group {
        let (e, c) = arena.get_index(i).expect("an entry");
        if let Some(c) = c {
            let c = &candidates[*c];
            if c.fit > 0 && lenient(c.fit) <= fit + AGREEING_FIT && !agreeing.contains(&e.dictionary.as_str()) {
                agreeing.push(&e.dictionary);
            }
        }
    }
    fit - (agreeing.len() as i32 - 1).min(MOST_AGREEING) * AGREEING_WORTH
}

/// Whether a headword read `reading` goes into one of the same term read `other`, the same
/// kana in the other script (スシ, すし): unless the spellings dictionary lists it (`listed`), if
/// it lists the other, else if the other is hiragana. Jitendex's readings stay apart (煙草's
/// たばこ and タバコ); another dictionary's that Jitendex doesn't have join them (Babylon's 寿司
/// read スシ joins すし).
fn folds_into(reading: &str, other: &str, listed: impl Fn(&str) -> bool) -> bool {
    reading != other
        && japanese::to_hiragana(reading) == japanese::to_hiragana(other)
        && !listed(reading)
        && (listed(other) || other == japanese::to_hiragana(other))
}

/// Whether `readings` (each the entries of a reading of one term) are one word: one dictionary
/// has them all in an entry of one sequence, unless it numbers all its entries alike (`unnumbered`).
fn one_word(readings: &[Vec<&TermEntry>], unnumbered: &HashSet<String>) -> bool {
    let words = |entries: &[&TermEntry]| -> HashSet<(String, i64)> {
        entries
            .iter()
            .filter(|e| e.sequence >= 0 && !unnumbered.contains(&e.dictionary))
            .map(|e| (e.dictionary.clone(), e.sequence))
            .collect()
    };
    let Some(first) = readings.first() else { return false };
    let mut common = words(first);
    for entries in &readings[1..] {
        let other = words(entries);
        common.retain(|w| other.contains(w));
    }
    !common.is_empty()
}

/// [yomitan::forms] of `glossary`, which it is itself (`rest`) when it can't have forms of other
/// words: those are arrays among its items, so a "[" after its "[" or a ",". Most glossaries
/// have none, and are long: they're told apart without a scan of their JSON, nor a copy.
fn split_forms(glossary: String) -> Forms {
    let bytes = glossary.as_bytes();
    let may_have = glossary.match_indices('[').any(|(at, _)| {
        bytes[..at].iter().rev().find(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r')).is_some_and(|&b| b == b'[' || b == b',')
    });
    if !may_have {
        return Forms {
            rest: Some(glossary),
            forms: Vec::new(),
        };
    }
    yomitan::forms(&glossary)
}

/// A fit with a gloss of one word as good as one of two: "eat" as "to eat"
fn lenient(fit: i32) -> i32 {
    (fit & !0xff) | (((fit >> 4) & 0xf).max(2) << 4) | (fit & 0xf)
}

/// The term's place by the sorting ([FrequencySort::order]), as Yomitan computes it for one
/// frequency dictionary: its lowest value for ranks, its highest (negated) for occurrence
/// counts; or the lists' average rank; `written`: by its spelling's values only, not its ranks
/// in kana. Without a value, after all others. 0 for every term when there's no sorting.
fn frequency_order(term: &TermGroup, sort: Option<&FrequencySort>, written: bool) -> i64 {
    let Some(sort) = sort else { return 0 };
    sort.order(&term.meta, Some(&term.reading), written).unwrap_or(if sort.ascending { i64::MAX } else { 0 })
}

/// How many frequency lists have `term` by its reading, in its spelling, not only in kana
fn lists_with(term: &TermGroup) -> usize {
    let lists: HashSet<&str> = term
        .meta
        .iter()
        .filter(|m| FrequencySort::value(m, Some(&term.reading), true).is_some())
        .map(|m| m.dictionary.as_str())
        .collect();
    lists.len()
}

/// What the word `term` that a dictionary says `text` is a form of must be: what the
/// deinflector takes `text` back to it as, so that only that word fits, not every word read the
/// same (Wiktionary's して is a form of する, not of 刷る, a godan verb). Any word if the rules
/// don't take `text` back to `term` (国 for 國), as Yomitan lets any word fit.
fn form_conditions(text: &str, term: &str) -> u32 {
    let mut conditions = 0;
    for d in deinflector::deinflect(text) {
        if d.text != term {
            continue;
        }
        if d.conditions == 0 {
            return 0;
        }
        conditions |= d.conditions;
    }
    conditions
}

#[cfg(test)]
#[path = "translator_tests.rs"]
mod tests;
