//! Port of the Kotlin core's `anki/HiroiStyles.kt`.
//!
//! How Hiroi's own card markup is styled: {kanji-glossary} and {conjugations}. Each style is
//! written once, for both ways a card can have it: inline on its element (the default, so the
//! card looks right with nothing in the note type), or, with the dictionaries' styles in the note
//! type ([style_dedup](super::style_dedup), [NoteTypeStyles](super::note_type_styles::NoteTypeStyles)),
//! as a rule of [SHEET], which goes into that section of the note type's Styling under [KEY], the
//! cards' elements keeping only their classes.

use std::sync::LazyLock;

/// The key [SHEET] has among the note type's stylesheets ([style_dedup::section](super::style_dedup::section))
pub const KEY: &str = "hiroi";

/// The markers whose fields are styled by [SHEET]
pub const MARKERS: [&str; 2] = ["kanji-glossary", "conjugations"];

/// A style for the elements `selector` matches: `css` inline on them, or a rule of [SHEET]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub selector: &'static str,
    pub css: &'static str,
}

impl Style {
    /// The element's style attribute (with a space before it) if `inline`, else nothing
    pub fn attribute(&self, inline: bool) -> String {
        if inline { format!(" style=\"{}\"", self.css) } else { String::new() }
    }
}

const SMALL: &str = "font-size: 0.8em; opacity: 0.7;";

const fn style(selector: &'static str, css: &'static str) -> Style {
    Style { selector, css }
}

// {kanji-glossary}
pub const KANJI_CARD: Style = style(
    ".kanji-card",
    "display: flex; gap: 10px; margin: 6px 0; padding: 6px 8px; border-radius: 6px; background: rgba(128, 128, 128, 0.1); text-align: left;",
);
pub const KANJI_CHARACTER: Style = style(".kanji-card .kanji-character", "font-size: 2.2em; line-height: 1.1;");
pub const KANJI_FREQUENCIES: Style = style(".kanji-card .kanji-frequencies", SMALL);
pub const KANJI_DICTIONARY: Style = style(".kanji-card .kanji-dictionary", "margin-top: 2px;");
pub const KANJI_MEANINGS: Style = style(".kanji-card .kanji-meanings", "font-size: 0.9em;");
pub const KANJI_SOURCE: Style = style(
    ".kanji-card .kanji-source",
    "padding: 0 6px; border-radius: 4px; background: #9057ad; color: white; font-size: 0.85em; font-weight: bold; white-space: nowrap;",
);
pub const KANJI_READINGS: Style = style(".kanji-card .kanji-readings", SMALL);
pub const KANJI_NUMBERS: Style = style(".kanji-card .kanji-numbers", SMALL);
pub const KANJI_WORDS: Style = style(".kanji-card .kanji-words", SMALL);
pub const KANJI_NOTE: Style = style(".kanji-card .kanji-note", SMALL);
pub const KANJI_PARTS: Style = style(".kanji-card .kanji-parts", "margin-top: 4px; font-size: 0.9em; line-height: 1.7;");
pub const KANJI_PARTS_LABEL: Style = style(".kanji-card .kanji-parts > div > b", "font-size: 0.85em; opacity: 0.7; margin-right: 4px;");
pub const KANJI_PARTS_MORE: Style = style(".kanji-card .kanji-parts details", "display: inline;");
pub const KANJI_PARTS_MORE_SUMMARY: Style = style(".kanji-card .kanji-parts summary", "display: inline; cursor: pointer; opacity: 0.7;");

// {conjugations}
pub const CONJUGATION_KIND: Style = style(".conjugation-kind", "margin-top: 0.5em; opacity: 0.65;");
pub const VERB_PAIR: Style = style(".verb-pair", "margin-bottom: 0.3em; opacity: 0.8;");
pub const GUESSED: Style = style(".verb-pair .guessed, .conjugation-table .guessed", "opacity: 0.65; font-size: 0.85em;");
pub const CONJUGATION_TABLE: Style = style(".conjugation-table", "border-collapse: collapse;");
pub const CONJUGATION_CELL: Style = style(".conjugation-table td", "padding: 1px 12px 1px 0; vertical-align: top; text-align: left;");
pub const CONJUGATION_NAME: Style = style(
    ".conjugation-table th",
    "padding: 1px 12px 1px 0; vertical-align: top; text-align: left; font-weight: normal; opacity: 0.65;",
);
pub const POLITE: Style = style(".conjugation-table .polite", "opacity: 0.65;");

const ALL: [Style; 21] = [
    KANJI_CARD,
    KANJI_CHARACTER,
    KANJI_FREQUENCIES,
    KANJI_DICTIONARY,
    KANJI_MEANINGS,
    KANJI_SOURCE,
    KANJI_READINGS,
    KANJI_NUMBERS,
    KANJI_WORDS,
    KANJI_NOTE,
    KANJI_PARTS,
    KANJI_PARTS_LABEL,
    KANJI_PARTS_MORE,
    KANJI_PARTS_MORE_SUMMARY,
    CONJUGATION_KIND,
    VERB_PAIR,
    GUESSED,
    CONJUGATION_TABLE,
    CONJUGATION_CELL,
    CONJUGATION_NAME,
    POLITE,
];

/// Every style as a rule, for the note type's Styling
pub static SHEET: LazyLock<String> =
    LazyLock::new(|| ALL.iter().map(|it| format!("{} {{ {} }}", it.selector, it.css)).collect::<Vec<_>>().join("\n"));

/// Whether a card format's `fields` have a marker [SHEET] styles
pub fn used<'a>(fields: impl IntoIterator<Item = &'a String>) -> bool {
    fields.into_iter().any(|field| MARKERS.iter().any(|it| field.contains(&format!("{{{it}}}"))))
}
