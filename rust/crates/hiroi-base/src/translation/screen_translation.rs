//! Port of the Kotlin core's `translation/ScreenTranslation.kt`.
//!
//! The overlay's Translate, as Google Lens has it: every box's text translated and drawn where it
//! is. What's sent of a box, and a translation shared out over boxes joined by hand that are apart.

use std::sync::LazyLock;

use regex::Regex;

/// Java's `\s+`: ASCII whitespace only (Rust's `\s` would take U+3000 too)
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\n\x0B\x0C\r]+").unwrap());

/// Kotlin's `lines()`: split at \r\n, \n and \r
pub(crate) fn kotlin_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').flat_map(|l| l.strip_suffix('\r').unwrap_or(l).split('\r'))
}

/// `text` as one piece to translate: its lines run on, as a paragraph or speech bubble does,
/// with a space between only where a side isn't Japanese or Chinese (which have none), and
/// runs of spaces as one.
pub fn source(text: &str) -> String {
    let mut out = String::new();
    for line in kotlin_lines(text)
        .map(|l| SPACES.replace_all(l.trim(), " ").into_owned())
        .filter(|l| !l.is_empty())
    {
        if let (Some(last), Some(first)) = (out.chars().last(), line.chars().next())
            && !(unspaced(last) && unspaced(first))
        {
            out.push(' ');
        }
        out.push_str(&line);
    }
    out
}

/// `translation` in as many pieces as there are `weights`, each about its weight's share of it
/// (boxes joined by hand that are apart: each gets as much as its text is of theirs). Cut
/// between words, or between characters in Chinese, which has no spaces; no piece is empty
/// while there are words enough, and none has spaces at its ends.
pub fn split(translation: &str, weights: &[i32]) -> Vec<String> {
    let text: Vec<char> = translation.trim().chars().collect();
    if weights.len() <= 1 {
        return vec![text.iter().collect()];
    }
    let cuts: Vec<usize> = if text.iter().copied().any(unspaced) {
        (1..text.len()).collect()
    } else {
        (1..text.len()).filter(|&i| text[i - 1] == ' ' && text[i] != ' ').collect()
    };
    let piece = |from: usize, to: usize| text[from..to].iter().collect::<String>().trim().to_string();
    let total: i32 = weights.iter().map(|&w| w.max(0)).sum();
    let last = weights.len() - 1;
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut share = 0;
    for k in 0..last {
        share += weights[k].max(0);
        let target = if total > 0 {
            text.len() as f32 * share as f32 / total as f32
        } else {
            text.len() as f32 * (k as f32 + 1.0) / weights.len() as f32
        };
        // Leaving a cut for each piece still to come, where there are enough
        let after: Vec<usize> = cuts.iter().copied().filter(|&c| c > start).collect();
        let to_come = last - k - 1;
        let usable = if after.len() > to_come {
            &after[..after.len() - to_come]
        } else {
            &after[..]
        };
        // The first of the nearest, as minByOrNull
        let mut cut = text.len();
        let mut best = f32::INFINITY;
        for &c in usable {
            let distance = (c as f32 - target).abs();
            if distance < best {
                best = distance;
                cut = c;
            }
        }
        pieces.push(piece(start, cut));
        start = cut;
    }
    pieces.push(piece(start, text.len()));
    pieces
}

/// Written without spaces between words: CJK's scripts and punctuation, and full-width forms
fn unspaced(c: char) -> bool {
    matches!(u32::from(c), 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

#[cfg(test)]
#[path = "screen_translation_tests.rs"]
mod tests;
