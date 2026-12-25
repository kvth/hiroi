//! Port of the Kotlin core's `dictionary/Meanings.kt`.
//!
//! The words of a dictionary's definitions, for finding its terms by meaning: "eat" finds
//! 食べる in an English dictionary, "essen" in a German one. Languages aren't told apart: every
//! word of the definitions is lowercased and stripped of accents (für → fur, Straße → strasse),
//! the same for what's searched for.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use unicode_normalization::char::decompose_compatible;

use crate::org_json::opt_string;

/// Structured content's lists of glosses: Jitendex's and JMdict's "glossary", Wiktionary's "glosses"
const GLOSS_LISTS: [&str; 2] = ["glossary", "glosses"];

/// What's around the glosses in structured content, which isn't searched: examples, notes, forms, links…
const ASIDES: [&str; 11] = [
    "example",
    "note",
    "attribution",
    "backlink",
    "forms",
    "ref",
    "info",
    "Etymology",
    "Grammar",
    "preamble",
    "synonym",
];

/// Longer words are links and such
const LONGEST_WORD: usize = 40;

const BLOCKS: [&str; 9] = ["div", "p", "ul", "ol", "li", "table", "tr", "details", "summary"];

/// The glosses of `glossary` (a term bank row's JSON array), in their order: in structured
/// content the items of its gloss lists if it has any, else each line of its text; each line of
/// a text definition.
pub fn glosses(glossary: &str) -> Vec<String> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(glossary) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in &items {
        match item {
            Value::String(text) => lines(text, &mut out),
            Value::Object(_) => match opt_string(item, "type").as_str() {
                "text" => lines(&opt_string(item, "text"), &mut out),
                "structured-content" => {
                    let before = out.len();
                    listed(item.get("content"), &mut out);
                    if out.len() == before {
                        let mut text_of = String::new();
                        text(item.get("content"), &mut text_of);
                        lines(&text_of, &mut out);
                    }
                }
                _ => {}
            },
            // [term, [rules]]: an inflection of another term, nothing to search
            _ => {}
        }
    }
    out
}

fn lines(text: &str, out: &mut Vec<String>) {
    for line in text.split('\n') {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_string());
        }
    }
}

/// The `data.content` of a node, if its `data` is an object (org.json's optJSONObject("data")?.optString("content"))
fn data_content(node: &Value) -> Option<String> {
    node.get("data").filter(|d| d.is_object()).map(|d| opt_string(d, "content"))
}

fn aside(node: &Value) -> bool {
    let content = data_content(node).unwrap_or_default();
    ASIDES.iter().any(|a| content.contains(a))
}

/// Adds the items of the gloss lists under `node`, each one gloss
fn listed(node: Option<&Value>, out: &mut Vec<String>) {
    match node {
        Some(Value::Array(a)) => {
            for child in a {
                listed(Some(child), out);
            }
        }
        Some(node @ Value::Object(_)) => {
            if data_content(node).is_some_and(|c| GLOSS_LISTS.contains(&c.as_str())) {
                let items: Vec<Option<&Value>> = match node.get("content") {
                    Some(Value::Array(a)) => a.iter().map(Some).collect(),
                    other => vec![other],
                };
                for item in items {
                    let mut gloss = String::new();
                    text(item, &mut gloss);
                    let gloss = gloss.replace('\n', " ");
                    let gloss = gloss.trim();
                    if !gloss.is_empty() {
                        out.push(gloss.to_string());
                    }
                }
            } else if !aside(node) {
                listed(node.get("content"), out);
            }
        }
        _ => {}
    }
}

/// The text under `node`, without ruby readings, images and asides; block elements on lines of their own
fn text(node: Option<&Value>, out: &mut String) {
    match node {
        Some(Value::String(s)) => out.push_str(s),
        Some(Value::Array(a)) => {
            for child in a {
                text(Some(child), out);
            }
        }
        Some(node @ Value::Object(_)) => {
            let tag = opt_string(node, "tag");
            if tag == "rt" || tag == "rp" || tag == "img" || aside(node) {
                return;
            }
            if tag == "br" {
                out.push('\n');
            }
            let block = BLOCKS.contains(&tag.as_str());
            if block {
                out.push('\n');
            }
            text(node.get("content"), out);
            if block {
                out.push('\n');
            } else if tag == "td" || tag == "th" {
                out.push(' ');
            }
        }
        _ => {}
    }
}

/// The words of `text` as they're searched: lowercase, without accents (ß as ss), runs of
/// Latin letters and digits; anything else (Japanese, punctuation) separates them. ASCII is
/// taken as it is and Japanese skipped without looking further: definitions are long and many.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    // In UTF-16 units, as Kotlin's length: folded text is letters of the BMP, so it's its chars
    let mut length = 0usize;
    let mut end = |word: &mut String, length: &mut usize| {
        if !word.is_empty() && *length <= LONGEST_WORD {
            out.push(word.clone());
        }
        word.clear();
        *length = 0;
    };
    for c in text.chars() {
        match c {
            'a'..='z' | '0'..='9' => {
                word.push(c);
                length += 1;
            }
            'A'..='Z' => {
                word.push(c.to_ascii_lowercase());
                length += 1;
            }
            '\0'..='\u{7f}' => end(&mut word, &mut length),
            // CJK, kana and the rest up to the full-width forms, surrogates (𠮟): never Latin
            '\u{2E80}'..='\u{FEFF}' => end(&mut word, &mut length),
            _ if u32::from(c) > 0xffff => end(&mut word, &mut length),
            _ => {
                let added = with_folded(c, |folded| {
                    word.push_str(folded);
                    folded.chars().count()
                });
                if added == 0 {
                    end(&mut word, &mut length);
                } else {
                    length += added;
                }
            }
        }
    }
    end(&mut word, &mut length);
    out
}

thread_local! {
    /// Each character's [folded] form, once worked out ("" if it's no part of a word)
    static FOLDED: RefCell<HashMap<char, Box<str>>> = RefCell::new(HashMap::new());
}

/// Calls `each` with what's left of `c` without its accents, lowercase
fn with_folded<T>(c: char, each: impl FnOnce(&str) -> T) -> T {
    FOLDED.with(|cache| {
        let mut cache = cache.borrow_mut();
        let folded = cache.entry(c).or_insert_with(|| folded(c).into_boxed_str());
        each(folded)
    })
}

static NON_SPACING_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{Mn}$").unwrap());
static LATIN_LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}&&\p{Latin}]$").unwrap());
static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{L}$").unwrap());

fn is(regex: &Regex, c: char) -> bool {
    regex.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Java's `Character.toLowerCase(char)`: the simple mapping, one char to one
fn lowercase_char(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// `c` without its accents, lowercase (ß as ss); "" if it's no Latin letter or digit
fn folded(c: char) -> String {
    let mut out = String::new();
    let mut stop = false;
    decompose_compatible(c, |d| {
        if stop {
            return;
        }
        let lower = lowercase_char(d);
        if is(&NON_SPACING_MARK, d) {
        } else if lower == 'ß' {
            out.push_str("ss");
        } else if lower.is_ascii_lowercase() || lower.is_ascii_digit() || (u32::from(lower) <= 0xffff && is(&LATIN_LETTER, lower)) {
            out.push(lower);
        } else {
            stop = true;
        }
    });
    out
}

/// Whether a dictionary's definitions are in a language of Latin letters, as its index.json
/// says (`target_language`) or, if it doesn't, as at least half of the letters of the glosses of
/// `sample` (some of its glossaries) are: English, German… not Japanese.
pub fn in_latin_letters(target_language: Option<&str>, sample: &[impl AsRef<str>]) -> bool {
    if let Some(language) = target_language.filter(|l| !l.is_empty()) {
        let language = language.to_lowercase();
        let code = language.split('-').next().unwrap_or("");
        return !CJK.contains(&code);
    }
    let mut latin = 0u64;
    let mut other = 0u64;
    for glossary in sample {
        for gloss in glosses(glossary.as_ref()) {
            for c in gloss.chars() {
                // Kotlin's chars: one beyond the BMP is two surrogates, neither a letter
                if u32::from(c) > 0xffff || !is(&LETTER, c) {
                    continue;
                }
                if is(&LATIN_LETTER, c) {
                    latin += 1;
                } else {
                    other += 1;
                }
            }
        }
    }
    latin > 0 && latin >= other
}

const CJK: [&str; 7] = ["ja", "jpn", "zh", "zho", "chi", "ko", "kor"];

#[cfg(test)]
#[path = "meanings_tests.rs"]
mod tests;
