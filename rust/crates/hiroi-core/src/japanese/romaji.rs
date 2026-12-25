//! Port of the Kotlin core's `japanese/Romaji.kt`.
//!
//! Romaji to kana as Japanese keyboards and Yomitan's search box (wanakana) convert it: Hepburn
//! and kunrei spellings (shi/si, tsu/tu, chi/ti, ja/zya), double consonants as っ (kitte, matcha),
//! n as ん before a consonant, at the end, or written nn / n', small kana with x or l (xtsu, la),
//! and - as ー. Lower case gives hiragana, upper case katakana. Everything else stays as it is,
//! including letters that don't form a syllable (yet).

use std::collections::HashMap;
use std::sync::LazyLock;

use super::japanese;

static TABLE: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut table = HashMap::new();
    let vowels = ['a', 'i', 'u', 'e', 'o'];
    let mut row = |consonant: &str, kana: &str| {
        for (k, v) in kana.split(' ').zip(vowels) {
            if k != "-" {
                table.insert(format!("{consonant}{v}"), k.to_string());
            }
        }
    };
    row("", "あ い う え お");
    row("k", "か き く け こ");
    row("g", "が ぎ ぐ げ ご");
    row("s", "さ し す せ そ");
    row("z", "ざ じ ず ぜ ぞ");
    row("t", "た ち つ て と");
    row("d", "だ ぢ づ で ど");
    row("n", "な に ぬ ね の");
    row("h", "は ひ ふ へ ほ");
    row("b", "ば び ぶ べ ぼ");
    row("p", "ぱ ぴ ぷ ぺ ぽ");
    row("m", "ま み む め も");
    row("y", "や い ゆ いぇ よ");
    row("r", "ら り る れ ろ");
    row("l", "ぁ ぃ ぅ ぇ ぉ");
    row("x", "ぁ ぃ ぅ ぇ ぉ");
    row("w", "わ うぃ う うぇ を");
    row("f", "ふぁ ふぃ ふ ふぇ ふぉ");
    row("v", "ゔぁ ゔぃ ゔ ゔぇ ゔぉ");
    row("j", "じゃ じ じゅ じぇ じょ");
    row("q", "くぁ くぃ く くぇ くぉ");
    row("sh", "しゃ し しゅ しぇ しょ");
    row("ch", "ちゃ ち ちゅ ちぇ ちょ");
    row("ts", "つぁ つぃ つ つぇ つぉ");
    row("th", "てゃ てぃ てゅ てぇ てょ");
    row("dh", "でゃ でぃ でゅ でぇ でょ");
    row("wh", "うぁ うぃ う うぇ うぉ");
    // Contracted sounds: kya, sya, zya, jya, cya, tya, ...
    let small = [('a', "ゃ"), ('u', "ゅ"), ('o', "ょ"), ('e', "ぇ"), ('i', "ぃ")];
    let stems = [
        ("k", "き"),
        ("g", "ぎ"),
        ("s", "し"),
        ("z", "じ"),
        ("j", "じ"),
        ("c", "ち"),
        ("t", "ち"),
        ("d", "ぢ"),
        ("n", "に"),
        ("h", "ひ"),
        ("b", "び"),
        ("p", "ぴ"),
        ("m", "み"),
        ("r", "り"),
        ("v", "ゔ"),
        ("f", "ふ"),
    ];
    for (c, kana) in stems {
        for (v, s) in small {
            table.entry(format!("{c}y{v}")).or_insert_with(|| format!("{kana}{s}"));
        }
    }
    for (key, kana) in [
        ("si", "し"),
        ("ti", "ち"),
        ("tu", "つ"),
        ("hu", "ふ"),
        ("zi", "じ"),
        ("di", "ぢ"),
        ("du", "づ"),
        ("ca", "か"),
        ("cu", "く"),
        ("co", "こ"),
        ("xtu", "っ"),
        ("ltu", "っ"),
        ("xtsu", "っ"),
        ("ltsu", "っ"),
        ("xya", "ゃ"),
        ("lya", "ゃ"),
        ("xyu", "ゅ"),
        ("lyu", "ゅ"),
        ("xyo", "ょ"),
        ("lyo", "ょ"),
        ("xwa", "ゎ"),
        ("lwa", "ゎ"),
        ("xka", "ゕ"),
        ("xke", "ゖ"),
    ] {
        table.insert(key.to_string(), kana.to_string());
    }
    table
});

const MAX_KEY: usize = 4;

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'i' | 'u' | 'e' | 'o')
}

/// True if `text` has letters that [`to_kana`] would convert.
pub fn has_romaji(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_alphabetic())
}

pub fn to_kana(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if !c.is_ascii_alphabetic() {
            // Long vowel mark after kana: ra-men
            out.push(if c == '-' && out.chars().next_back().is_some_and(is_kana) {
                'ー'
            } else {
                c
            });
            i += 1;
            continue;
        }
        let lower = c.to_ascii_lowercase();
        let at = |j: usize| chars.get(j).copied();
        let next = at(i + 1).filter(char::is_ascii_alphabetic).map(|n| n.to_ascii_lowercase());
        // The longest key the letters from i are, without allocating
        let mut key = [0u8; MAX_KEY];
        let letters = chars[i..].iter().take(MAX_KEY).take_while(|c| c.is_ascii_alphabetic()).count();
        for (k, ch) in key.iter_mut().zip(&chars[i..i + letters]) {
            *k = ch.to_ascii_lowercase() as u8;
        }
        let found = (1..=letters).rev().find_map(|n| {
            let key = std::str::from_utf8(&key[..n]).expect("ASCII");
            TABLE.get(key).map(|kana| (kana.as_str(), n))
        });
        let (kana, length) = if lower == 'n' && next == Some('n') {
            // nn / n' / n before a consonant or at the end: ん. "nn" before a vowel is ん + n (konnichiha).
            let third = at(i + 2).map(|t| t.to_lowercase().next().unwrap_or(t));
            ("ん", if third.is_some_and(|t| is_vowel(t) || t == 'y') { 1 } else { 2 })
        } else if lower == 'n' && at(i + 1) == Some('\'') {
            ("ん", 2)
        } else if let Some(found) = found {
            found
        } else if lower == 'n' && next.is_none_or(|n| !is_vowel(n) && n != 'y') {
            ("ん", 1)
        } else if let Some(next) = next
            && !is_vowel(lower)
            && (next == lower || (lower == 't' && next == 'c'))
        {
            // Double consonants: kitte, matcha (tch), maccha
            ("っ", 1)
        } else {
            out.push(c);
            i += 1;
            continue;
        };
        if c.is_ascii_uppercase() {
            out.push_str(&japanese::to_katakana(kana))
        } else {
            out.push_str(kana)
        }
        i += length;
    }
    out
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='ヿ')
}

#[cfg(test)]
#[path = "romaji_tests.rs"]
mod tests;
