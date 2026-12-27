//! Port of the `marks` package.

pub mod deck_kanji;
pub mod field_script_runner;
pub mod known_words_file;
pub mod mark_settings;
pub mod mark_sync;
pub mod note_memory;
pub mod word_notes;

// hiroi-base's part of the package (example sentences match words with it), whole here
pub use hiroi_base::marks::word_matcher;
