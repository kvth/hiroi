//! Hiroi's core: dictionaries, lookups, Japanese, the results' HTML, Anki cards, marks, OCR.
//! A port of the Kotlin `core` module; see rust/PORTING.md.
//!
//! The code is in five crates, so cargo builds them side by side and rebuilds only what changed
//! (PORTING.md, "Layout"): hiroi-base (text, Japanese, the screen's text, settings, translation,
//! history), hiroi-ocr and hiroi-dictionary over it, hiroi-anki (cards, marks, audio) over
//! hiroi-dictionary, hiroi-session (the results page, the lookup session) at the top. This crate
//! puts them under the module paths they always had, and its features choose theirs.

// A package split between crates is whole in the crate over both: hiroi-ocr's `japanese` has
// hiroi-base's and handwriting, hiroi-dictionary's `dictionary` hiroi-base's zips, hiroi-anki's
// `anki` hiroi-dictionary's furigana and pitch accents and its `marks` hiroi-base's word matcher
pub use hiroi_anki::{anki, audio, marks};
pub use hiroi_base::{saved, settings, share, stats, translation};
pub use hiroi_dictionary::dictionary;
pub use hiroi_ocr::{japanese, ocr};

pub use hiroi_anki::{conjugation_table, kanji_drawings, screen_words};
pub use hiroi_base::{
    address_bar, box_comparison, changelog, character_hit, field_cursor, org_json, page_markup, paragraphs, reading_order, ruby,
    screen_json, screen_source, screen_text, search_steps, sentence_parsing, text_edit, text_index, text_lines,
};
pub use hiroi_dictionary::{kanji_cards, result_brief};
pub use hiroi_ocr::{ocr_blocks, ocr_check};
pub use hiroi_session::{kanji_page, lookup_session, results_html};
