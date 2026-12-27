//! Port of the Kotlin core's `anki/StyleDedup.kt`.
//!
//! Takes the dictionaries' stylesheets out of a card's fields, as anki-yomitan-css-dedup does for
//! existing notes (a port of its dedup.py): Yomitan's templates copy each dictionary's whole
//! stylesheet into every glossary field. The rules limited to one dictionary (every selector has
//! `[data-dictionary="…"]`) go once into the note type's Styling instead, between the same markers
//! the add-on uses ([section]), so the two share that section. All other rules (Yomitan's compact
//! glossary rules, which match every glossary on a card) stay in the field as a small `<style>`.

use std::collections::HashSet;
use std::fmt::Write;
use std::sync::LazyLock;

use indexmap::{IndexMap, IndexSet};
use regex::{Captures, Regex};
use sha1::{Digest, Sha1};

pub const SHEETS_BEGIN: &str = "/* BEGIN yomitan-dictionary-styles (generated, do not edit) */";
pub const SHEETS_END: &str = "/* END yomitan-dictionary-styles */";

static STYLE_BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)(<style[^>]*>)(.*?)(</style>)").unwrap());
static DICTIONARY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"data-dictionary="([^"]+)""#).unwrap());
static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
static NEGATING_PSEUDO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r":(?:not|is|where)\((?:[^()]|\([^()]*\))*\)").unwrap());
static SHEET_MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/\* yomitan-sheet: (.*?) \*/\n?").unwrap());

/// A field without the dictionary-limited rules of its `<style>` blocks, and those rules (a stylesheet per block).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub text: String,
    pub moved: Vec<String>,
}

/// Java's `\s+` split, empty parts left out, joined by single spaces
fn normalize_spaces(s: &str) -> String {
    s.split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r']).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Takes the rules limited to a dictionary out of `text`'s `<style>` blocks. A block keeps its
/// other rules (each one once per field); a block without any such rule stays as it is.
pub fn field(text: &str) -> Field {
    let mut moved = Vec::new();
    let mut kept: HashSet<String> = HashSet::new();
    let out = STYLE_BLOCK.replace_all(text, |m: &Captures| {
        let (scoped, rest) = split_sheet(&m[2]);
        if scoped.is_empty() {
            return m[0].to_string();
        }
        moved.push(scoped);
        let new: Vec<String> = rest.into_iter().filter(|r| kept.insert(normalize_spaces(r))).collect();
        if new.is_empty() { String::new() } else { format!("{}{}{}", &m[1], new.join("\n"), &m[3]) }
    });
    Field { text: out.into_owned(), moved }
}

/// The dictionary a moved stylesheet is for; one stylesheet is kept per dictionary.
pub fn sheet_key(sheet: &str) -> String {
    if let Some(m) = DICTIONARY.captures(sheet) {
        return unescape(&m[1]);
    }
    let mut hex = String::new();
    for b in Sha1::digest(sheet.as_bytes()) {
        let _ = write!(hex, "{b:02x}");
    }
    format!("sha1:{}", &hex[..12])
}

/// The note type's Styling section with `sheets` (by [sheet_key]), in the add-on's format.
pub fn section(sheets: &IndexMap<String, String>) -> String {
    let mut out = String::new();
    out.push_str(SHEETS_BEGIN);
    out.push('\n');
    for (key, sheet) in sheets {
        let _ = writeln!(out, "/* yomitan-sheet: {key} */\n{sheet}");
    }
    out.push_str(SHEETS_END);
    out
}

/// The note type's Styling `css` with `sheets` in its section: added to the sheets already
/// there (the add-on's, or those of cards made elsewhere), a dictionary's replacing its old
/// one; a new section goes at the end. The rest of the Styling stays as it is.
pub fn with_sheets(css: &str, sheets: &IndexMap<String, String>) -> String {
    if sheets.is_empty() {
        return css.to_string();
    }
    let begin = css.find(SHEETS_BEGIN);
    let end = begin.and_then(|b| css[b..].find(SHEETS_END).map(|e| b + e));
    let (Some(begin), Some(end)) = (begin, end) else {
        return if css.trim().is_empty() {
            section(sheets)
        } else {
            format!("{}\n\n{}", css.trim_end(), section(sheets))
        };
    };
    let body = &css[begin + SHEETS_BEGIN.len()..end];
    let markers: Vec<Captures> = SHEET_MARKER.captures_iter(body).collect();
    // Anything before the first sheet's marker, kept at the start of the section
    let before = body[..markers.first().map_or(body.len(), |m| m.get(0).unwrap().start())].trim();
    let mut merged: IndexMap<String, String> = IndexMap::new();
    for (i, m) in markers.iter().enumerate() {
        let from = m.get(0).unwrap().end();
        let to = markers.get(i + 1).map_or(body.len(), |n| n.get(0).unwrap().start());
        merged.insert(m[1].to_string(), body[from..to].trim_matches('\n').to_string());
    }
    for (key, sheet) in sheets {
        merged.insert(key.clone(), sheet.clone());
    }
    let mut section = section(&merged);
    if !before.is_empty() {
        section = section.replacen(&format!("{SHEETS_BEGIN}\n"), &format!("{SHEETS_BEGIN}\n{before}\n"), 1);
    }
    format!("{}{}{}", &css[..begin], section, &css[end + SHEETS_END.len()..])
}

/// A stylesheet split into the rules limited to a dictionary (to move, as one sheet) and the rest.
pub fn split_sheet(css: &str) -> (String, Vec<String>) {
    let mut scoped = Vec::new();
    let mut rest = Vec::new();
    for chunk in top_level_chunks(css) {
        if dictionary_scoped(&chunk) {
            scoped.push(chunk.raw);
        } else {
            rest.push(chunk.raw);
        }
    }
    (scoped.join("\n"), rest)
}

/// A top-level piece of a stylesheet: a rule, or anything else (a statement, junk).
struct Chunk {
    raw: String,
    selector: Option<String>,
    body: Option<String>,
}

fn top_level_chunks(text: &str) -> Vec<Chunk> {
    let css: Vec<char> = COMMENT.replace_all(text, "").chars().collect();
    let sub = |from: usize, to: usize| css[from..to].iter().collect::<String>();
    let mut chunks = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let mut body_start = 0;
    let mut quote: Option<char> = None;
    let mut selector = String::new();
    for (i, &c) in css.iter().enumerate() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '{' {
            if depth == 0 {
                selector = sub(start, i).trim().to_string();
                body_start = i + 1;
            }
            depth += 1;
        } else if c == '}' && depth > 0 {
            depth -= 1;
            if depth == 0 {
                chunks.push(Chunk {
                    raw: sub(start, i + 1).trim().to_string(),
                    selector: Some(selector.clone()),
                    body: Some(sub(body_start, i)),
                });
                start = i + 1;
            }
        } else if c == ';' && depth == 0 {
            if !sub(start, i).trim().is_empty() {
                chunks.push(Chunk { raw: sub(start, i + 1).trim().to_string(), selector: None, body: None });
            }
            start = i + 1;
        }
    }
    let tail = sub(start, css.len());
    if !tail.trim().is_empty() {
        chunks.push(Chunk { raw: tail.trim().to_string(), selector: None, body: None });
    }
    chunks
}

/// False for selectors browsers drop, like those broken by Yomitan's stray `<br>`.
fn valid_selector(selector: &str) -> bool {
    let mut quote: Option<char> = None;
    for c in selector.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '<' {
            return false;
        }
    }
    !selector.is_empty()
}

/// Whether the rule can only ever match inside entries of one dictionary.
fn dictionary_scoped(chunk: &Chunk) -> bool {
    let Some(selector) = &chunk.selector else { return false };
    if !valid_selector(selector) {
        return false;
    }
    if selector.starts_with('@') {
        // @media etc.: scoped if everything inside is
        let inner = top_level_chunks(chunk.body.as_deref().unwrap_or(""));
        return !inner.is_empty() && inner.iter().all(dictionary_scoped);
    }
    // A selector list matches if any part does, so only what all parts need counts.
    let parts: Vec<String> = split_selector_list(selector).iter().map(|p| NEGATING_PSEUDO.replace_all(p, "").into_owned()).collect();
    parts
        .iter()
        .map(|part| DICTIONARY.captures_iter(part).map(|m| unescape(&m[1])).collect::<IndexSet<String>>())
        .reduce(|a, b| a.intersection(&b).cloned().collect())
        .is_some_and(|s| !s.is_empty())
}

fn split_selector_list(selector: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut buffer = String::new();
    for c in selector.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut buffer));
                continue;
            }
            _ => {}
        }
        buffer.push(c);
    }
    parts.push(buffer);
    let parts: Vec<String> = parts.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { vec![selector.to_string()] } else { parts }
}

fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

#[cfg(test)]
#[path = "style_dedup_tests.rs"]
mod tests;
