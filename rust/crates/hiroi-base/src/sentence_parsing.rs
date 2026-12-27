//! Port of the Kotlin core's `SentenceParsing.kt`.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::org_json::{opt_bool, opt_int, opt_string};

/// Yomitan's: how far around the word a sentence is looked for
pub const DEFAULT_EXTENT: i32 = 200;

/// Yomitan's modes of what ends a sentence
pub const MODES: [&str; 4] = ["custom", "custom-no-newlines", "newlines", "none"];

/// Yomitan's default termination characters: quote pairs, left out, then the characters that end a sentence, part of it
pub static DEFAULT_CHARACTERS: LazyLock<Vec<Terminator>> = LazyLock::new(|| {
    [('「', '」'), ('『', '』'), ('"', '"'), ('\'', '\'')]
        .into_iter()
        .map(|(open, close)| Terminator::quote(open, close))
        .chain(".!?．。！？…︒︕︖︙".chars().map(Terminator::new))
        .collect()
});

/// How the sentence around a word is cut out of its text, as Yomitan's "Sentence parsing"
/// options: `scan_extent` characters are looked at either way, and `mode` says what ends it
/// ([MODES]): the `characters` and line breaks ("custom", the default), the characters only
/// ("custom-no-newlines"), line breaks only ("newlines") or nothing ("none").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentenceParsing {
    pub scan_extent: i32,
    pub mode: String,
    pub characters: Vec<Terminator>,
}

impl Default for SentenceParsing {
    fn default() -> Self {
        SentenceParsing { scan_extent: DEFAULT_EXTENT, mode: "custom".to_string(), characters: DEFAULT_CHARACTERS.clone() }
    }
}

/// A character that ends a sentence (`character2` None), or a pair of quote marks
/// (`character1` opens, `character2` closes), as Yomitan's termination characters.
/// `include_at_start`: the sentence after it starts with it (for a quote, with its opening
/// mark); `include_at_end`: the sentence before it ends with it (with its closing mark).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Terminator {
    pub character1: char,
    pub character2: Option<char>,
    pub include_at_start: bool,
    pub include_at_end: bool,
    pub enabled: bool,
}

impl Terminator {
    /// A character that ends a sentence, part of the sentence before it (Kotlin's defaults)
    pub fn new(character: char) -> Self {
        Terminator { character1: character, character2: None, include_at_start: false, include_at_end: true, enabled: true }
    }

    /// A pair of quote marks, left out of the sentences (Kotlin's defaults)
    pub fn quote(open: char, close: char) -> Self {
        Terminator { character1: open, character2: Some(close), include_at_start: false, include_at_end: false, enabled: true }
    }

    pub fn with_includes(self, at_start: bool, at_end: bool) -> Self {
        Terminator { include_at_start: at_start, include_at_end: at_end, ..self }
    }

    pub fn with_enabled(self, enabled: bool) -> Self {
        Terminator { enabled, ..self }
    }

    pub fn is_quote(&self) -> bool {
        self.character2.is_some()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "character1": self.character1.to_string(),
            "character2": self.character2.map_or(Value::Null, |c| Value::String(c.to_string())),
            "includeCharacterAtStart": self.include_at_start,
            "includeCharacterAtEnd": self.include_at_end,
        })
    }

    /// Yomitan's JSON for one, as its settings have it; None if it isn't one
    pub fn from_json(o: &Value) -> Option<Terminator> {
        let first = single(&opt_string(o, "character1"))?;
        let second = if o.get("character2").is_none_or(Value::is_null) {
            None
        } else {
            Some(single(&opt_string(o, "character2"))?)
        };
        Some(Terminator {
            character1: first,
            character2: second,
            include_at_start: opt_bool(o, "includeCharacterAtStart", false),
            include_at_end: opt_bool(o, "includeCharacterAtEnd", second.is_none()),
            enabled: opt_bool(o, "enabled", true),
        })
    }
}

/// Kotlin's `singleOrNull()` of a string
fn single(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

impl SentenceParsing {
    pub fn new(scan_extent: i32, mode: impl Into<String>, characters: Vec<Terminator>) -> Self {
        SentenceParsing { scan_extent, mode: mode.into(), characters }
    }

    /// The sentence around `word_start`..`word_end` (char indices) in `text`, as Yomitan's
    /// extractSentence cuts it: from the word, outwards, until a line break or an ending character
    /// (taken along if it's included at that end, with any more after it that are too), or a quote
    /// mark it doesn't open and close itself (left out unless included). A quote inside it is
    /// passed over whole, its 。 and all: in 「行くぞ！」と叫んだ, 叫んだ's sentence is all of it,
    /// 行く's 行くぞ！. Spaces at its ends are left out.
    ///
    /// Quotes in quotes are passed over innermost first. (Yomitan takes the outer quote off its
    /// stack at the inner one's end, so in 「あ『い』う」。え the sentence of あ runs on past 。.)
    pub fn sentence(&self, text: &str, word_start: usize, word_end: usize) -> (usize, usize) {
        let text: Vec<char> = text.chars().collect();
        let extent = self.scan_extent.max(0) as usize;
        let from = word_start.saturating_sub(extent);
        let to = text.len().min((word_end + 2 * extent).saturating_sub(word_start - from));
        let at_newlines = self.mode == "custom" || self.mode == "newlines";
        let custom = self.mode == "custom" || self.mode == "custom-no-newlines";
        let mut enders: HashMap<char, &Terminator> = HashMap::new();
        let mut openings: HashMap<char, &Terminator> = HashMap::new();
        let mut closings: HashMap<char, &Terminator> = HashMap::new();
        if custom {
            // associateBy: the last one for a character wins
            for t in self.characters.iter().filter(|t| t.enabled) {
                match t.character2 {
                    None => {
                        enders.insert(t.character1, t);
                    }
                    Some(close) => {
                        openings.insert(t.character1, t);
                        closings.insert(close, t);
                    }
                }
            }
        }

        // The quotes being passed over, innermost first: the mark each ends at, in the direction of the scan
        let mut quotes: VecDeque<char> = VecDeque::new();
        let mut start = word_start;
        while start > from {
            let c = text[start - 1];
            if c == '\n' && at_newlines {
                break;
            }
            if quotes.is_empty() && enders.contains_key(&c) {
                // It and the enders before it, while each starts the sentence after it
                while start > from && enders.get(&text[start - 1]).is_some_and(|e| e.include_at_start) {
                    start -= 1;
                }
                break;
            }
            if openings.contains_key(&c) {
                if quotes.is_empty() {
                    while start > from && openings.get(&text[start - 1]).is_some_and(|o| o.include_at_start) {
                        start -= 1;
                    }
                    break;
                }
                if quotes.front() == Some(&c) {
                    quotes.pop_front();
                    start -= 1;
                    continue;
                }
            }
            if let Some(closing) = closings.get(&c) {
                quotes.push_front(closing.character1);
            }
            start -= 1;
        }
        quotes.clear();
        let mut end = word_end;
        while end < to {
            let c = text[end];
            if c == '\n' && at_newlines {
                break;
            }
            if quotes.is_empty() && enders.contains_key(&c) {
                while end < to && enders.get(&text[end]).is_some_and(|e| e.include_at_end) {
                    end += 1;
                }
                break;
            }
            if closings.contains_key(&c) {
                if quotes.is_empty() {
                    while end < to && closings.get(&text[end]).is_some_and(|c| c.include_at_end) {
                        end += 1;
                    }
                    break;
                }
                if quotes.front() == Some(&c) {
                    quotes.pop_front();
                    end += 1;
                    continue;
                }
            }
            if let Some(opening) = openings.get(&c) {
                quotes.push_front(opening.character2.unwrap());
            }
            end += 1;
        }
        while start < word_start && text[start].is_whitespace() {
            start += 1;
        }
        while end > word_end && text[end - 1].is_whitespace() {
            end -= 1;
        }
        (start, end)
    }

    /// As Yomitan's settings have it (sentenceParsing), so its settings files can be read
    pub fn to_json(&self) -> Value {
        json!({
            "scanExtent": self.scan_extent,
            "terminationCharacterMode": self.mode,
            "terminationCharacters": self.characters.iter().map(Terminator::to_json).collect::<Vec<_>>(),
        })
    }

    /// Yomitan's JSON (sentenceParsing); what it lacks or has wrong is the default
    pub fn from_json(o: Option<&Value>) -> SentenceParsing {
        let Some(o) = o.filter(|o| o.is_object()) else {
            return SentenceParsing::default();
        };
        let characters = o
            .get("terminationCharacters")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter(|v| v.is_object()).filter_map(Terminator::from_json).collect());
        let mode = opt_string(o, "terminationCharacterMode");
        SentenceParsing {
            scan_extent: opt_int(o, "scanExtent", DEFAULT_EXTENT as i64).clamp(0, i32::MAX as i64) as i32,
            mode: if MODES.contains(&mode.as_str()) { mode } else { "custom".to_string() },
            characters: characters.unwrap_or_else(|| DEFAULT_CHARACTERS.clone()),
        }
    }

    /// [SentenceParsing::from_json] of JSON text; the default if it isn't JSON
    pub fn from_json_str(json: Option<&str>) -> SentenceParsing {
        let value = json.and_then(|s| serde_json::from_str::<Value>(s).ok());
        SentenceParsing::from_json(value.as_ref())
    }
}

#[cfg(test)]
#[path = "sentence_parsing_tests.rs"]
mod tests;
