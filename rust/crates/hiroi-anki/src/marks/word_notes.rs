//! Port of the Kotlin core's `marks/WordNotes.kt`.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::marks::mark_sync::Dict;
#[cfg(test)]
use crate::marks::mark_sync::RuleNote;

/// The note's `rule` and `note`; `spelling`, the word as the note has it; `form_of`, the note's own
/// word when `spelling` is only a form of it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub rule: String,
    pub note: i64,
    pub spelling: String,
    pub form_of: Option<String>,
}

/// A word's note for its Anki tag in the results, from the marks' sync: `dict`, every word of the
/// notes, and `field_dict`, those in their chosen fields ([crate::marks::mark_sync::SyncResult]).
/// A note with the word in its fields comes first; else a note that has it only as one of the
/// spellings the field script adds (ほぐす of 解す), which isn't a note of the word as written, so
/// the tag says whose it is.
pub struct WordNotes {
    dict: Arc<Dict>,
    field_dict: Arc<Dict>,
    /// Each note's own word: the first of its fields' words
    note_word: OnceLock<HashMap<i64, String>>,
}

impl WordNotes {
    pub fn new(dict: impl Into<Arc<Dict>>, field_dict: impl Into<Arc<Dict>>) -> Self {
        WordNotes {
            dict: dict.into(),
            field_dict: field_dict.into(),
            note_word: OnceLock::new(),
        }
    }

    fn note_word(&self) -> &HashMap<i64, String> {
        self.note_word.get_or_init(|| {
            let mut out = HashMap::new();
            for (word, notes) in self.field_dict.iter() {
                for note in notes {
                    out.entry(note.note_id).or_insert_with(|| word.clone());
                }
            }
            out
        })
    }

    /// The first of `rules` (the one that counts most first) that a note of one of `spellings` (the
    /// word, then the same in the other kana) matches, its fields' words before the field script's.
    pub fn find(&self, spellings: &[String], rules: &[String]) -> Option<Found> {
        for fields in [true, false] {
            let dict = if fields { &self.field_dict } else { &self.dict };
            for spelling in spellings {
                let Some(notes) = dict.get(spelling) else { continue };
                let Some(rule) = rules.iter().find(|rule| notes.iter().any(|n| &n.rule_id == *rule)) else {
                    continue;
                };
                let note = notes.iter().find(|n| &n.rule_id == rule)?.note_id;
                // A form with no note to name (synced before the fields' words were kept apart) is as good as the note's word
                let form_of = if fields {
                    None
                } else {
                    self.note_word().get(&note).filter(|w| *w != spelling).cloned()
                };
                return Some(Found {
                    rule: rule.clone(),
                    note,
                    spelling: spelling.clone(),
                    form_of,
                });
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "word_notes_tests.rs"]
mod tests;
