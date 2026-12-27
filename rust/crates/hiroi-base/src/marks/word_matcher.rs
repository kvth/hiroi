//! Port of the Kotlin core's `marks/WordMatcher.kt`.
//!
//! Kotlin's `object NoteWords` (in the same file) is the submodule [note_words]. Positions are
//! char indices.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use indexmap::IndexSet;

use crate::japanese::{deinflector, japanese};

/// Words of Anki notes, as AnkiMark (ankimark/japanese.js) finds and matches them.
pub mod note_words {
    use std::sync::LazyLock;

    use regex::{Captures, Regex};

    use crate::japanese::japanese;

    // Java's \s is ASCII whitespace
    static SOUND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[sound:[^\]]*\]").unwrap());
    static CLOZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{c[0-9]+::(.*?)(?:::.*?)?\}\}").unwrap());
    static RUBY_TEXT_OPEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<(rt|rp)\b[^>]*>").unwrap());
    static RT_CLOSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)</rt>").unwrap());
    static RP_CLOSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)</rp>").unwrap());
    static BREAK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<br[ \t\n\x0B\f\r]*/?>|</(div|p|li|tr|h[0-9])>").unwrap());
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
    static ENTITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)&(#x[0-9a-f]+|#[0-9]+|[a-z]+);").unwrap());
    static FURIGANA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[ ]?([^ \t\n\x0B\f\r\[\]]*)\[[\x{3040}-\x{30FF}・ー]*\]").unwrap());
    static OPTIONAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[（(][^）)]*[）)]").unwrap());
    static WAVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[〜～~]").unwrap());
    static SEPARATORS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[ \t\n\x0B\f\r、,，;；/／|｜。]+").unwrap());

    fn entity(name: &str) -> Option<&'static str> {
        Some(match name {
            "nbsp" => " ",
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            _ => return None,
        })
    }

    fn decode_entities(s: &str) -> String {
        ENTITY
            .replace_all(s, |m: &Captures| {
                let e = &m[1];
                if let Some(number) = e.strip_prefix('#') {
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => number.parse::<u32>().ok(),
                    };
                    // Java makes a lone surrogate of U+D800–U+DFFF, which Rust can't: those stay as written
                    code.and_then(char::from_u32).map_or_else(|| m[0].to_string(), |c| c.to_string())
                } else {
                    entity(&e.to_lowercase()).map_or_else(|| m[0].to_string(), str::to_string)
                }
            })
            .into_owned()
    }

    /// `<(rt|rp)\b[^>]*>[\s\S]*?</\1>` (case-insensitive) replaced with nothing: the regex crate
    /// has no backreferences, so the closing tag is looked for by hand.
    fn without_ruby_text(s: &str) -> String {
        let mut out = String::new();
        let mut copied = 0;
        let mut from = 0;
        while let Some(open) = RUBY_TEXT_OPEN.captures_at(s, from) {
            let whole = open.get(0).unwrap();
            let close = if open[1].eq_ignore_ascii_case("rt") { &RT_CLOSE } else { &RP_CLOSE };
            match close.find_at(s, whole.end()) {
                Some(end) => {
                    out.push_str(&s[copied..whole.start()]);
                    copied = end.end();
                    from = end.end();
                }
                None => {
                    // No match starting here: the next position
                    from = whole.start() + s[whole.start()..].chars().next().map_or(1, char::len_utf8);
                }
            }
            if from > s.len() {
                break;
            }
        }
        out.push_str(&s[copied..]);
        out
    }

    /// An Anki field value (HTML, furigana, cloze, ...) as a list of plain Japanese words.
    pub fn extract_words(html: &str) -> Vec<String> {
        let s = SOUND.replace_all(html, " ");
        let s = CLOZE.replace_all(&s, "${1}");
        let s = without_ruby_text(&s);
        let s = BREAK.replace_all(&s, "\n");
        let s = TAG.replace_all(&s, "");
        let s = decode_entities(&s);
        // Anki furigana syntax: " 日本[にほん] 語[ご]" -> "日本語"
        let s = FURIGANA.replace_all(&s, "${1}");
        // Optional parts like 勉強（する） or 〜的
        let s = OPTIONAL.replace_all(&s, " ");
        let s = WAVE.replace_all(&s, "");
        SEPARATORS
            .split(&s)
            .map(|w| w.trim_start_matches(|c| !japanese::is_japanese(c)).trim_end_matches(|c| !japanese::is_japanese(c)))
            .filter(|w| !w.is_empty() && w.chars().count() <= 20 && w.chars().all(japanese::is_japanese))
            .map(str::to_string)
            .collect()
    }
}

/// How [WordMatcher] matches
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Options {
    pub kana_min_len: usize,
    pub conjugations: bool,
    pub kana_variants: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { kana_min_len: 2, conjugations: true, kana_variants: true }
    }
}

/// `word` is the note's spelling; `variant`: found in the other kana (ごみ for ゴミ). `start`
/// and `end` are char indices.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Match<T> {
    pub start: usize,
    pub end: usize,
    pub word: String,
    pub entry: T,
    pub inflected: bool,
    pub variant: bool,
}

/// Longest inflected tail a match may carry past its stem (食べさせられなかった).
const MAX_INFLECTION: usize = 10;

static DICTIONARY_FORMS: LazyLock<u32> = LazyLock::new(|| deinflector::transformer().dictionary_form_flags());

/// Finds the words of `entries` in text: the longest known word at each position, as written or
/// (with [Options::conjugations]) inflected, with Yomitan's deinflection rules. A port of
/// AnkiMark's Matcher; the value of each entry comes back as [Match::entry].
pub struct WordMatcher<T> {
    options: Options,
    exact: HashMap<String, T>,
    /// other-kana spelling -> word as in the notes
    variant_of: HashMap<String, String>,
    stems: HashSet<String>,
    stem_prefixes: HashSet<String>,
    deinflected: Mutex<HashMap<String, Vec<String>>>,
}

impl<T: Clone> WordMatcher<T> {
    /// A matcher of `entries` (word, value), in their order, with the default [Options]
    pub fn new<S: Into<String>>(entries: impl IntoIterator<Item = (S, T)>) -> Self {
        Self::with_options(entries, Options::default())
    }

    pub fn with_options<S: Into<String>>(entries: impl IntoIterator<Item = (S, T)>, options: Options) -> Self {
        let mut matcher = WordMatcher {
            options,
            exact: HashMap::new(),
            variant_of: HashMap::new(),
            stems: HashSet::new(),
            stem_prefixes: HashSet::new(),
            deinflected: Mutex::new(HashMap::new()),
        };
        let mut kana_words = Vec::new();
        for (word, entry) in entries {
            let word: String = word.into();
            let kana = japanese::is_kana_only(&word);
            if kana && word.chars().count() < options.kana_min_len {
                continue;
            }
            matcher.add(word.clone(), entry);
            if kana {
                kana_words.push(word);
            }
        }
        // ゴミ also matches ごみ and the other way round, unless a note has that spelling itself.
        if options.kana_variants {
            for word in kana_words {
                for v in [japanese::to_hiragana(&word), japanese::to_katakana(&word)] {
                    if matcher.exact.contains_key(&v) {
                        continue;
                    }
                    let entry = matcher.exact[&word].clone();
                    matcher.add(v.clone(), entry);
                    matcher.variant_of.insert(v, word.clone());
                }
            }
        }
        matcher
    }

    pub fn size(&self) -> usize {
        self.exact.len() - self.variant_of.len()
    }

    fn add(&mut self, word: String, entry: T) {
        let stem: Vec<char> = word_stem(&word).chars().collect();
        for i in 1..=stem.len() {
            self.stem_prefixes.insert(stem[..i].iter().collect());
        }
        self.stems.insert(stem.iter().collect());
        self.exact.insert(word, entry);
    }

    fn result(&self, start: usize, end: usize, word: &str, inflected: bool) -> Match<T> {
        let original = self.variant_of.get(word);
        Match {
            start,
            end,
            word: original.cloned().unwrap_or_else(|| word.to_string()),
            entry: self.exact[word].clone(),
            inflected,
            variant: original.is_some(),
        }
    }

    /// The longest known word starting at `i` (a char index), or None.
    pub fn match_at(&self, text: &str, i: usize) -> Option<Match<T>> {
        let chars: Vec<char> = text.chars().collect();
        self.match_at_chars(&chars, i)
    }

    /// [WordMatcher::match_at] of text already split into chars
    pub fn match_at_chars(&self, text: &[char], i: usize) -> Option<Match<T>> {
        let mut longest_stem = 0;
        let mut prefix = String::new();
        for j in i + 1..=text.len() {
            prefix.push(text[j - 1]);
            if !self.stem_prefixes.contains(&prefix) {
                break;
            }
            if self.stems.contains(&prefix) {
                longest_stem = j - i;
            }
        }
        if longest_stem == 0 {
            return None;
        }
        // Inflection endings are hiragana: a match can only run on through them.
        let mut end = i + longest_stem;
        let limit = text.len().min(end + MAX_INFLECTION);
        while end < limit && matches!(text[end], 'ぁ'..='ゟ') {
            end += 1;
        }
        for j in (i + 1..=end).rev() {
            let candidate: String = text[i..j].iter().collect();
            if self.exact.contains_key(&candidate) {
                return Some(self.result(i, j, &candidate, false));
            }
            if self.options.conjugations && j - i > longest_stem {
                let word = self.deinflect(&candidate).into_iter().find(|w| self.exact.contains_key(w) && inflects(w));
                if let Some(word) = word {
                    return Some(self.result(i, j, &word, true));
                }
            }
        }
        None
    }

    /// Non-overlapping matches, longest first, scanning left to right.
    pub fn find(&self, text: &str) -> Vec<Match<T>> {
        let mut matches = Vec::new();
        if self.exact.is_empty() {
            return matches;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let m = if japanese::is_japanese(chars[i]) { self.match_at_chars(&chars, i) } else { None };
            match m {
                Some(m) => {
                    i = m.end;
                    matches.push(m);
                }
                None => i += 1,
            }
        }
        matches
    }

    /// Every dictionary form `text` could be an inflection of (not `text` itself).
    fn deinflect(&self, text: &str) -> Vec<String> {
        let mut cache = self.deinflected.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = cache.get(text) {
            return found.clone();
        }
        if cache.len() > 20000 {
            cache.clear();
        }
        let forms: Vec<String> = deinflector::deinflect(text)
            .into_iter()
            .filter(|d| d.conditions & (*DICTIONARY_FORMS | deinflector::CLASSICAL_SU) != 0)
            .map(|d| d.text)
            .collect::<IndexSet<String>>()
            .into_iter()
            .filter(|t| t != text)
            .collect();
        cache.insert(text.to_string(), forms.clone());
        forms
    }
}

/// Inflection only changes a word's hiragana tail, so a match always starts with the word's
/// stem: 食べる -> 食, 勉強する -> 勉強, 高い -> 高. All-kana words keep all but their last two characters.
pub fn word_stem(word: &str) -> String {
    let trimmed = word.trim_end_matches(|c| matches!(c, 'ぁ'..='ゟ'));
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let n = word.chars().count();
    word.chars().take(1.max(n.saturating_sub(2))).collect()
}

/// Short kana words are mostly nouns and particles (いつ, くつ), so only the common kana verbs
/// (ある, いる, なる, する, いう, ...) are matched inflected.
fn inflects(word: &str) -> bool {
    !(japanese::is_kana_only(word) && word.chars().count() <= 2 && !(word.ends_with('る') || word.ends_with('う')))
}

#[cfg(test)]
#[path = "word_matcher_tests.rs"]
mod tests;
