//! Port of the Kotlin core's `FieldCursor.kt`.
//!
//! Where the overlay starts in the field being typed in: the word the cursor is in. Positions are
//! char indices.

use std::ops::RangeInclusive;

use crate::japanese::japanese;

/// The character of `text` the `cursor` is at: the one after it, as a cursor put at a word's
/// start or in it is; at the end of the text, or before what isn't Japanese, the one before it,
/// as when typing. None if neither is Japanese.
pub fn character(text: &str, cursor: usize) -> Option<usize> {
    let chars: Vec<char> = text.chars().collect();
    if cursor > chars.len() {
        return None;
    }
    if cursor < chars.len() && japanese::is_japanese(chars[cursor]) {
        return Some(cursor);
    }
    if cursor > 0 && japanese::is_japanese(chars[cursor - 1]) {
        return Some(cursor - 1);
    }
    None
}

/// Where the word `character` is in starts, of `words` (as [ScreenWords](crate::screen_words::ScreenWords) has them); `character` if it's in none
pub fn word_start(words: &[RangeInclusive<usize>], character: usize) -> usize {
    words.iter().find(|w| w.contains(&character)).map_or(character, |w| *w.start())
}

#[cfg(test)]
#[path = "field_cursor_tests.rs"]
mod tests;
