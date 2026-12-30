//! Port of the Kotlin core's `dictionary/Yomitan.kt`.
//!
//! Reads the JSON files inside a Yomitan dictionary zip and turns glossaries and meta data into
//! display text. See <https://github.com/yomidevs/yomitan/tree/master/ext/data/schemas>
//!
//! Where the Kotlin parses a glossary or meta value that must be JSON with org.json (and would
//! throw if it weren't), the display functions here give nothing instead (no items, no
//! frequency, the glossary as it is): the data comes from the dictionary's own banks, which were
//! read as JSON when imported.

use std::collections::HashSet;
use std::io::Read;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value as Json};

use super::bank_reader::{self, BankError, BankReader, Row, Value};
use crate::japanese::japanese;
use crate::org_json::{self, opt_double};

/// One term bank row. [`glossary`](Self::glossary) is the raw JSON array; `dictionary`/`priority`
/// are filled in by the store, and `id`, the row in its dictionary, which reads the glossary when
/// the store left it out ("": see `DictionaryStore.withGlossaries`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TermEntry {
    pub expression: String,
    pub reading: String,
    pub definition_tags: String,
    pub rules: String,
    pub score: i32,
    pub glossary: String,
    pub sequence: i64,
    pub term_tags: String,
    pub dictionary: String,
    pub priority: i32,
    pub id: i64,
}

impl TermEntry {
    /// A row with the store's fields (`dictionary`, `priority`, `id`) left at their defaults
    pub fn new(
        expression: impl Into<String>,
        reading: impl Into<String>,
        definition_tags: impl Into<String>,
        rules: impl Into<String>,
        score: i32,
        glossary: impl Into<String>,
        sequence: i64,
        term_tags: impl Into<String>,
    ) -> Self {
        TermEntry {
            expression: expression.into(),
            reading: reading.into(),
            definition_tags: definition_tags.into(),
            rules: rules.into(),
            score,
            glossary: glossary.into(),
            sequence,
            term_tags: term_tags.into(),
            ..Default::default()
        }
    }
}

/// One term meta bank row: `mode` is freq, pitch or ipa; `data` is the value wrapped in a JSON array.
/// `parsed`: the same value already read, when the dictionary's file keeps it so (`DictionaryFile`),
/// so that lookups needn't parse `data`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TermMeta {
    pub expression: String,
    pub mode: String,
    pub data: String,
    pub dictionary: String,
    pub priority: i32,
    pub parsed: Option<MetaData>,
}

impl TermMeta {
    pub fn new(expression: impl Into<String>, mode: impl Into<String>, data: impl Into<String>) -> Self {
        TermMeta {
            expression: expression.into(),
            mode: mode.into(),
            data: data.into(),
            ..Default::default()
        }
    }
}

/// A term meta row's value as [`TermMeta::parsed`] has it
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MetaData {
    /// `display` None: the value is a plain number; `reading` None: it's for any reading.
    Frequency {
        reading: Option<String>,
        value: i32,
        display: Option<String>,
    },
    /// The downstep positions of `reading`'s pitch accents
    Pitch { reading: String, positions: Vec<i32> },
}

/// A tag bank row: what a tag such as "v1" or "★" means, as Yomitan shows and sorts it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TagInfo {
    pub name: String,
    pub category: String,
    pub order: i32,
    pub notes: String,
    pub score: i32,
    pub dictionary: String,
}

impl TagInfo {
    pub fn new(name: impl Into<String>, category: impl Into<String>, order: i32, notes: impl Into<String>, score: i32) -> Self {
        TagInfo {
            name: name.into(),
            category: category.into(),
            order,
            notes: notes.into(),
            score,
            dictionary: String::new(),
        }
    }
}

/// A kanji bank row. `frequencies`: the kanji's frequencies by dictionary (kanji meta banks),
/// filled in by the translator. `stats`: its stats as the bank gives them, a JSON object of tag
/// names (strokes, grade, jlpt…) to values; "{}" if it has none.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KanjiEntry {
    pub character: String,
    pub onyomi: String,
    pub kunyomi: String,
    pub tags: String,
    pub meanings: Vec<String>,
    pub dictionary: String,
    pub frequencies: Vec<(String, Frequency)>,
    pub stats: String,
}

impl KanjiEntry {
    pub fn new(
        character: impl Into<String>,
        onyomi: impl Into<String>,
        kunyomi: impl Into<String>,
        tags: impl Into<String>,
        meanings: Vec<String>,
    ) -> Self {
        KanjiEntry {
            character: character.into(),
            onyomi: onyomi.into(),
            kunyomi: kunyomi.into(),
            tags: tags.into(),
            meanings,
            dictionary: String::new(),
            frequencies: Vec::new(),
            stats: "{}".to_string(),
        }
    }
}

#[derive(Debug)]
pub enum YomitanError {
    Bank(BankError),
    Json(serde_json::Error),
    UnsupportedFormat(i32),
    Invalid(String),
}

impl std::fmt::Display for YomitanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            YomitanError::Bank(e) => std::fmt::Display::fmt(e, f),
            YomitanError::Json(e) => std::fmt::Display::fmt(e, f),
            YomitanError::UnsupportedFormat(format) => write!(f, "Unsupported dictionary format {format}"),
            YomitanError::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for YomitanError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            YomitanError::Bank(e) => std::error::Error::source(e),
            YomitanError::Json(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}

impl From<BankError> for YomitanError {
    fn from(e: BankError) -> Self {
        YomitanError::Bank(e)
    }
}

impl From<serde_json::Error> for YomitanError {
    fn from(e: serde_json::Error) -> Self {
        YomitanError::Json(e)
    }
}

/// `frequency_mode`: "rank-based" or "occurrence-based" for frequency lists that say so, else None.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Index {
    pub title: String,
    pub revision: String,
    pub format: i32,
    pub frequency_mode: Option<String>,
}

impl Index {
    pub fn new(title: impl Into<String>, revision: impl Into<String>, format: i32) -> Self {
        Index {
            title: title.into(),
            revision: revision.into(),
            format,
            frequency_mode: None,
        }
    }
}

pub const FREQUENCY_MODES: [&str; 2] = ["rank-based", "occurrence-based"];

pub fn parse_index(json: &str) -> Result<Index, YomitanError> {
    let index: Json = serde_json::from_str(json)?;
    let Some(index) = index.as_object() else {
        return Err(YomitanError::Invalid("The index is not a JSON object".to_string()));
    };
    let format = opt_int(index.get("format")).unwrap_or_else(|| opt_int(index.get("version")).unwrap_or(0));
    if !(1..=3).contains(&format) {
        return Err(YomitanError::UnsupportedFormat(format));
    }
    let frequency_mode = Some(org_json::text(index.get("frequencyMode"))).filter(|m| FREQUENCY_MODES.contains(&m.as_str()));
    let Some(Json::String(title)) = index.get("title") else {
        return Err(YomitanError::Invalid("JSONObject[\"title\"] is not a string".to_string()));
    };
    Ok(Index {
        title: title.clone(),
        revision: org_json::text(index.get("revision")),
        format,
        frequency_mode,
    })
}

// Banks are read with BankReader rather than as JSON trees: a term bank's glossaries go straight
// into the database as the JSON text they are.

/// Why reading a bank stopped: its own error, or the one `each` gave
enum Stop<E> {
    Yomitan(YomitanError),
    Each(E),
}

impl<E> From<BankError> for Stop<E> {
    fn from(e: BankError) -> Self {
        Stop::Yomitan(e.into())
    }
}

impl<E> From<YomitanError> for Stop<E> {
    fn from(e: YomitanError) -> Self {
        Stop::Yomitan(e)
    }
}

impl<E: From<YomitanError>> Stop<E> {
    fn into_error(self) -> E {
        match self {
            Stop::Yomitan(e) => e.into(),
            Stop::Each(e) => e,
        }
    }
}

/// Row value `i`, moved out of the row, as [`Row::str`] has it
fn take_str(row: &mut [Value], i: usize) -> String {
    match row.get_mut(i) {
        Some(Value::String(s)) | Some(Value::Raw(s)) => std::mem::take(s),
        _ => row.str(i).into_owned(),
    }
}

/// Row value `i`, which must be text, moved out of the row
fn take_text(row: &mut [Value], i: usize) -> Result<String, BankError> {
    row.text(i)?;
    Ok(take_str(row, i))
}

pub fn parse_term_bank(json: &str, format: i32) -> Result<Vec<TermEntry>, YomitanError> {
    let mut out = Vec::new();
    term_bank(BankReader::of_text(json), format, usize::MAX, |rows| {
        out = rows;
        Ok::<(), YomitanError>(())
    })?;
    Ok(out)
}

/// The rows of term bank `input`, read as it's read, given to `each` `chunk` at a time: a bank
/// can be bigger than the memory there is for it.
pub fn parse_term_bank_from<E: From<YomitanError>>(
    input: impl Read,
    format: i32,
    chunk: usize,
    each: impl FnMut(Vec<TermEntry>) -> Result<(), E>,
) -> Result<(), E> {
    term_bank(BankReader::new(input), format, chunk, each)
}

fn term_bank<R: Read, E: From<YomitanError>>(
    mut reader: BankReader<R>,
    format: i32,
    chunk: usize,
    mut each: impl FnMut(Vec<TermEntry>) -> Result<(), E>,
) -> Result<(), E> {
    let mut out = Vec::new();
    reader
        .for_each_row(|mut row| -> Result<(), Stop<E>> {
            row.text(0)?;
            let glossary = if format == 1 {
                // Version 1 lists the definitions as the remaining array items.
                let mut glossary = String::from("[");
                for (i, value) in row.iter().enumerate().skip(5) {
                    if i > 5 {
                        glossary.push(',');
                    }
                    glossary.push_str(&bank_reader::json(value));
                }
                glossary.push(']');
                glossary
            } else {
                match row.get_mut(5) {
                    Some(Value::Raw(json)) => std::mem::take(json),
                    _ => return Err(YomitanError::Invalid(format!("No glossary array: {row:?}")).into()),
                }
            };
            let expression = take_text(&mut row, 0)?;
            let reading = take_str(&mut row, 1);
            out.push(TermEntry {
                reading: if reading.is_empty() { expression.clone() } else { reading },
                expression,
                definition_tags: take_str(&mut row, 2),
                rules: take_str(&mut row, 3),
                score: row.int(4),
                glossary,
                sequence: if format == 1 { 0 } else { row.long(6) },
                term_tags: if format == 1 { String::new() } else { take_str(&mut row, 7) },
                ..Default::default()
            });
            if out.len() >= chunk {
                each(std::mem::take(&mut out)).map_err(Stop::Each)?;
            }
            Ok(())
        })
        .map_err(Stop::into_error)?;
    if !out.is_empty() {
        each(out)?;
    }
    Ok(())
}

/// tag_bank rows: [name, category, order, notes, score].
pub fn parse_tag_bank(json: &str) -> Result<Vec<TagInfo>, YomitanError> {
    let mut out = Vec::new();
    BankReader::of_text(json).for_each_row(|mut row| -> Result<(), YomitanError> {
        out.push(TagInfo {
            name: take_text(&mut row, 0)?,
            category: take_str(&mut row, 1),
            order: row.int(2),
            notes: take_str(&mut row, 3),
            score: row.int(4),
            dictionary: String::new(),
        });
        Ok(())
    })?;
    Ok(out)
}

/// Term and kanji meta banks share a layout: [term or kanji, mode, data].
pub fn parse_term_meta_bank(json: &str) -> Result<Vec<TermMeta>, YomitanError> {
    let mut out = Vec::new();
    term_meta_bank(BankReader::of_text(json), usize::MAX, |rows| {
        out = rows;
        Ok::<(), YomitanError>(())
    })?;
    Ok(out)
}

/// The rows of meta bank `input`, read as it's read, given to `each` `chunk` at a time
pub fn parse_term_meta_bank_from<E: From<YomitanError>>(
    input: impl Read,
    chunk: usize,
    each: impl FnMut(Vec<TermMeta>) -> Result<(), E>,
) -> Result<(), E> {
    term_meta_bank(BankReader::new(input), chunk, each)
}

fn term_meta_bank<R: Read, E: From<YomitanError>>(
    mut reader: BankReader<R>,
    chunk: usize,
    mut each: impl FnMut(Vec<TermMeta>) -> Result<(), E>,
) -> Result<(), E> {
    let mut out = Vec::new();
    reader
        .for_each_row(|mut row| -> Result<(), Stop<E>> {
            row.text(0)?;
            row.text(1)?;
            let data = format!("[{}]", row.get(2).map_or("null".into(), bank_reader::json));
            out.push(TermMeta::new(take_str(&mut row, 0), take_str(&mut row, 1), data));
            if out.len() >= chunk {
                each(std::mem::take(&mut out)).map_err(Stop::Each)?;
            }
            Ok(())
        })
        .map_err(Stop::into_error)?;
    if !out.is_empty() {
        each(out)?;
    }
    Ok(())
}

pub fn parse_kanji_bank(json: &str, format: i32) -> Result<Vec<KanjiEntry>, YomitanError> {
    let mut out = Vec::new();
    BankReader::of_text(json).for_each_row(|mut row| -> Result<(), YomitanError> {
        row.text(0)?;
        let meanings = if format == 1 {
            (4..row.len()).map(|i| row.str(i).into_owned()).collect()
        } else {
            match row.get(4) {
                Some(Value::Raw(json)) => match serde_json::from_str::<Json>(json)? {
                    Json::Array(items) => items
                        .into_iter()
                        .enumerate()
                        .map(|(i, m)| match m {
                            Json::String(s) => Ok(s),
                            _ => Err(YomitanError::Invalid(format!("JSONArray[{i}] is not a String"))),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => return Err(YomitanError::Invalid("A JSONArray text must start with '['".to_string())),
                },
                _ => Vec::new(),
            }
        };
        // Version 3 has the stats after the meanings; version 1 none.
        let stats = match row.get_mut(5) {
            Some(Value::Raw(json)) if format != 1 && json.trim_start().starts_with('{') => std::mem::take(json),
            _ => "{}".to_string(),
        };
        out.push(KanjiEntry {
            stats,
            ..KanjiEntry::new(
                take_str(&mut row, 0),
                take_str(&mut row, 1),
                take_str(&mut row, 2),
                take_str(&mut row, 3),
                meanings,
            )
        });
        Ok(())
    })?;
    Ok(out)
}

// ---- Forms of other words --------------------------------------------------

/// A glossary item `[term, [rules]]` (Yomitan's deinflection definitions): this entry is a form
/// of `term` (`rules`: how, as "past" or "alternative kanji"), not a definition of its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FormOf {
    pub term: String,
    pub rules: Vec<String>,
}

impl FormOf {
    pub fn new(term: impl Into<String>, rules: &[&str]) -> Self {
        FormOf {
            term: term.into(),
            rules: rules.iter().map(|r| r.to_string()).collect(),
        }
    }
}

/// A glossary's definitions (`rest`, None if it has none) and the forms of other words among them (`forms`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forms {
    pub rest: Option<String>,
    pub forms: Vec<FormOf>,
}

static READING_HINT: LazyLock<Regex> = LazyLock::new(|| {
    // Java's \s is ASCII whitespace only
    Regex::new(r#"\b(?:Hira|Kata|Kana)=([^ \t\n\x0B\x0C\r,()"\\]+(?:,[^ \t\n\x0B\x0C\r,()"\\]+)*)"#).unwrap()
});

/// The readings an entry without one gives in its definition, as hiragana: Babylon's (made by
/// PyGlossary) start "v. (Alt=逼る, Hira=せまる) draw near", some with katakana (Kata=, Kana=)
/// or several (Hira=うえかわ,かみかわ). Only kana: Kana=にディーケー, not Hira=2れつじゅうたいで.
pub fn reading_hints(glossary: &str) -> HashSet<String> {
    READING_HINT
        .captures_iter(glossary)
        .flat_map(|m| m.get(1).map_or("", |g| g.as_str()).split(','))
        .filter(|s| japanese::is_kana_only(s))
        .map(japanese::to_hiragana)
        .collect()
}

/// `glossary` split as [`Forms`]; `rest` is `glossary` itself when it lists no forms.
pub fn forms(glossary: &str) -> Forms {
    let whole = || Forms {
        rest: Some(glossary.to_string()),
        forms: Vec::new(),
    };
    if !has_forms(glossary) {
        return whole();
    }
    let Ok(Json::Array(items)) = serde_json::from_str::<Json>(glossary) else {
        return whole();
    };
    let mut rest = Vec::new();
    let mut forms = Vec::new();
    for item in items {
        let Json::Array(item) = item else {
            rest.push(item);
            continue;
        };
        let term = org_json::text(item.first());
        if !term.is_empty() {
            let rules = match item.get(1) {
                Some(Json::Array(rules)) => rules.iter().map(|r| org_json::text(Some(r))).filter(|r| !r.is_empty()).collect(),
                _ => Vec::new(),
            };
            forms.push(FormOf { term, rules });
        }
    }
    let rest = if rest.is_empty() {
        None
    } else {
        let mut out = String::new();
        write_json(&Json::Array(rest), &mut out);
        Some(out)
    };
    Forms { rest, forms }
}

/// Whether `glossary` has an item that's an array (a form of another word), without reading the rest of it
pub fn has_forms(glossary: &str) -> bool {
    let bytes = glossary.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if c == b'\\' {
                i += 1
            } else if c == b'"' {
                in_string = false
            }
        } else {
            match c {
                b'"' => in_string = true,
                b'[' | b'{' => {
                    if c == b'[' && depth == 1 {
                        return true;
                    }
                    depth += 1;
                }
                b']' | b'}' => depth -= 1,
                _ => {}
            }
        }
        i += 1;
    }
    false
}

// ---- Display ------------------------------------------------------------

/// The definitions of a glossary as plain text, one string per item (an item may span several lines).
pub fn glossary_items(glossary: &str) -> Vec<String> {
    let Ok(Json::Array(items)) = serde_json::from_str::<Json>(glossary) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in &items {
        let text = match item {
            Json::String(s) => s.clone(),
            // [uninflected term, [inflection rules]]: this entry is an inflection of another term
            Json::Array(a) => format!("→ {}", org_json::text(a.first())),
            Json::Object(o) => match org_json::text(o.get("type")).as_str() {
                "text" => org_json::text(o.get("text")),
                "structured-content" => {
                    let mut s = String::new();
                    flatten(o.get("content"), &mut s);
                    s
                }
                _ => String::new(), // images
            },
            _ => String::new(),
        };
        let tidy = lines(&text).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
        if !tidy.is_empty() {
            out.push(tidy);
        }
    }
    out
}

/// Kotlin's `lines()` for text whose empty lines are dropped anyway: split at \r and \n.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\r', '\n'])
}

const BLOCK_TAGS: [&str; 11] = [
    "div", "p", "ul", "ol", "table", "tr", "thead", "tbody", "tfoot", "details", "summary",
];

/// Structured content as text: block elements on their own lines, list items marked as the
/// dictionary says (①, ②, ...) or bulleted, ruby readings dropped.
fn flatten(node: Option<&Json>, out: &mut String) {
    match node {
        Some(Json::String(s)) => out.push_str(s),
        Some(Json::Array(a)) => a.iter().for_each(|n| flatten(Some(n), out)),
        Some(Json::Object(node)) => {
            let tag = org_json::text(node.get("tag"));
            let data = node.get("data").and_then(Json::as_object);
            let content = node.get("content");
            match tag.as_str() {
                "br" => out.push('\n'),
                "rt" | "rp" | "img" => {}
                // Jitendex: the glosses of one sense, on one line like Yomitan shows them
                _ if data.is_some_and(|d| org_json::text(d.get("content")) == "glossary") => {
                    let glosses: Vec<String> = children(content)
                        .map(|child| {
                            let content = child.as_object().and_then(|o| o.get("content")).unwrap_or(child);
                            let mut s = String::new();
                            flatten(Some(content), &mut s);
                            s.trim().to_string()
                        })
                        .filter(|g| !g.is_empty())
                        .collect();
                    space_after_label(out);
                    out.push_str(&glosses.join("; "));
                }
                // Jitendex: part-of-speech and other labels are inline spans
                _ if data.is_some_and(|d| org_json::text(d.get("class")) == "tag") => {
                    space_after_label(out);
                    flatten(content, out);
                }
                "li" => {
                    new_line(out);
                    let marker = node
                        .get("style")
                        .and_then(Json::as_object)
                        .map(|style| org_json::text(style.get("listStyleType")))
                        .map(|m| m.trim_matches(['"', '\'', ' ']).to_string())
                        .filter(|m| !m.is_empty() && m != "none")
                        .unwrap_or_else(|| "•".to_string());
                    let mut item = String::new();
                    flatten(content, &mut item);
                    out.push_str(&marker);
                    out.push(' ');
                    out.push_str(item.trim_start());
                    new_line(out);
                }
                "td" | "th" => {
                    flatten(content, out);
                    out.push(' ');
                }
                _ if BLOCK_TAGS.contains(&tag.as_str()) => {
                    new_line(out);
                    flatten(content, out);
                    new_line(out);
                }
                _ => flatten(content, out),
            }
        }
        _ => {}
    }
}

/// A space before what follows a label, unless there's one already
fn space_after_label(out: &mut String) {
    if out.chars().next_back().is_some_and(|c| !c.is_whitespace()) {
        out.push(' ');
    }
}

fn children(content: Option<&Json>) -> Box<dyn Iterator<Item = &Json> + '_> {
    match content {
        Some(Json::Array(a)) => Box::new(a.iter()),
        None => Box::new(std::iter::empty()),
        Some(other) => Box::new(std::iter::once(other)),
    }
}

fn new_line(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

/// A frequency for `reading` (None: any reading), or None if the meta row is for another reading
/// or not a frequency.
pub fn frequency(meta: &TermMeta, reading: Option<&str>) -> Option<Frequency> {
    if meta.mode != "freq" {
        return None;
    }
    if let Some(MetaData::Frequency {
        reading: for_reading,
        value,
        display,
    }) = &meta.parsed
    {
        if let (Some(reading), Some(for_reading)) = (reading, for_reading)
            && for_reading != reading
        {
            return None;
        }
        let display = display
            .as_deref()
            .filter(|d| !d.is_empty())
            .map_or_else(|| value.to_string(), str::to_string);
        return Some(Frequency {
            value: Some(*value),
            display,
        });
    }
    let Ok(Json::Array(mut wrapped)) = serde_json::from_str::<Json>(&meta.data) else {
        return None;
    };
    if wrapped.is_empty() {
        return None;
    }
    let mut data = wrapped.swap_remove(0);
    if let Json::Object(o) = &mut data
        && o.contains_key("frequency")
    {
        if let Some(reading) = reading {
            let for_reading = match o.get("reading") {
                None | Some(Json::Null) => reading.to_string(),
                v => org_json::text(v),
            };
            if for_reading != reading {
                return None;
            }
        }
        data = o.swap_remove("frequency").unwrap_or(Json::Null);
    }
    match data {
        Json::Number(n) => {
            let value = number_to_int(&n);
            Some(Frequency {
                value: Some(value),
                display: value.to_string(),
            })
        }
        Json::String(s) => Some(Frequency {
            value: number_in(&s),
            display: s,
        }),
        Json::Object(o) => {
            let value = if o.contains_key("value") {
                opt_double(o.get("value")).filter(|v| v.is_finite()).map(|v| v as i32)
            } else {
                None
            };
            let mut display = org_json::text(o.get("displayValue"));
            if display.is_empty() {
                display = value?.to_string();
            }
            Some(Frequency { value, display })
        }
        _ => None,
    }
}

/// A frequency list's `value` and how it's shown (`display`). [`in_kana`](Self::in_kana): a rank
/// of the word written in kana, as JPDB's and Jiten's lists mark it (上手い's "740㋕": how common
/// うまい is), not of its spelling; for a word written in kana, every rank is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Frequency {
    pub value: Option<i32>,
    pub display: String,
}

impl Frequency {
    pub fn new(value: Option<i32>, display: impl Into<String>) -> Self {
        Frequency {
            value,
            display: display.into(),
        }
    }

    pub fn in_kana(&self) -> bool {
        self.display.contains(KANA_MARK)
    }
}

/// What marks a frequency list's rank of a word written in kana
pub const KANA_MARK: char = '㋕';

/// n / (1/v1 + ... + 1/vn), rounded down as Yomitan does; for positive `values`.
pub fn harmonic_mean(values: &[i32]) -> i32 {
    (values.len() as f64 / values.iter().map(|&v| 1.0 / v as f64).sum::<f64>()) as i32
}

/// How many times its spelling's rank a word's rank in kana can be and still show beside it: a
/// word's use goes down about as its rank goes up, so past this it's in kana one time in three or less
const KANA_RANK_LIMIT: i64 = 2;

/// The averages of a word's ranks, `lists` being each list's lowest of its spelling and lowest in
/// kana (㋕; only some lists rank words in kana): the harmonic mean of each (上手い 1739, 535㋕).
/// That in kana is None if it's over [KANA_RANK_LIMIT] times its spelling's (先生 485, 24387㋕).
pub fn average_ranks(lists: &[(Option<i32>, Option<i32>)]) -> (Option<i32>, Option<i32>) {
    let mean = |ranks: Vec<i32>| (!ranks.is_empty()).then(|| harmonic_mean(&ranks));
    let written = mean(lists.iter().filter_map(|l| l.0).collect());
    let in_kana = mean(lists.iter().filter_map(|l| l.1).collect());
    (written, in_kana.filter(|&k| written.is_none_or(|w| k as i64 <= w as i64 * KANA_RANK_LIMIT)))
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?").unwrap());

/// The first number in a text value ("1234", "~5000", "12㋕"), as Yomitan reads it; None if there's none.
fn number_in(text: &str) -> Option<i32> {
    NUMBER.find(text)?.as_str().parse::<f64>().ok().map(|d| d as i32)
}

/// Downstep positions for `reading` as "[0]" / "[2]", or None if the meta row isn't pitch data for it.
pub fn pitch(meta: &TermMeta, reading: &str) -> Option<String> {
    if meta.mode != "pitch" {
        return None;
    }
    if let Some(MetaData::Pitch {
        reading: for_reading,
        positions,
    }) = &meta.parsed
    {
        if for_reading != reading || positions.is_empty() {
            return None;
        }
        return Some(positions.iter().map(|p| format!("[{p}]")).collect::<Vec<_>>().join(" "));
    }
    let wrapped: Json = serde_json::from_str(&meta.data).ok()?;
    let data = wrapped.as_array()?.first()?.as_object()?;
    if org_json::text(data.get("reading")) != reading {
        return None;
    }
    let pitches = data.get("pitches")?.as_array()?;
    let positions: Vec<String> = pitches
        .iter()
        .filter_map(|p| p.as_object()?.get("position"))
        .map(|p| match p {
            Json::String(s) => format!("[{s}]"),
            other => format!("[{other}]"),
        })
        .collect();
    if positions.is_empty() { None } else { Some(positions.join(" ")) }
}

// ---- org.json's ways ------------------------------------------------------

/// org.json's `optInt` without a default: numbers and number strings, as an Int; None otherwise.
fn opt_int(value: Option<&Json>) -> Option<i32> {
    match value? {
        Json::Number(n) => Some(number_to_int(n)),
        Json::String(s) => s
            .parse::<i64>()
            .ok()
            .map(|n| n as i32)
            .or_else(|| s.parse::<f64>().ok().map(|d| d as i32)),
        _ => None,
    }
}

/// `Number.toInt()`: whole numbers keep their low 32 bits, others are cut to an Int
fn number_to_int(n: &serde_json::Number) -> i32 {
    match n.as_i64() {
        Some(i) => i as i32,
        None => n.as_f64().map_or(0, |d| d as i32),
    }
}

/// `value` as org.json's `toString()` writes it: compact, strings escaped as [`bank_reader::quote`].
pub fn write_json(value: &Json, out: &mut String) {
    match value {
        Json::String(s) => out.push_str(&org_json::quote(s)),
        Json::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Json::Object(map) => write_object(map, out),
        other => out.push_str(&other.to_string()),
    }
}

fn write_object(map: &Map<String, Json>, out: &mut String) {
    out.push('{');
    for (i, (key, value)) in map.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&org_json::quote(key));
        out.push(':');
        write_json(value, out);
    }
    out.push('}');
}

#[cfg(test)]
#[path = "yomitan_tests.rs"]
mod tests;
