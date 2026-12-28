//! Port of the Kotlin core's `anki/DeckDuplicates.kt`.
//!
//! The notes in the card format's deck that duplicate each other: the same first field (its text,
//! without HTML or furigana) and, with a [CardFormat::context], the same context; of the format's
//! note type, or of any with [CardFormat::check_all_models], as the duplicate check counts them.
//! What the home screen warns about and lists.

use std::collections::{HashMap, HashSet};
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

/// Notes per notesInfo request: a deck can have thousands, and a note's fields 50 KB and more
const BATCH: usize = 200;

/// How long the words read are taken as they are where Anki can't tell when notes were edited
const REREAD_MS: i64 = 60 * 60 * 1000;

/// What was read of the deck's notes, so that a later [find] only reads those added or edited
/// since: of each just its word and context, never its other fields
#[derive(Debug, Default)]
pub struct DeckWords {
    /// The search and context field they were read for
    source: (String, Option<String>),
    /// When the first of them was read
    read_at: i64,
    notes: HashMap<i64, NoteWord>,
}

#[derive(Debug)]
struct NoteWord {
    /// None where Anki can't tell
    mod_time: Option<i64>,
    word: String,
    context: String,
}

/// The format's deck's duplicates, by word (none while the format isn't complete). Asks Anki for
/// the notes not in `words` as they are now, and keeps them there, also when a later request fails.
pub async fn find(anki: &impl AnkiBackend, format: &CardFormat, words: &mut DeckWords, now: i64) -> io::Result<Vec<Duplicate>> {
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
    let mods = anki.notes_mod_time(&ids).await?;
    let source = (query, format.context().map(str::to_string));
    if words.source != source || (mods.is_none() && now - words.read_at >= REREAD_MS) {
        *words = DeckWords { source, read_at: now, notes: HashMap::new() };
    }
    let mod_time = |id: &i64| mods.as_ref().and_then(|m| m.get(id).copied());
    let unread: Vec<i64> = ids.iter().filter(|id| words.notes.get(id).is_none_or(|n| n.mod_time != mod_time(id))).copied().collect();
    for chunk in unread.chunks(BATCH) {
        for note in anki.notes_info_in_batches(chunk, BATCH).await? {
            words.notes.insert(note.id, note_word(&note, format, mod_time(&note.id)));
        }
    }
    let there: HashSet<i64> = ids.iter().copied().collect();
    words.notes.retain(|id, _| there.contains(id));
    Ok(of(ids.iter().filter_map(|id| Some((*id, words.notes.get(id)?)))))
}

fn note_word(note: &Note, format: &CardFormat, mod_time: Option<i64>) -> NoteWord {
    NoteWord {
        mod_time,
        word: anki_backend::field_text(note.fields.values().next().map_or("", String::as_str)),
        context: format
            .context()
            .map(|f| context_key(&html::text(note.fields.get(f).map_or("", String::as_str))))
            .unwrap_or_default(),
    }
}

/// `notes`' duplicates, by word, then context; a note with an empty first field duplicates none
fn of<'a>(notes: impl Iterator<Item = (i64, &'a NoteWord)>) -> Vec<Duplicate> {
    let mut groups: IndexMap<(&str, &str), Vec<i64>> = IndexMap::new();
    for (id, note) in notes.filter(|(_, note)| !note.word.is_empty()) {
        groups.entry((&note.word, &note.context)).or_default().push(id);
    }
    let mut out: Vec<Duplicate> =
        groups.into_iter().filter(|(_, ids)| ids.len() > 1).map(|((word, context), ids)| Duplicate::new(word, context, ids)).collect();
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
