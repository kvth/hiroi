//! Port of the Kotlin core's `anki/AnkiMarkers.kt`.
//!
//! The markers card formats' fields can use: Yomitan's templates', the dictionaries' and Hiroi's own.

use std::collections::HashSet;
use std::sync::LazyLock;

use indexmap::IndexSet;
use regex::Regex;

use crate::anki::card_format::CardFormat;
use crate::anki::example_sentences::{IMMERSION_KIT, TATOEBA};
use crate::anki::marked_glossary;
use crate::dictionary::dictionary_info::DictionaryInfo;

static INLINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\{\{~?#\*inline\s+"([^"]+)""#).unwrap());

/// Inline templates ({{#*inline "name"}}) defined in `templates`: each is a marker, as in
/// Yomitan. Some are only helpers of other templates, but can still be used.
pub fn inline_markers(templates: &str) -> Vec<String> {
    INLINE.captures_iter(templates).map(|m| m[1].to_string()).collect::<IndexSet<_>>().into_iter().collect()
}

/// Yomitan's per-dictionary markers (anki-template-util.js, getDynamicFieldMarkers).
pub fn dynamic_markers(dictionaries: &[DictionaryInfo]) -> Vec<String> {
    let mut out = Vec::new();
    for info in dictionaries {
        if info.terms > 0 {
            out.push(format!("single-glossary-{}", kebab_case(&info.title)));
        }
        if info.frequencies > 0 {
            out.push(format!("single-frequency-number-{}", kebab_case(&info.title)));
        }
    }
    out
}

/// {sentence-translation}: Hiroi's own marker (Yomitan has none for it), the sentence translated.
pub const SENTENCE_TRANSLATION: &str = "{sentence-translation}";

/// The markers made of the card's sentence, empty on a card without one
pub const SENTENCE_MARKERS: [&str; 8] = [
    "sentence",
    "sentence-furigana",
    "sentence-furigana-plain",
    "sentence-translation",
    "cloze-prefix",
    "cloze-body",
    "cloze-body-kana",
    "cloze-suffix",
];

/// {screenshot-region}: the screenshot cut to the box tapped or the region dragged out; {screenshot} is the whole screen
pub const SCREENSHOT_REGION: &str = "{screenshot-region}";

/// {screenshot-picture}: the picture the text is on (the manga page, a panel), cut out of the screenshot
pub const SCREENSHOT_PICTURE: &str = "{screenshot-picture}";

/// Hiroi's own markers, besides Yomitan's (`hiroiMarkers` fills them): the sentence translated;
/// each kanji of the word with its meanings, with its readings, with its parts, and with all
/// of these as the results show them (every kanji dictionary's, and the kanji built with it),
/// and drawn: its strokes in order, and its tree of parts; the
/// inflections with what each means; the conjugation table of a verb or adjective; the text the word was looked up in (the box, boxes joined,
/// all of them, or what was searched), and that text before and after the word; the rank from
/// the frequency dictionary results are sorted by; the screenshot of just the box or region,
/// and of just the picture the text is on, and where the box or region is in each of the two; where a video was; a link to the section of
/// the page the word is in, and to where the link it's in goes, each also as just the address; when the card was made; the
/// version of Hiroi that made it; the comment on the word; the hint written for the card; a link that opens the word in Hiroi; and example sentences ([EXAMPLE_MARKERS]).
pub static HIROI_MARKERS: LazyLock<Vec<String>> = LazyLock::new(|| {
    [
        "sentence-translation",
        "kanji-meanings",
        "kanji-readings",
        "kanji-parts",
        "kanji-glossary",
        "kanji-strokes",
        "kanji-tree",
        "conjugation-description",
        "conjugations",
        "text-block",
        "text-block-prefix",
        "text-block-suffix",
        "frequency-sort-rank",
        "screenshot-region",
        "screenshot-picture",
        "screenshot-box",
        "screenshot-picture-box",
        "playback-time",
        "section-url",
        "section-url-plain",
        "link-url",
        "link-url-plain",
        "local-time",
        "hiroi-version",
        "comment",
        "hint",
        "word-link",
        "glossary-summary",
        "glossary-summary-plain",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain(EXAMPLE_MARKERS.iter().cloned())
    .chain(EXAMPLE_LIST_MARKERS.iter().cloned())
    .collect()
});

/// Several examples in one field, each in a box with its picture, sentence, furigana, audio,
/// translation and source: Tatoeba's, Immersion Kit's, and each source's in their order
/// ({example-sentences}), as many of each as the settings say.
pub static EXAMPLE_LIST_MARKERS: LazyLock<Vec<String>> =
    LazyLock::new(|| vec![format!("{TATOEBA}-sentences"), format!("{IMMERSION_KIT}-sentences"), "example-sentences".to_string()]);

/// An example sentence with the word, its furigana, translation, audio, image (Immersion Kit's
/// screenshot) and where it's from: Tatoeba's ({tatoeba-sentence}…), Immersion Kit's
/// ({immersion-kit-sentence}…), and the first the sources have ({example-sentence}…).
pub static EXAMPLE_MARKERS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let parts = ["", "-furigana", "-translation", "-audio", "-image", "-source"];
    [TATOEBA, IMMERSION_KIT, "example"]
        .iter()
        .flat_map(|source| {
            parts.iter().filter(move |part| !(*source == TATOEBA && **part == "-image")).map(move |part| format!("{source}-sentence{part}"))
        })
        .collect()
});

/// An example sentence marker's source ("tatoeba", "immersion-kit" or "example") and part ("sentence", "audio"…); None for others
pub fn example_marker(marker: &str) -> Option<(String, String)> {
    if !EXAMPLE_MARKERS.iter().any(|m| m == marker) {
        return None;
    }
    let (source, part) = marker.split_once("-sentence")?;
    let part = part.strip_prefix('-').unwrap_or(part);
    Some((source.to_string(), if part.is_empty() { "sentence" } else { part }.to_string()))
}

/// Markers `format`'s fields use that neither `templates` nor the dictionaries define: they'd come out as {name-render-error}.
pub fn unknown_markers(format: &CardFormat, templates: &str, dictionaries: &[DictionaryInfo]) -> Vec<String> {
    let mut known: HashSet<String> = inline_markers(templates).into_iter().collect();
    known.extend(dynamic_markers(dictionaries));
    known.extend(HIROI_MARKERS.iter().cloned());
    known.extend(marked_glossary::MARKERS.iter().map(|m| m.to_string()));
    let mut out: IndexSet<String> = IndexSet::new();
    for template in format.fields.values() {
        for m in MARKER.captures_iter(template) {
            if !known.contains(&m[1]) {
                out.insert(m[1].to_string());
            }
        }
    }
    out.into_iter().collect()
}

/// Yomitan's marker pattern (anki-util.js): {name} with letters, digits, - and _.
pub static MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([\p{L}\p{N}_-]+)\}").unwrap());

// Java's \s is ASCII whitespace
static KEBAB_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\n\x0B\f\r_　]").unwrap());
static KEBAB_OTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}-]").unwrap());
static KEBAB_DASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"--+").unwrap());

pub fn kebab_case(name: &str) -> String {
    let s = KEBAB_SPACE.replace_all(name, "-");
    let s = KEBAB_OTHER.replace_all(&s, "");
    let s = KEBAB_DASHES.replace_all(&s, "-");
    s.trim_matches('-').to_lowercase()
}
