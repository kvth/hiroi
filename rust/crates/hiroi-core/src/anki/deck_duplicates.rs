//! Port of the Kotlin core's `anki/DeckDuplicates.kt`.
//!
//! The notes in the card format's deck that duplicate each other: the same first field (its text,
//! without HTML or furigana) and, with a [CardFormat::context], the same context; of the format's
//! note type, or of any with [CardFormat::check_all_models], as the duplicate check counts them.
//! What the home screen warns about and lists.

use std::collections::HashSet;
use std::io;

use indexmap::IndexMap;

use crate::anki::anki_backend::{self, AnkiBackend, Note};
use crate::anki::card_edits::context_key;
use crate::anki::card_format::CardFormat;
use crate::anki::furigana::html;

/// The notes with `word` and `context` ("" for none), in the order Anki found them: two or more
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Duplicate {
    pub word: String,
    pub context: String,
    pub ids: Vec<i64>,
}

impl Duplicate {
    pub fn new(word: impl Into<String>, context: impl Into<String>, ids: Vec<i64>) -> Self {
        Duplicate { word: word.into(), context: context.into(), ids }
    }
}

/// Notes per notesInfo request: a deck can have thousands
const BATCH: usize = 500;

/// The format's deck's duplicates, by word (none while the format isn't complete). Asks Anki.
pub async fn find(anki: &impl AnkiBackend, format: &CardFormat) -> io::Result<Vec<Duplicate>> {
    if !format.complete() {
        return Ok(Vec::new());
    }
    let mut query = anki_backend::deck_query(&format.deck);
    if !format.check_all_models {
        query.push_str(&format!(" \"note:{}\"", anki_backend::escape(&format.model)));
    }
    let ids = anki.find_notes(&query).await?;
    if ids.len() < 2 {
        return Ok(Vec::new());
    }
    Ok(of(&anki.notes_info_in_batches(&ids, BATCH).await?, format))
}

/// `notes`' duplicates, by word, then context; a note with an empty first field duplicates none
pub fn of(notes: &[Note], format: &CardFormat) -> Vec<Duplicate> {
    let field = format.context();
    let mut groups: IndexMap<(String, String), Vec<i64>> = IndexMap::new();
    for note in notes {
        let word = anki_backend::field_text(note.fields.values().next().map_or("", String::as_str));
        if word.is_empty() {
            continue;
        }
        let context = field.map(|f| context_key(&html::text(note.fields.get(f).map_or("", String::as_str)))).unwrap_or_default();
        groups.entry((word, context)).or_default().push(note.id);
    }
    let mut out: Vec<Duplicate> =
        groups.into_iter().filter(|(_, ids)| ids.len() > 1).map(|((word, context), ids)| Duplicate { word, context, ids }).collect();
    // Kotlin compares strings by their UTF-16 units
    out.sort_by(|a, b| a.word.encode_utf16().cmp(b.word.encode_utf16()).then_with(|| a.context.encode_utf16().cmp(b.context.encode_utf16())));
    out
}

/// Those of `duplicates` with a note not among `hidden`: new since the warning was hidden
pub fn unseen(duplicates: &[Duplicate], hidden: &HashSet<i64>) -> Vec<Duplicate> {
    duplicates.iter().filter(|d| !d.ids.iter().all(|id| hidden.contains(id))).cloned().collect()
}

#[cfg(test)]
#[path = "deck_duplicates_tests.rs"]
mod tests;
