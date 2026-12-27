//! Hiroi's core, its base: text and Japanese, the screen's text, settings, sharing, translation,
//! lookup history, saved screens and the zips everything writes. The crates over it (hiroi-ocr,
//! hiroi-dictionary, hiroi-anki, hiroi-session) and hiroi-core, which re-exports them all, keep
//! these modules' paths: see rust/PORTING.md, "Layout".

pub mod dictionary;
pub mod japanese;
pub mod marks;
pub mod saved;
pub mod settings;
pub mod share;
pub mod stats;
pub mod translation;

pub mod address_bar;
pub mod box_comparison;
pub mod changelog;
pub mod character_hit;
pub mod field_cursor;
pub mod org_json;
pub mod page_markup;
pub mod paragraphs;
pub mod reading_order;
pub mod ruby;
pub mod screen_json;
pub mod screen_source;
pub mod screen_text;
pub mod search_steps;
pub mod sentence_parsing;
pub mod text_edit;
pub mod text_index;
pub mod text_lines;

#[doc(hidden)]
pub mod java_hash;

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod test_support;
