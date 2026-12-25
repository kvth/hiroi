//! Port of the Kotlin core's `KanjiCards.kt`.
//!
//! What a word's kanji cards have, in the results (the Kanji ▸ tag) and on Anki cards ({kanji-glossary}).

use std::collections::HashSet;
use std::sync::LazyLock;

use indexmap::{IndexMap, IndexSet};
use regex::Regex;
use serde_json::Value;

use crate::org_json::kotlin_double;
use crate::dictionary::translator::TermGroup;
use crate::dictionary::yomitan::KanjiEntry;
use crate::japanese::japanese;
use crate::japanese::kanji_parts::KanjiParts;

/// How many kanji built with a kanji its card shows before the others are folded
pub const USED_IN: usize = 24;

/// The label of the notes that say what a kanji is built from (JPDB's "漢字分解:"), which its
/// parts say too, or that it's a part of its own (子, which JPDB splits into its strokes 乛 亅 一)
pub const PARTS_NOTE: &str = "漢字分解";

pub const ON: &str = "on";
pub const KUN: &str = "kun";

/// Readings a kanji has in words, as JPDB lists them (そん(68%) そこ(29%) ぞん(1%)…), on and kun alike
pub const USAGE: &str = "usage";

/// How many readings only words have [Combined::in_words] shows, if no dictionary says how often they're used
const IN_WORDS: usize = 5;

/// The kanji of `term`'s word that get a card, in its order: those a kanji dictionary has, and
/// the others whose `parts` are known, which get a card with just those.
pub fn characters(term: &TermGroup, parts: Option<&KanjiParts>) -> Vec<String> {
    let in_dictionaries: HashSet<&str> = term.kanji.iter().map(|k| k.character.as_str()).collect();
    let distinct: IndexSet<String> = term
        .expression
        .chars()
        .filter(|&c| japanese::is_kanji(c))
        .map(String::from)
        .collect();
    distinct
        .into_iter()
        .filter(|k| in_dictionaries.contains(k.as_str()) || parts.is_some_and(|p| p.has(k)))
        .collect()
}

/// What a kanji dictionary's stats say that's worth a glance, as text: strokes, grade, JLPT level, frequency, Kanken level
pub fn numbers(kanji: &KanjiEntry) -> Vec<String> {
    stats(kanji).into_iter().map(|(_, text)| text).collect()
}

/// [numbers] with the stat each is ("strokes", "grade"…), so that two dictionaries' same one is seen to be
pub fn stats(kanji: &KanjiEntry) -> Vec<(String, String)> {
    let Ok(stats @ Value::Object(_)) = serde_json::from_str::<Value>(&kanji.stats) else {
        return Vec::new();
    };
    [
        ("strokes", "%s strokes"),
        ("grade", "grade %s"),
        ("jlpt", "old JLPT %s"),
        ("freq", "frequency %s"),
        ("漢字検定", "Kanken %s"),
    ]
    .into_iter()
    .filter_map(|(key, format)| {
        let value = crate::org_json::opt_string(&stats, key);
        (!value.is_empty()).then(|| (key.to_string(), format.replace("%s", &value)))
    })
    .collect()
}

/// A reading of a kanji as a dictionary writes it (`text`): [ON], [KUN], or [USAGE] with its
/// `share` of the words in percent. [Reading::key] makes it the same reading as another dictionary's:
/// in hiragana, without the dashes of prefixes and suffixes, and a kun reading without its
/// okurigana (そこ.なう → そこ).
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub text: String,
    pub kind: &'static str,
    pub share: Option<f64>,
}

impl Reading {
    pub fn new(text: impl Into<String>, kind: &'static str, share: Option<f64>) -> Self {
        Reading {
            text: text.into(),
            kind,
            share,
        }
    }

    pub fn key(&self) -> String {
        let hiragana = japanese::to_hiragana(self.text.trim_matches('-'));
        match hiragana.split_once('.') {
            Some((before, _)) => before.to_string(),
            None => hiragana,
        }
    }

    /// `share` as it's shown: "68%"
    pub fn share_text(&self) -> Option<String> {
        self.share.map(share_text)
    }
}

fn share_text(share: f64) -> String {
    if share % 1.0 == 0.0 {
        format!("{}%", share as i64)
    } else {
        format!("{}%", kotlin_double(share))
    }
}

/// What one kanji dictionary says of a kanji, sorted out: its `meanings`; the `words` written
/// with it, which some list in place of meanings (JPDB Kanji); its `readings`; its `stats`; and
/// its labelled `notes` ("漢字分解" to "扌 員").
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub dictionary: String,
    pub meanings: Vec<String>,
    pub words: Vec<String>,
    pub readings: Vec<Reading>,
    pub stats: Vec<(String, String)>,
    pub notes: Vec<(String, String)>,
}

static SHARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?)\(([0-9]+(?:\.[0-9]+)?)%\)$").unwrap());

pub fn info(kanji: &KanjiEntry) -> Info {
    let mut meanings = Vec::new();
    let mut words = Vec::new();
    let mut notes = Vec::new();
    // A label ("漢字分解:") names the item after it
    let mut label: Option<String> = None;
    for item in kanji.meanings.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
        if let Some(named) = label.take() {
            notes.push((named, item.to_string()));
        } else if let Some(name) = item.strip_suffix(':').or_else(|| item.strip_suffix('：')) {
            label = Some(name.trim().to_string());
        } else if is_word(item, &kanji.character) {
            words.push(item.to_string());
        } else {
            meanings.push(item.to_string());
        }
    }
    if let Some(named) = label {
        notes.push((named, String::new()));
    }
    let mut readings = readings(&kanji.onyomi, ON);
    readings.extend(self::readings(&kanji.kunyomi, KUN));
    Info {
        dictionary: kanji.dictionary.clone(),
        meanings,
        words,
        readings,
        stats: stats(kanji),
        notes,
    }
}

/// A word written with `character` (損ねる), not a meaning: short, and kanji and kana only
fn is_word(item: &str, character: &str) -> bool {
    item.contains(character)
        && item.encode_utf16().count() <= 12
        && item
            .chars()
            .all(|c| japanese::is_kanji(c) || matches!(c, '぀'..='ヿ') || "々〆ヶ".contains(c))
}

/// Java's `\s`
fn is_java_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// The readings of a dictionary's on or kun field; if some have their share of words (そん(68%)), all are readings in words
fn readings(field: &str, kind: &'static str) -> Vec<Reading> {
    let tokens: Vec<&str> = field.split(is_java_space).filter(|t| !t.is_empty()).collect();
    let usage = tokens.iter().any(|t| SHARE.is_match(t));
    tokens
        .into_iter()
        .map(|token| match SHARE.captures(token) {
            Some(share) => Reading::new(&share[1], USAGE, share[2].parse::<f64>().ok()),
            None => Reading::new(token, if usage { USAGE } else { kind }, None),
        })
        .collect()
}

/// The ways dictionaries write one reading (`texts`), and its share of the words, if one says
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Readings {
    pub texts: Vec<String>,
    pub share: Option<String>,
}

impl Readings {
    pub fn new(texts: Vec<String>, share: Option<&str>) -> Self {
        Readings {
            texts,
            share: share.map(str::to_string),
        }
    }
}

/// Kanji dictionaries' infos of one kanji as one: the `meanings` of each that has some; the
/// `on` and `kun` readings each once, with their share of the words where a dictionary says;
/// the readings only words have (`in_words`: ぞん of 大損), the commonest first; the `numbers`
/// and the `words` each once; and the `notes`, without the parts ([PARTS_NOTE]) if Hiroi
/// knows what the kanji is built from or with (`known_parts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Combined {
    pub meanings: Vec<(String, Vec<String>)>,
    pub on: Vec<Readings>,
    pub kun: Vec<Readings>,
    pub in_words: Vec<Readings>,
    pub numbers: Vec<String>,
    pub words: Vec<String>,
    pub notes: Vec<(String, String)>,
}

pub fn combine(infos: &[Info], character: &str, known_parts: bool) -> Combined {
    let readings: Vec<&Reading> = infos.iter().flat_map(|i| &i.readings).collect();
    let usage: Vec<&Reading> = readings.iter().copied().filter(|r| r.kind == USAGE).collect();
    let grouped = |kind: &str| -> Vec<Readings> {
        let mut groups: IndexMap<String, Vec<&Reading>> = IndexMap::new();
        for r in readings.iter().filter(|r| r.kind == kind) {
            groups.entry(r.key()).or_default().push(r);
        }
        groups
            .into_iter()
            .map(|(key, same)| {
                let texts: IndexSet<&str> = same.iter().map(|r| r.text.as_str()).collect();
                // A prefix or suffix (-そこ.なう) only if no dictionary has it plain
                let kept = texts
                    .iter()
                    .filter(|t| **t == t.trim_matches('-') || !texts.contains(t.trim_matches('-')))
                    .map(|t| t.to_string())
                    .collect();
                let share = usage
                    .iter()
                    .find(|u| u.key() == key && u.share.is_some())
                    .and_then(|u| u.share_text());
                Readings { texts: kept, share }
            })
            .collect()
    };
    let on = grouped(ON);
    let kun = grouped(KUN);
    let known: HashSet<String> = readings.iter().filter(|r| r.kind != USAGE).map(|r| r.key()).collect();
    let mut seen = HashSet::new();
    let rest: Vec<&Reading> = usage
        .iter()
        .copied()
        .filter(|r| !known.contains(&r.key()))
        .filter(|r| seen.insert(r.key()))
        .collect();
    let in_words: Vec<&Reading> = if on.is_empty() && kun.is_empty() {
        rest
    } else if rest.iter().any(|r| r.share.is_some()) {
        let mut shared: Vec<&Reading> = rest.into_iter().filter(|r| r.share.is_some()).collect();
        shared.sort_by(|a, b| b.share.partial_cmp(&a.share).unwrap_or(std::cmp::Ordering::Equal));
        shared
    } else {
        rest.into_iter().take(IN_WORDS).collect()
    };
    let mut stat_keys = HashSet::new();
    let numbers = infos
        .iter()
        .flat_map(|i| &i.stats)
        .filter(|(stat, _)| stat_keys.insert(stat.clone()))
        .map(|(_, text)| text.clone())
        .collect();
    let words: IndexSet<String> = infos.iter().flat_map(|i| &i.words).filter(|w| *w != character).cloned().collect();
    let notes: IndexSet<(String, String)> = infos
        .iter()
        .flat_map(|i| &i.notes)
        .filter(|(label, _)| !(known_parts && label == PARTS_NOTE))
        .cloned()
        .collect();
    Combined {
        meanings: infos
            .iter()
            .filter(|i| !i.meanings.is_empty())
            .map(|i| (i.dictionary.clone(), i.meanings.clone()))
            .collect(),
        on,
        kun,
        in_words: in_words
            .iter()
            .map(|r| Readings {
                texts: vec![r.text.clone()],
                share: r.share_text(),
            })
            .collect(),
        numbers,
        words: words.into_iter().collect(),
        notes: notes.into_iter().collect(),
    }
}

#[cfg(test)]
#[path = "kanji_cards_tests.rs"]
mod tests;
