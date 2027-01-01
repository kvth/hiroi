//! Hiroi's core, the dictionaries: Yomitan's and Hiroi's files, lookups (the translator), the
//! dictionaries' settings, furigana and pitch accents, the word in short. Over hiroi-base, beside
//! hiroi-ocr; hiroi-core re-exports it.

// hiroi-base's modules, at the paths they have in hiroi-core
use hiroi_base::{japanese, org_json, ruby, sentence_parsing, settings, translation};

pub mod anki;
pub mod dictionary;

pub mod kanji_cards;
pub mod kanji_in_reading;
pub mod result_brief;

// LookupResult::by_furigana (ruby.rs is in hiroi-base)
mod by_furigana;
