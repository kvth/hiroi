//! Port of the Kotlin core's `japanese/TextVariants.kt`.
//!
//! The other ways a text may be written in a dictionary, as JL normalizes text for its lookups
//! and Yomitan's text processors vary it. Each step works on what the ones before made:
//! - half-width kana and squared words as they're written in full: ｶﾞｯｺｳ → ガッコウ, ㍿ → 株式会社
//! - Latin letters and digits in either width: Tシャツ ↔ Ｔシャツ
//! - iteration marks spelled out: 人〻 → 人人, いすゞ → いすず, こゝろ → こころ; 〻 as 々, and a
//!   kanji written twice as with 々 (時時 → 時々)
//! - kana in the other script: katakana as hiragana, and kana-only text as katakana (ごみ → ゴミ)
//! - emphatic っ and ー collapsed, as Yomitan does: すっっごーーい → すっごーい, すごい
//! - long vowel marks (ー, 〜) and drawn-out small vowels as the vowel they stand for: セーソー → せいそう

use std::sync::LazyLock;

use indexmap::IndexMap;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfkc_quick};

use super::japanese;

/// `text` as it may be written in a dictionary; `steps`: how many changes made it so (Yomitan sorts by the fewest)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Variant {
    pub text: String,
    pub steps: i32,
}

/// Whether a lookup reads on at `c`: Japanese, or one of the characters only these variants make Japanese of
pub fn scans(c: char) -> bool {
    japanese::is_japanese(c) || is_latin(c) || matches!(c, '㌀'..='㏿' | '㋿' | '〻' | '〜' | '～')
}

/// Latin letters and digits, in either width
pub fn is_latin(c: char) -> bool {
    matches!(c, 'a'..='z' | 'A'..='Z' | '0'..='9' | 'ａ'..='ｚ' | 'Ａ'..='Ｚ' | '０'..='９')
}

/// A step: pushes the variants it makes of a text (those equal to it may be left out)
type Step = fn(&str, &mut Vec<String>);

const STEPS: [Step; 6] = [
    nfkc,
    |s, out| out.push(to_full_width(s)),
    iteration_marks,
    // Katakana only for kana (ごみ → ゴミ): words mixing kanji and katakana are few, and it would double every lookup
    |s, out| {
        out.push(japanese::to_hiragana(s));
        if japanese::is_kana_only(s) {
            out.push(japanese::to_katakana(s));
        }
    },
    |s, out| {
        out.push(collapse_emphatic(s, false));
        out.push(collapse_emphatic(s, true));
    },
    long_vowels,
];

/// `text` as written (0 steps) and its variants, each with the fewest steps that make it
pub fn of(text: &str) -> Vec<Variant> {
    let mut out: IndexMap<String, i32> = IndexMap::new();
    out.insert(text.to_string(), 0);
    let mut made = Vec::new();
    for step in STEPS {
        // The texts there were before this step
        for at in 0..out.len() {
            let (s, &steps) = out.get_index(at).expect("an entry");
            made.clear();
            step(s, &mut made);
            let s = s.clone();
            for variant in made.drain(..) {
                if variant != s && out.get(&variant).is_none_or(|&known| known > steps + 1) {
                    out.insert(variant, steps + 1);
                }
            }
        }
    }
    out.into_iter().map(|(text, steps)| Variant { text, steps }).collect()
}

fn nfkc(s: &str, out: &mut Vec<String>) {
    if is_nfkc_quick(s.chars()) != IsNormalized::Yes {
        out.push(s.nfkc().collect());
    }
}

/// `s` with its Latin letters and digits full-width (Ｔシャツ); the step before makes them half-width
fn to_full_width(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                char::from_u32(c as u32 + ('Ａ' as u32 - 'A' as u32)).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

const EMPHATIC: [char; 3] = ['っ', 'ッ', 'ー'];

/// Yomitan's collapseEmphaticSequences: each run of っ, ッ or ー inside `s` (not at its start or
/// end) as one of them, or none if `full`: すっっごーーい → すっごーい, すごい.
fn collapse_emphatic(s: &str, full: bool) -> String {
    let chars: Vec<char> = s.chars().collect();
    let Some(left) = chars.iter().position(|c| !EMPHATIC.contains(c)) else {
        return s.to_string();
    };
    let right = chars
        .iter()
        .rposition(|c| !EMPHATIC.contains(c))
        .expect("a character that isn't emphatic");
    let mut out = String::with_capacity(s.len());
    out.extend(&chars[..left]);
    let mut collapsing: Option<char> = None;
    for &c in &chars[left..=right] {
        if !EMPHATIC.contains(&c) {
            collapsing = None;
            out.push(c);
        } else if Some(c) != collapsing {
            collapsing = Some(c);
            if !full {
                out.push(c);
            }
        }
    }
    out.extend(&chars[right + 1..]);
    out
}

/// `s` with its iteration marks spelled out, with 〻 as 々, and with kanji written twice as with 々
fn iteration_marks(s: &str, out: &mut Vec<String>) {
    let mut spelled = String::with_capacity(s.len());
    let mut previous: Option<char> = None;
    for c in s.chars() {
        let next = match previous {
            None => c,
            Some(p) if matches!(c, '々' | '〻' | 'ゝ' | 'ヽ') => p,
            Some(p) if matches!(c, 'ゞ' | 'ヾ') => voiced(p).unwrap_or(c),
            Some(_) => c,
        };
        spelled.push(next);
        previous = Some(next);
    }
    let mut doubled = String::with_capacity(s.len());
    let mut last: Option<char> = None;
    for c in s.chars() {
        let next = if japanese::is_kanji(c) && last == Some(c) { '々' } else { c };
        doubled.push(next);
        last = Some(next);
    }
    out.push(spelled);
    out.push(s.replace('〻', "々"));
    out.push(doubled);
}

/// `c` with a dakuten (か → が, う → ゔ), if it takes one
fn voiced(c: char) -> Option<char> {
    unicode_normalization::char::compose(c, '\u{3099}')
}

/// The most long vowels a text may have for them to be read
const MAX_LONG_VOWELS: usize = 3;

/// ～ is ~ once normalized
fn is_long_vowel_mark(c: char) -> bool {
    matches!(c, 'ー' | '〜' | '~')
}

fn small_vowel(c: char) -> Option<char> {
    match c {
        'ぁ' => Some('あ'),
        'ぃ' => Some('い'),
        'ぅ' => Some('う'),
        'ぇ' => Some('え'),
        'ぉ' => Some('お'),
        _ => None,
    }
}

/// An え drawn out is also read い (せい), an お also う (そう)
fn alternative_vowel(c: char) -> Option<char> {
    match c {
        'え' => Some('い'),
        'お' => Some('う'),
        _ => None,
    }
}

/// The vowel each hiragana ends in, by its code from U+3040
static VOWELS: LazyLock<[Option<char>; 0x60]> = LazyLock::new(|| {
    let mut table = [None; 0x60];
    for (vowel, kana) in [
        ('あ', "あかさたなはまらがざだばぱわやぁゃゕゎ"),
        ('い', "いきしちにひみりぎじぢびぴぃ"),
        ('う', "うくすつぬふむるぐずづぶぷゆぅゅゔ"),
        ('え', "えけせてねへめれげぜでべぺぇゖ"),
        ('お', "おこそとのほもろごぞどぼぽをよぉょ"),
    ] {
        for k in kana.chars() {
            table[k as usize - 0x3040] = Some(vowel);
        }
    }
    table
});

fn vowel_of(c: char) -> Option<char> {
    let i = (c as usize).wrapping_sub(0x3040);
    if i < 0x60 { VOWELS[i] } else { None }
}

/// `s` with each long vowel mark, or small vowel drawing out the kana before it (すごぉい), as
/// the vowel it stands for, as JL reads them: a run of them is one vowel, and after an e or o
/// both ways (せー: せえ, せい; そー: そお, そう). Only for hiragana; none for text that starts with
/// one or has more than [`MAX_LONG_VOWELS`] (8 variants).
fn long_vowels(s: &str, variants: &mut Vec<String>) {
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty() || is_long_vowel_mark(chars[0]) {
        return;
    }
    // Most texts have none: look before building anything
    if !chars.iter().any(|&c| is_long_vowel_mark(c) || small_vowel(c).is_some()) {
        return;
    }
    let mut out = vec![String::from(chars[0])];
    let mut count = 0;
    let mut i = 1;
    while i < chars.len() {
        let c = chars[i];
        let vowel = vowel_of(chars[i - 1]);
        let other = vowel.and_then(alternative_vowel);
        let Some(vowel) = vowel.filter(|&v| draws_out(c, v, other)) else {
            out.iter_mut().for_each(|b| b.push(c));
            i += 1;
            continue;
        };
        count += 1;
        if count > MAX_LONG_VOWELS {
            return;
        }
        while i + 1 < chars.len() && draws_out(chars[i + 1], vowel, other) {
            i += 1;
        }
        match other {
            None => out.iter_mut().for_each(|b| b.push(vowel)),
            Some(other) => {
                out = out
                    .into_iter()
                    .flat_map(|b| {
                        let mut with_vowel = b.clone();
                        with_vowel.push(vowel);
                        let mut with_other = b;
                        with_other.push(other);
                        [with_vowel, with_other]
                    })
                    .collect();
            }
        }
        i += 1;
    }
    if count > 0 {
        variants.extend(out);
    }
}

/// Whether `c` draws out a kana ending in `vowel` (or `other`, its other way)
fn draws_out(c: char, vowel: char, other: Option<char>) -> bool {
    is_long_vowel_mark(c) || small_vowel(c).is_some_and(|v| v == vowel || Some(v) == other)
}

#[cfg(test)]
#[path = "text_variants_tests.rs"]
mod tests;
