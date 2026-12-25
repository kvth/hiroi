//! Port of the Kotlin core's `anki/YomitanNoteData.kt`.
//!
//! The JSON goes to Yomitan's anki.js in a web view: keys in Kotlin's insertion order (Android's
//! org.json), positions and lengths in UTF-16 units as JavaScript counts them.

use std::collections::HashMap;
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::anki::card_creator::CardData;
use crate::anki::furigana::Segment;
use crate::dictionary::dictionary_info::DictionaryInfo;
use crate::dictionary::headword_mark::HeadwordMark;
use crate::dictionary::tags::{self, Tag};
use crate::dictionary::translator::{DictionaryStore, TermGroup};
use crate::dictionary::yomitan::{TagInfo, TermMeta};
use crate::japanese::deinflector;
use crate::org_json::{opt_double, opt_string};
use crate::sentence_parsing::SentenceParsing;
use crate::text_index;

static FIRST_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?").unwrap());

/// A lookup as Yomitan's Anki templates see it: a term dictionary entry (types/ext/dictionary.d.ts)
/// and the note context (types/ext/anki-templates-internal.d.ts), built the way Yomitan's
/// translator builds them, so its AnkiNoteBuilder fills fields exactly as in Yomitan.
pub struct YomitanNoteData<S> {
    store: S,
    dictionaries: Vec<DictionaryInfo>,
    /// The names dictionaries were given (Rename…) by title: Yomitan's dictionaryAlias, which {dictionary-alias} and the glossaries' labels show
    aliases: IndexMap<String, String>,
    /// How dictionaries write their word in their definitions, those that do (`DictionarySettings::headword_marks`): the word is filled in there ([HeadwordMark::fill])
    headword_marks: IndexMap<String, HeadwordMark>,
    index: HashMap<String, usize>,
    modes: HashMap<String, Option<String>>,
}

impl<S: DictionaryStore> YomitanNoteData<S> {
    /// Without aliases or headword marks (Kotlin's defaults)
    pub fn new(store: S, dictionaries: Vec<DictionaryInfo>) -> Self {
        Self::with(store, dictionaries, IndexMap::new(), IndexMap::new())
    }

    pub fn with(
        store: S,
        dictionaries: Vec<DictionaryInfo>,
        aliases: IndexMap<String, String>,
        headword_marks: IndexMap<String, HeadwordMark>,
    ) -> Self {
        // Kotlin's associate: the last of a title wins
        let index = dictionaries.iter().enumerate().map(|(i, d)| (d.title.clone(), i)).collect();
        let modes = dictionaries.iter().map(|d| (d.title.clone(), d.frequency_mode.clone())).collect();
        YomitanNoteData {
            store,
            dictionaries,
            aliases,
            headword_marks,
            index,
            modes,
        }
    }

    fn alias(&self, title: &str) -> String {
        self.aliases.get(title).cloned().unwrap_or_else(|| title.to_string())
    }

    fn index_of(&self, dictionary: &str) -> usize {
        self.index.get(dictionary).copied().unwrap_or(0)
    }

    fn find_tags(&self, dictionary: &str, names: &[String]) -> Vec<TagInfo> {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.store.find_tags(dictionary, &names)
    }

    /// The dictionaries as hiroi-anki.js wants them: for {single-glossary-*} markers and glossary styles.
    pub fn dictionaries_json(&self, styles: &IndexMap<String, String>) -> Value {
        Value::Array(
            self.dictionaries
                .iter()
                .map(|info| {
                    let mut o = Map::new();
                    o.insert("name".into(), json!(info.title));
                    o.insert("terms".into(), json!(info.terms));
                    o.insert("frequencies".into(), json!(info.frequencies));
                    if let Some(style) = styles.get(&info.title) {
                        o.insert("styles".into(), json!(style));
                    }
                    Value::Object(o)
                })
                .collect(),
        )
    }

    pub fn dictionary_entry(&self, term: &TermGroup) -> Value {
        // One per headword, as Yomitan's translator makes them: the text matched the primary ones,
        // the others are related terms (their source is themselves).
        let headwords: Vec<Value> = term
            .headwords
            .iter()
            .enumerate()
            .map(|(i, headword)| {
                let entries: Vec<_> = term.entries.iter().filter(|e| term.headword_index(e) == i).collect();
                let mut by_dictionary: IndexMap<String, Vec<String>> = IndexMap::new();
                for entry in &entries {
                    by_dictionary
                        .entry(entry.dictionary.clone())
                        .or_default()
                        .extend(entry.term_tags.split(' ').map(str::to_string));
                }
                let headword_tags = self.tags_all(&by_dictionary);
                let source = if headword.primary {
                    json!({
                        "originalText": term.source,
                        "transformedText": term.transformed,
                        "deinflectedText": term.deinflected,
                        "matchType": "exact",
                        "matchSource": if term.deinflected == headword.expression { "term" } else { "reading" },
                        "isPrimary": true,
                    })
                } else {
                    json!({
                        "originalText": headword.expression,
                        "transformedText": headword.expression,
                        "deinflectedText": headword.expression,
                        "matchType": "exact",
                        "matchSource": "term",
                        "isPrimary": false,
                    })
                };
                let mut classes: Vec<&str> = Vec::new();
                for rule in entries.iter().flat_map(|e| e.rules.split(' ')).filter(|r| !r.is_empty()) {
                    if !classes.contains(&rule) {
                        classes.push(rule);
                    }
                }
                json!({
                    "index": i,
                    "term": headword.expression,
                    "reading": headword.reading,
                    "sources": [source],
                    "tags": headword_tags,
                    "wordClasses": classes,
                })
            })
            .collect();
        let definitions_of = term.definitions();
        // Their part-of-speech tags marked where they repeat the previous definition's, for "Compact tags"
        let definition_tags = tags::flag_redundant(
            &definitions_of
                .iter()
                .map(|d| {
                    let names: Vec<&str> = d.entry.definition_tags.split(' ').collect();
                    (
                        d.entry.dictionary.clone(),
                        tags::expand(|dict, n| self.find_tags(dict, n), &d.entry.dictionary, &names),
                    )
                })
                .collect::<Vec<_>>(),
        );
        let definitions: Vec<Value> = definitions_of
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let entry = &d.entry;
                let glossary = match self.headword_marks.get(&entry.dictionary) {
                    Some(mark) => mark.fill(
                        &entry.glossary,
                        &entry.expression,
                        HeadwordMark::inflects_term(term, &entry.expression),
                        None,
                    ),
                    None => entry.glossary.clone(),
                };
                json!({
                    "index": i,
                    "headwordIndices": d.headword_indices,
                    "dictionary": entry.dictionary,
                    "dictionaryIndex": self.index_of(&entry.dictionary),
                    "dictionaryAlias": self.alias(&entry.dictionary),
                    "id": i,
                    "score": entry.score,
                    "frequencyOrder": 0,
                    "sequences": [entry.sequence],
                    "isPrimary": d.headword_indices.iter().any(|&h| term.headwords.get(h).is_some_and(|h| h.primary)),
                    "tags": definition_tags[i].iter().map(tag_json).collect::<Vec<_>>(),
                    // org.json throws on a glossary that isn't a JSON array; it's left empty here
                    "entries": json_array(&glossary),
                })
            })
            .collect();
        let inflections: Vec<Value> = term
            .inflections
            .iter()
            .map(|name| {
                let mut o = Map::new();
                o.insert("name".into(), json!(name));
                if let Some(description) = deinflector::description(name) {
                    o.insert("description".into(), json!(description));
                }
                Value::Object(o)
            })
            .collect();
        json!({
            "type": "term",
            "isPrimary": true,
            "textProcessorRuleChainCandidates": [[]],
            "inflectionRuleChainCandidates": [{"source": "algorithm", "inflectionRules": inflections}],
            "score": term.entries.iter().map(|e| e.score).max().unwrap_or(0),
            "frequencyOrder": 0,
            "dictionaryIndex": term.entries.iter().map(|e| self.index_of(&e.dictionary)).min().unwrap_or(0),
            "dictionaryAlias": term.entries.first().map(|e| self.alias(&e.dictionary)).unwrap_or_default(),
            "sourceTermExactMatchCount": term.headwords.iter().filter(|h| h.primary && term.deinflected == h.expression).count(),
            "matchPrimaryReading": false,
            "maxOriginalTextLength": text_index::utf16_len(&term.source),
            "headwords": headwords,
            "definitions": definitions,
            "pronunciations": self.pronunciations(term),
            "frequencies": self.frequencies(term),
        })
    }

    /// Tags as Yomitan expands them ([tags::expand])
    fn tags_of(&self, dictionary: &str, names: &[String]) -> Vec<Value> {
        tags::expand(|d, n| self.find_tags(d, n), dictionary, names)
            .iter()
            .map(tag_json)
            .collect()
    }

    fn tags_all(&self, names: &IndexMap<String, Vec<String>>) -> Vec<Value> {
        tags::expand_all(|d, n| self.find_tags(d, n), names).iter().map(tag_json).collect()
    }

    fn base(&self, meta: &TermMeta, i: usize, headword_index: usize) -> Map<String, Value> {
        let mut o = Map::new();
        o.insert("index".into(), json!(i));
        o.insert("headwordIndex".into(), json!(headword_index));
        o.insert("dictionary".into(), json!(meta.dictionary));
        o.insert("dictionaryIndex".into(), json!(self.index_of(&meta.dictionary)));
        o.insert("dictionaryAlias".into(), json!(self.alias(&meta.dictionary)));
        o
    }

    /// The meta rows for each headword (its term), with the headword's index and reading.
    fn per_headword<'t>(term: &'t TermGroup, modes: &[&str]) -> Vec<(&'t TermMeta, usize, &'t str)> {
        term.headwords
            .iter()
            .enumerate()
            .flat_map(|(i, headword)| {
                term.meta
                    .iter()
                    .filter(move |m| modes.contains(&m.mode.as_str()) && m.expression == headword.expression)
                    .map(move |m| (m, i, headword.reading.as_str()))
            })
            .collect()
    }

    /// Pitch accents and IPA for each headword's reading, one group per meta row.
    fn pronunciations(&self, term: &TermGroup) -> Vec<Value> {
        Self::per_headword(term, &["pitch", "ipa"])
            .into_iter()
            .filter_map(|(meta, headword_index, reading)| {
                let data = first_of(&meta.data).filter(Value::is_object)?;
                if opt_string_or(&data, "reading", reading) != reading {
                    return None;
                }
                let list: Vec<Value> = if meta.mode == "pitch" {
                    let pitches = data.get("pitches")?.as_array()?;
                    pitches
                        .iter()
                        .map(|pitch| {
                            let mut o = Map::new();
                            o.insert("type".into(), json!("pitch-accent"));
                            // org.json's put of null (no position) leaves the key out
                            if let Some(position) = pitch.get("position") {
                                o.insert("positions".into(), position.clone());
                            }
                            o.insert("nasalPositions".into(), positions(pitch.get("nasal")));
                            o.insert("devoicePositions".into(), positions(pitch.get("devoice")));
                            o.insert(
                                "tags".into(),
                                Value::Array(self.tags_of(&meta.dictionary, &strings(pitch.get("tags")))),
                            );
                            Value::Object(o)
                        })
                        .collect()
                } else {
                    let transcriptions = data.get("transcriptions")?.as_array()?;
                    transcriptions
                        .iter()
                        .map(|ipa| {
                            json!({
                                "type": "phonetic-transcription",
                                "ipa": opt_string(ipa, "ipa"),
                                "tags": self.tags_of(&meta.dictionary, &strings(ipa.get("tags"))),
                            })
                        })
                        .collect()
                };
                Some((meta, headword_index, list))
            })
            .enumerate()
            .map(|(i, (meta, headword_index, list))| {
                let mut o = self.base(meta, i, headword_index);
                o.insert("pronunciations".into(), Value::Array(list));
                Value::Object(o)
            })
            .collect()
    }

    /// Frequencies as Yomitan reads them (translator.js, _getFrequencyInfo): a number as is; a text
    /// as its first number, with the text shown; {value, displayValue}; any of these under
    /// {reading, frequency}, which only counts for that reading.
    fn frequencies(&self, term: &TermGroup) -> Vec<Value> {
        struct Frequency<'m> {
            meta: &'m TermMeta,
            headword_index: usize,
            value: f64,
            display: Option<String>,
            parsed: bool,
            has_reading: bool,
        }
        let list: Vec<Frequency> = Self::per_headword(term, &["freq"])
            .into_iter()
            .filter_map(|(meta, headword_index, reading)| {
                let mut data = first_of(&meta.data)?;
                let mut has_reading = false;
                if data.is_object() && data.get("frequency").is_some() {
                    if opt_string_or(&data, "reading", reading) != reading {
                        return None;
                    }
                    has_reading = data.get("reading").is_some();
                    data = data.get("frequency").cloned().unwrap_or(Value::Null);
                }
                let frequency = |value, display, parsed| Frequency {
                    meta,
                    headword_index,
                    value,
                    display,
                    parsed,
                    has_reading,
                };
                match &data {
                    Value::Number(n) => Some(frequency(n.as_f64().unwrap_or(0.0), None, false)),
                    Value::String(s) => Some(frequency(
                        FIRST_NUMBER.find(s).and_then(|m| m.as_str().parse::<f64>().ok()).unwrap_or(0.0),
                        Some(s.clone()),
                        true,
                    )),
                    Value::Object(o) => Some(frequency(
                        opt_double(o.get("value")).unwrap_or(0.0),
                        o.contains_key("displayValue").then(|| opt_string(&data, "displayValue")),
                        false,
                    )),
                    _ => None,
                }
            })
            .collect();
        list.iter()
            .enumerate()
            .map(|(i, f)| {
                let mut o = self.base(f.meta, i, f.headword_index);
                o.insert("hasReading".into(), json!(f.has_reading));
                o.insert(
                    "frequencyMode".into(),
                    self.modes
                        .get(&f.meta.dictionary)
                        .cloned()
                        .flatten()
                        .map_or(Value::Null, Value::String),
                );
                let frequency = if f.value % 1.0 == 0.0 {
                    json!(f.value as i64)
                } else {
                    json!(f.value)
                };
                o.insert("frequency".into(), frequency);
                o.insert("displayValue".into(), f.display.clone().map_or(Value::Null, Value::String));
                o.insert("displayValueParsed".into(), json!(f.parsed));
                Value::Object(o)
            })
            .collect()
    }
}

fn tag_json(tag: &Tag) -> Value {
    json!({
        "name": tag.name,
        "category": tag.category,
        "order": tag.order,
        "score": tag.score,
        "content": tag.notes,
        "dictionaries": tag.dictionaries,
        "redundant": tag.redundant,
    })
}

/// A JSON array's text as an array; empty if it isn't one
fn json_array(text: &str) -> Value {
    match serde_json::from_str::<Value>(text) {
        Ok(array @ Value::Array(_)) => array,
        _ => Value::Array(Vec::new()),
    }
}

/// The first item of the JSON array `data` (a meta row's value); None if there's none
fn first_of(data: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(data).ok()? {
        Value::Array(mut items) if !items.is_empty() => Some(items.swap_remove(0)),
        _ => None,
    }
}

/// org.json's `optString(key, default)`: the default only if there's no such key
fn opt_string_or(o: &Value, key: &str, default: &str) -> String {
    match o.get(key) {
        None => default.to_string(),
        Some(_) => opt_string(o, key),
    }
}

fn positions(value: Option<&Value>) -> Value {
    match value {
        Some(n @ Value::Number(_)) => Value::Array(vec![n.clone()]),
        Some(a @ Value::Array(_)) => a.clone(),
        _ => Value::Array(Vec::new()),
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| match v {
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Yomitan's note context: where the word was found. [CardData::text] is all the text it
/// was found in; the sentence is the part around the word, as Yomitan cuts it out, or the
/// one chosen by hand ([CardData::sentence]). The sentence's offset is in UTF-16 units, as
/// JavaScript counts.
pub fn context(data: &CardData<'_>) -> Value {
    let sentence = data.sentence();
    let query: String = data.text.chars().skip(data.start).collect();
    json!({
        "url": data.url,
        "documentTitle": data.document_title,
        "query": query,
        "fullQuery": data.text,
        "sentence": {"text": sentence.text, "offset": text_index::char_to_utf16(&sentence.text, sentence.offset)},
    })
}

/// The sentence around `word_start`..`word_end`, cut out as Yomitan does with `parsing` ([SentenceParsing::sentence])
pub fn sentence(text: &str, word_start: usize, word_end: usize, parsing: &SentenceParsing) -> (usize, usize) {
    parsing.sentence(text, word_start, word_end)
}

/// Yomitan's parsed text (api.parseText's scanning-parser content): terms of {text, reading} segments.
pub fn parsed_text(terms: &[Vec<Segment>]) -> Value {
    Value::Array(
        terms
            .iter()
            .map(|segments| {
                Value::Array(
                    segments
                        .iter()
                        .map(|s| json!({"text": s.text, "reading": s.reading.clone().unwrap_or_default()}))
                        .collect(),
                )
            })
            .collect(),
    )
}

#[cfg(test)]
#[path = "yomitan_note_data_tests.rs"]
mod tests;
