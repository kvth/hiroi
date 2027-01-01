//! Hiroi's core, the top: the results page, the lookup session and the kanji page. Over
//! hiroi-anki; hiroi-core re-exports it.

// hiroi-anki's modules, at the paths they have in hiroi-core
use hiroi_anki::{anki, audio, conjugation_table, kanji_drawings, marks};
// hiroi-dictionary's modules, at the paths they have in hiroi-core
use hiroi_dictionary::{dictionary, kanji_cards, kanji_in_reading, result_brief};
// hiroi-base's modules, at the paths they have in hiroi-core
use hiroi_base::{japanese, org_json, page_markup, settings, stats, text_index, translation};

// hiroi-base's modules the tests use
#[cfg(test)]
use hiroi_base::ruby;

pub mod kanji_page;
pub mod lookup_session;
pub mod results_html;
