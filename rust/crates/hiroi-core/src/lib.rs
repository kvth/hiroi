//! Hiroi's core: dictionaries, lookups, Japanese, the results' HTML, Anki cards, marks, OCR.
//! A port of the Kotlin `core` module; see rust/PORTING.md.

pub mod anki;
pub mod audio;
pub mod dictionary;
pub mod japanese;
pub mod marks;
pub mod ocr;
pub mod saved;
pub mod settings;
pub mod share;
pub mod stats;
pub mod translation;

pub mod address_bar;
pub mod box_comparison;
pub mod changelog;
pub mod character_hit;
pub mod conjugation_table;
pub mod field_cursor;
pub mod kanji_cards;
pub mod kanji_drawings;
pub mod kanji_page;
pub mod lookup_session;
pub mod ocr_blocks;
pub mod ocr_check;
pub mod org_json;
pub mod page_markup;
pub mod paragraphs;
pub mod reading_order;
pub mod result_brief;
pub mod results_html;
pub mod ruby;
pub mod screen_json;
pub mod screen_source;
pub mod screen_text;
pub mod screen_words;
pub mod search_steps;
pub mod sentence_parsing;
pub mod text_edit;
pub mod text_index;
pub mod text_lines;
