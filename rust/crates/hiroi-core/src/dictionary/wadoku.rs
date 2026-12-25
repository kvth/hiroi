//! 和独大辞典's (Wadoku's) definitions in short, for the word in short.
//!
//! Wadoku writes a word's whole entry as one text: a head with its romaji, its spellings and
//! its word class, its meanings, and then its compounds (△ ▽), examples (◇ ►), derived forms
//! (~ suru ～する) and sayings (★), each on lines of their own:
//!
//! ```text
//! ki·chō 記帳 n. die Eintragung, die Registrierung.
//! △ ～係 ~gakari der Buchhalter
//! ~ suru ～する v.t. eintragen, verzeichnen, registrieren, erfassen.
//! ```
//!
//! A word with several meanings numbers them: (1) after the head, (2), (3)… at the start of
//! lines of their own, with its compounds and examples between them.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

/// Wadoku's title
const TITLE: &str = "和独大辞典";

/// Word classes after the spellings: n., v.t., v.i., adj., na-adj., na-no-adj., phr.… (v. t.
/// with a thin space is two)
static WORD_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:[a-z]+-)*adj|n|v|v\.[it]|[it]|adv|phr|interj|pron|attr|konj|num|postp|emph|part|suff|präf)\.$").unwrap()
});

/// The first meaning's number in the head (inu 犬・狗 (i) n. (1) der Hund), or in a derived form's (~ suru ～する v.t. (1) …)
static FIRST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\s)\(1\)\s+").unwrap());

/// A meaning's number at the start of a line: (2) fig. der Spitzel
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\((\d+)\)\s+").unwrap());

/// What starts another part of the entry, whose meanings aren't the word's: another word class
/// ((ii) {犬} präf.), the sayings (★)
static OTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\((?:i{1,3}|iv|vi?)\)\s|★)").unwrap());

/// A reference to another word, by its romaji and spellings: → iku 行く, = burandē ブランデー,
/// → s.v. ji 地, kurz f. → inu·omono, inu·ōmono 犬追物
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"([→=])\s+(?:s\.\s?v\.\s+)?((?:[a-zāīūēōŏ·'’-]+,?\s+)*)([^\s,;]*[\x{3000}-\x{30ff}\x{3400}-\x{9fff}\x{ff00}-\x{ffef}\x{20000}-\x{3ffff}][^\s,;]*)",
    )
    .unwrap()
});

/// How a meaning is marked as old, colloquial, figurative…, before it: fig. der Spitzel, sl. der Bulle
const REGISTERS: [&str; 15] = [
    "fig.",
    "obs.",
    "ugs.",
    "sl.",
    "pej.",
    "allg.",
    "dial.",
    "insb.",
    "volkstüml.",
    "scherzh.",
    "bes.",
    "geh.",
    "vulg.",
    "poet.",
    "übertr.",
];

/// A noun's gender or number after it: die Ausgaben fpl
const GRAMMAR: [&str; 7] = ["m", "f", "n", "pl", "mpl", "fpl", "npl"];

const OPENING: &str = "(〔‹";
const CLOSING: &str = ")〕›";

/// Whether the dictionary titled `title` is Wadoku
pub fn is(title: &str) -> bool {
    title.contains(TITLE)
}

/// The first gloss of each of the word's meanings in `glossary` (a term bank row's JSON array),
/// without the head's romaji, spellings and word class, notes in brackets, compounds and
/// examples: 犬's "der Hund", "der Spitzel", "kurz f. → 犬追物". A reference to another word is
/// that word (→ 行く), or its romaji where it's spelt as `headword` is, the reading being what
/// it says (減殺 → gen·sai). Empty if the glossary isn't written as Wadoku writes it.
pub fn glosses(glossary: &str, headword: &str) -> Vec<String> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(glossary) else {
        return Vec::new();
    };
    let Some(texts) = items.iter().map(Value::as_str).collect::<Option<Vec<_>>>() else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for meaning in meanings(&texts.join("\n")) {
        if let Some(gloss) = first_gloss(meaning, headword)
            && !out.contains(&gloss)
        {
            out.push(gloss);
        }
    }
    out
}

/// The text of each of the word's meanings, in their order: the first after the head, the
/// others on lines numbered in turn until another part of the entry starts
fn meanings(text: &str) -> Vec<&str> {
    let mut lines = text.split('\n');
    let Some(head) = lines.next() else { return Vec::new() };
    let Some(rest) = after_head(head) else { return Vec::new() };
    // From (1) on, if it's the meaning's and not a reference's: → hakama 袴 (1)
    let first = match FIRST.find(rest) {
        Some(number) if !rest[..number.start()].contains(['→', '=']) => &rest[number.end()..],
        _ => rest,
    };
    let mut out = vec![first];
    for line in lines {
        // A derived form with meanings of its own: ~ suru ～する v.t. (1) …
        if OTHER.is_match(line) || (line.starts_with('~') && FIRST.is_match(line)) {
            break;
        }
        let Some(number) = NUMBERED.captures(line) else { continue };
        if number[1].parse::<usize>() != Ok(out.len() + 1) {
            break;
        }
        out.push(&line[number.get(0).unwrap().end()..]);
    }
    out
}

/// The head's line from its first meaning on: after the romaji (which can be several words,
/// itsu made), the spellings (with a reading in brackets: ＯＳＩ （オー・エス・アイ）) and the
/// word classes; from the reference on if it's one (yuku 行く・往く → iku 行く, OSI → ō·esu·ai ＯＳＩ).
/// None without spellings.
fn after_head(head: &str) -> Option<&str> {
    let offset = |word: &str| word.as_ptr() as usize - head.as_ptr() as usize;
    let words: Vec<&str> = head.split_whitespace().collect();
    let spelling = words.iter().position(|w| w.chars().any(japanese))?;
    if let Some(reference) = words[..spelling].iter().find(|w| **w == "→" || **w == "=") {
        return Some(&head[offset(reference)..]);
    }
    let rest = words[spelling..]
        .iter()
        .skip_while(|w| w.chars().any(japanese))
        .find(|w| !WORD_CLASS.is_match(w) && **w != "/" && **w != "(i)");
    Some(rest.map_or("", |w| &head[offset(w)..]))
}

/// The first gloss in `meaning` that's left with words once its notes are gone
fn first_gloss(meaning: &str, headword: &str) -> Option<String> {
    let text = unbracketed(meaning);
    // A bracket the dictionary didn't close: (die feine Kochkunst, die Haute Cuisine
    let chars: Vec<char> = text.trim_start().chars().collect();
    let unclosed = chars.first().is_some_and(|c| OPENING.contains(*c)) && closing(&chars, 0).is_none();
    let text = if unclosed { chars[1..].iter().collect() } else { text };
    let text = REFERENCE.replace_all(&text, |c: &Captures| {
        let spelling: String = c[3].chars().filter(|ch| *ch != '〔' && *ch != '〕').collect();
        let spelling = spelling.trim_end_matches('.');
        let romaji = c[2].trim().trim_end_matches(',');
        if spelling == headword && !romaji.is_empty() {
            format!("{} {}", &c[1], romaji.rsplit(", ").next().unwrap_or(romaji))
        } else {
            format!("{} {}", &c[1], spelling)
        }
    });
    split(&text).into_iter().map(gloss).find(|g| !g.is_empty())
}

/// A gloss without its marks of register (fig.), a noun's gender (fpl), numbers of notes ([1]),
/// the full stop at the end and soft hyphens
fn gloss(text: &str) -> String {
    let text = text.replace('\u{ad}', "");
    let text = text.trim().trim_end_matches('.').trim();
    let mut words: Vec<&str> = text.split_whitespace().collect();
    while words.first().is_some_and(|w| REGISTERS.contains(w)) {
        words.remove(0);
    }
    words.retain(|w| !GRAMMAR.contains(w) && !note_number(w));
    words.join(" ")
}

/// [1], [2]…, as Wadoku numbers a meaning's notes
fn note_number(word: &str) -> bool {
    word.strip_prefix('[')
        .and_then(|w| w.strip_suffix(']'))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// `text` split at its commas and semicolons, not those in brackets: die Probefahrt, die
/// Testfahrt; (auf e-m Pferd) der Proberitt
fn split(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if OPENING.contains(c) {
            depth += 1;
        } else if CLOSING.contains(c) {
            depth -= 1;
        } else if depth <= 0 && (c == ',' || c == ';') && chars.peek().is_none_or(|(_, n)| n.is_whitespace()) {
            out.push(&text[start..i]);
            start = i + c.len_utf8();
        }
    }
    out.push(&text[start..]);
    out
}

/// `text` without the notes in brackets that stand by themselves, with spaces or punctuation
/// around them: (zool), (tabenai, tabeta), 〔ugs.〕, ‹Spannung, Energie›. Those that are part of
/// a word stay: die (Un-)Kosten, das Trap(schießen).
fn unbracketed(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if OPENING.contains(c)
            && (i == 0 || chars[i - 1].is_whitespace())
            && let Some(end) = closing(&chars, i)
            && chars.get(end + 1).is_none_or(|n| n.is_whitespace() || ",;.:".contains(*n))
        {
            i = end + 1;
            // One space between the words on either side
            while chars.get(i).is_some_and(|n| n.is_whitespace()) && (out.is_empty() || out.ends_with(char::is_whitespace)) {
                i += 1;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Where the bracket opened at `open` closes, those in it counted; None if it doesn't
fn closing(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in chars.iter().enumerate().skip(open) {
        if OPENING.contains(*c) {
            depth += 1;
        } else if CLOSING.contains(*c) {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// Kana, kanji (𩸽 too), Japanese punctuation and full-width letters, as spellings are written
fn japanese(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

#[cfg(test)]
#[path = "wadoku_tests.rs"]
mod tests;
