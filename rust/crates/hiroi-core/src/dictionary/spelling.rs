//! Port of the Kotlin core's `dictionary/Spelling.kt`.
//!
//! Spellings near a mistyped one, for searches that find nothing as typed.

use indexmap::IndexSet;

/// Every spelling one edit from `word` in lowercase letters: a letter left out, one more
/// put in, one changed, or two next to each other swapped (hosue → house). `word` itself isn't.
pub fn edits(word: &str) -> IndexSet<String> {
    let chars: Vec<char> = word.chars().collect();
    let n = chars.len();
    let mut out = IndexSet::new();
    let join = |parts: &[&[char]]| -> String { parts.iter().flat_map(|p| p.iter()).collect() };
    for i in 0..n {
        out.insert(join(&[&chars[..i], &chars[i + 1..]]));
        if i + 1 < n && chars[i] != chars[i + 1] {
            out.insert(join(&[&chars[..i], &[chars[i + 1], chars[i]], &chars[i + 2..]]));
        }
        for c in 'a'..='z' {
            if c != chars[i] {
                out.insert(join(&[&chars[..i], &[c], &chars[i + 1..]]));
            }
        }
    }
    for i in 0..=n {
        for c in 'a'..='z' {
            out.insert(join(&[&chars[..i], &[c], &chars[i..]]));
        }
    }
    out.shift_remove(word);
    out
}

#[cfg(test)]
#[path = "spelling_tests.rs"]
mod tests;
