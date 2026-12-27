//! Hiroi's core, Anki and marks: cards, AnkiConnect, example sentences, word audio, marks,
//! conjugation tables and kanji drawings. Over hiroi-dictionary; hiroi-core re-exports it.

// hiroi-dictionary's modules, at the paths they have in hiroi-core
use hiroi_dictionary::{dictionary, kanji_cards, result_brief};
// hiroi-base's modules, at the paths they have in hiroi-core
use hiroi_base::{japanese, org_json, ruby, screen_text, sentence_parsing, settings, share, stats, text_index, translation};

pub mod anki;
pub mod audio;
pub mod marks;

pub mod conjugation_table;
pub mod kanji_drawings;
pub mod screen_words;

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod test_support;

// headword_mark's tests (hiroi-dictionary), which show its marks as the structured content's HTML
#[cfg(test)]
#[path = "headword_mark_tests.rs"]
mod headword_mark_tests;
