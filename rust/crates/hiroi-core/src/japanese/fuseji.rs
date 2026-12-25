//! Port of the Kotlin core's `japanese/Fuseji.kt`.
//!
//! Censored characters ("fuseji"): ク○ガキ for クソガキ, ○ね for 死ね, as JL finds them. Each
//! stands for any one character.

/// JL's, and their full-width forms
const CHARS: &str = "○〇◯●⬤◎◉□■×✕◇◆△▲▽▼※*＊#＃";

pub fn is_fuseji(c: char) -> bool {
    CHARS.contains(c)
}

/// Whether `text` is a word with some of it censored: at least as much of it not, so ○○ isn't any two characters
pub fn is_censored(text: &str) -> bool {
    let censored = text.chars().filter(|&c| is_fuseji(c)).count();
    censored > 0 && text.chars().count() - censored >= censored
}

/// Whether `key` is `pattern` with its censored characters as any character
pub fn matches(pattern: &str, key: &str) -> bool {
    key != pattern
        && key.chars().count() == pattern.chars().count()
        && pattern.chars().zip(key.chars()).all(|(p, k)| is_fuseji(p) || p == k)
}

#[cfg(test)]
#[path = "fuseji_tests.rs"]
mod tests;
