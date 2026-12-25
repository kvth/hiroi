//! Port of the Kotlin core's `anki/MarkerCatalog.kt`.
//!
//! What the markers are, for picking one for a field: the group each is in, a line saying what it
//! fills in, and the ones a field's name suggests.

use std::collections::HashMap;
use std::sync::LazyLock;

use indexmap::IndexSet;
use regex::Regex;

use crate::anki::anki_markers;
use crate::anki::card_format;
use crate::anki::example_sentences::{IMMERSION_KIT, TATOEBA};

/// The groups the marker menu lists markers in, in its order
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Word,
    Meaning,
    Kanji,
    Pronunciation,
    Frequency,
    Sentence,
    Pictures,
    Examples,
    Other,
    Own,
}

/// The group of `marker`; markers it doesn't know are the user's own
pub fn group(marker: &str) -> Group {
    if marker.starts_with("single-glossary-") {
        Group::Meaning
    } else if marker.starts_with("single-frequency-number-") {
        Group::Frequency
    } else if anki_markers::example_marker(marker).is_some() || anki_markers::EXAMPLE_LIST_MARKERS.iter().any(|m| m == marker) {
        Group::Examples
    } else {
        KNOWN.get(marker).map_or(Group::Own, |k| k.0)
    }
}

/// What `marker` fills in, in a line; None for the user's own
pub fn description(marker: &str) -> Option<String> {
    if marker.starts_with("single-glossary-") {
        Some("The meanings from this dictionary only".to_string())
    } else if marker.starts_with("single-frequency-number-") {
        Some("The word's rank in this frequency dictionary".to_string())
    } else if let Some((source, part)) = anki_markers::example_marker(marker) {
        Some(example_description(&source, &part))
    } else {
        KNOWN.get(marker).map(|k| k.1.to_string())
    }
}

static NOT_LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new("[^a-z]").unwrap());

/// The markers a field named `field_name` is likely for, the likeliest first, as
/// [card_format::guess_templates] guesses one; `available` are those that can be used (the ones
/// of each dictionary among them).
pub fn suggestions(field_name: &str, available: &[String]) -> Vec<String> {
    let n = NOT_LETTER.replace_all(&field_name.to_lowercase(), "").into_owned();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    let dictionary_glossaries = available.iter().filter(|m| m.starts_with("single-glossary-")).cloned();
    let dictionary_frequencies = available.iter().filter(|m| m.starts_with("single-frequency-number-")).cloned();
    let guessed = card_format::guess_templates(&[field_name]).into_values().next().unwrap_or_default();
    let guessed = guessed.strip_prefix('{').and_then(|g| g.strip_suffix('}')).unwrap_or(&guessed).to_string();
    let list = |markers: &[&str]| markers.iter().map(|m| m.to_string()).collect::<Vec<_>>();
    let more: Vec<String> = if has(&["example"]) && has(&["sentences"]) {
        list(&["example-sentences", "tatoeba-sentences", "immersion-kit-sentences"])
    } else if has(&["sentence"]) && has(&["audio"]) {
        list(&["example-sentence-audio"])
    } else if has(&["sentence"]) && has(&["furigana"]) {
        list(&["sentence-furigana", "sentence-furigana-plain"])
    } else if has(&["sentence"]) && has(&["translation", "english", "meaning"]) {
        list(&["sentence-translation", "example-sentence-translation"])
    } else if has(&["sentence"]) {
        list(&["sentence", "sentence-furigana", "cloze-body", "text-block", "sentence-translation"])
    } else if has(&["audio"]) {
        list(&["audio"])
    } else if has(&["furigana"]) {
        list(&["furigana-plain", "furigana"])
    } else if has(&["reading", "kana"]) {
        list(&["reading", "furigana-plain"])
    } else if has(&["pitch"]) {
        list(&["pitch-accent-positions", "pitch-accent-graphs", "pitch-accent-categories", "pitch-accent-graphs-jj"])
    } else if has(&["freq"]) {
        list(&["frequency-harmonic-rank", "frequency-sort-rank", "frequencies", "frequency-average-rank"])
            .into_iter()
            .chain(dictionary_frequencies)
            .collect()
    } else if has(&["box", "coord"]) {
        list(&["screenshot-box", "screenshot-picture-box"])
    } else if has(&["picture", "image", "screenshot", "photo"]) {
        list(&["screenshot", "screenshot-region", "screenshot-picture", "screenshot-box", "screenshot-picture-box"])
    } else if has(&["stroke"]) {
        list(&["kanji-strokes"])
    } else if has(&["decompos", "tree", "component"]) {
        list(&["kanji-tree", "kanji-parts"])
    } else if has(&["kanji"]) {
        list(&["kanji-glossary", "kanji-meanings", "kanji-readings", "kanji-parts", "kanji-strokes", "kanji-tree"])
    } else if has(&["marked", "selection", "selected", "chosen", "picked"]) {
        list(&["marked-glossary", "marked-glossary-brief", "marked-glossary-no-dictionary", "popup-selection-text"])
    } else if has(&["summary", "short"]) {
        list(&["glossary-summary", "glossary-summary-plain"])
    } else if has(&["glossary", "meaning", "definition"]) || n == "back" {
        list(&["glossary", "glossary-brief", "glossary-first", "glossary-no-dictionary", "glossary-summary"]).into_iter().chain(dictionary_glossaries).collect()
    } else if has(&["hint"]) {
        list(&["hint", "comment"])
    } else if has(&["comment", "note", "memo", "personal", "mnemonic"]) {
        list(&["comment", "hint"])
    } else if has(&["section"]) {
        list(&["section-url", "section-url-plain"])
    } else if has(&["link", "hiroi"]) {
        list(&["word-link", "link-url", "section-url"])
    } else if has(&["misc", "info", "source", "document", "title"]) {
        list(&["document-title", "url", "section-url", "playback-time"])
    } else if has(&["tag"]) {
        list(&["tags", "part-of-speech"])
    } else if has(&["conjugat", "inflect", "grammar"]) {
        list(&["conjugation", "conjugations", "conjugation-description", "part-of-speech"])
    } else if has(&["pos", "partofspeech", "wordtype"]) {
        list(&["part-of-speech"])
    } else if has(&["expression", "word", "vocab", "term", "front", "key"]) {
        list(&["expression", "furigana-plain"])
    } else {
        Vec::new()
    };
    let guessed = (!guessed.is_empty()).then_some(guessed);
    guessed.into_iter().chain(more).collect::<IndexSet<String>>().into_iter().filter(|m| available.contains(m)).collect()
}

fn example_description(source: &str, part: &str) -> String {
    let from = match source {
        TATOEBA => "from Tatoeba",
        IMMERSION_KIT => "from Immersion Kit",
        _ => "from the first example source that has one",
    };
    match part {
        "sentence" => format!("An example sentence with the word, {from}"),
        "furigana" => format!("The example sentence with furigana, {from}"),
        "translation" => format!("The example sentence's translation, {from}"),
        "audio" => format!("The example sentence's audio, {from}"),
        "image" => format!("The example sentence's screenshot, {from}"),
        _ => format!("Where the example sentence is from, {from}"),
    }
}

static KNOWN: LazyLock<HashMap<&'static str, (Group, &'static str)>> = LazyLock::new(|| {
    use Group::*;
    HashMap::from([
        ("expression", (Word, "The word as the dictionary writes it")),
        ("reading", (Word, "The word's reading in kana")),
        ("furigana", (Word, "The word with furigana above its kanji (ruby)")),
        ("furigana-plain", (Word, "The word with its reading in brackets: 日本語[にほんご]")),
        ("part-of-speech", (Word, "What kind of word it is: noun, ichidan verb…")),
        ("conjugation", (Word, "How the text was inflected from the word: past, negative…")),
        ("conjugation-description", (Word, "The inflections, each with what it means")),
        ("conjugations", (Word, "A verb's or adjective's conjugation table, the form looked up in bold")),
        ("tags", (Word, "The word's tags from the dictionaries")),
        ("cloze-prefix", (Sentence, "The sentence before the word")),
        ("cloze-body", (Sentence, "The word as it is in the sentence")),
        ("cloze-body-kana", (Sentence, "The word as it is in the sentence, in kana")),
        ("cloze-suffix", (Sentence, "The sentence after the word")),
        ("dictionary", (Meaning, "The dictionary the first meanings are from")),
        ("dictionary-alias", (Meaning, "That dictionary's alias")),
        ("glossary", (Meaning, "All the meanings, from every dictionary")),
        ("glossary-brief", (Meaning, "All the meanings, without the tags")),
        ("glossary-no-dictionary", (Meaning, "All the meanings, without the dictionaries' names")),
        ("glossary-plain", (Meaning, "All the meanings, as plain text")),
        ("glossary-plain-no-dictionary", (Meaning, "All the meanings, as plain text without the dictionaries' names")),
        ("glossary-summary", (Meaning, "The first meanings in short, as the word in short has them: a line for each language, the ones other than English labelled (DE); of the meanings you marked, if you did")),
        ("glossary-summary-plain", (Meaning, "The meanings in short, as plain text")),
        ("glossary-first", (Meaning, "The first dictionary's meanings")),
        ("glossary-first-brief", (Meaning, "The first dictionary's meanings, without the tags")),
        ("glossary-first-no-dictionary", (Meaning, "The first dictionary's meanings, without its name")),
        (
            "marked-glossary",
            (Meaning, "The meanings you marked in the results (tap beside a definition's number or a sense's ①), else empty"),
        ),
        ("marked-glossary-brief", (Meaning, "The meanings you marked, without the tags")),
        ("marked-glossary-no-dictionary", (Meaning, "The meanings you marked, without the dictionaries' names")),
        ("marked-glossary-plain", (Meaning, "The meanings you marked, as plain text")),
        ("marked-glossary-plain-no-dictionary", (Meaning, "The meanings you marked, as plain text without the dictionaries' names")),
        ("kanji-meanings", (Kanji, "Each kanji of the word with its meanings")),
        ("kanji-readings", (Kanji, "Each kanji of the word with its readings")),
        ("kanji-parts", (Kanji, "Each kanji of the word with its parts")),
        ("kanji-glossary", (Kanji, "Each kanji as the results show it: meanings, readings, parts")),
        ("tatoeba-sentences", (Examples, "Several example sentences from Tatoeba, each with its furigana, audio, translation and source")),
        (
            "immersion-kit-sentences",
            (Examples, "Several example sentences from Immersion Kit, each with its screenshot, furigana, audio, translation and source"),
        ),
        ("example-sentences", (Examples, "Several example sentences from each example source, in their order, each with all it has")),
        ("kanji-strokes", (Kanji, "Each kanji of the word drawn stroke by stroke, numbered")),
        ("kanji-tree", (Kanji, "Each kanji of the word as a tree of its parts")),
        ("audio", (Pronunciation, "The word's audio, from the audio sources")),
        ("pitch-accents", (Pronunciation, "The pitch accents, drawn over the reading")),
        ("pitch-accent-graphs", (Pronunciation, "The pitch accents as graphs")),
        ("pitch-accent-graphs-jj", (Pronunciation, "The pitch accents as graphs, in the style of JJ dictionaries")),
        ("pitch-accent-positions", (Pronunciation, "The pitch accents as numbers: [0], [2]")),
        ("pitch-accent-categories", (Pronunciation, "The pitch accent kinds: heiban, atamadaka…")),
        ("phonetic-transcriptions", (Pronunciation, "The IPA transcriptions")),
        ("frequencies", (Frequency, "Every frequency dictionary's rank for the word")),
        ("frequency-harmonic-rank", (Frequency, "One rank from all the frequency dictionaries (harmonic mean)")),
        ("frequency-harmonic-occurrence", (Frequency, "One count from all the frequency dictionaries (harmonic mean)")),
        ("frequency-average-rank", (Frequency, "The frequency dictionaries' ranks, averaged")),
        ("frequency-average-occurrence", (Frequency, "The frequency dictionaries' counts, averaged")),
        ("frequency-sort-rank", (Frequency, "The rank results are sorted by: the lists' average, or the chosen dictionary's")),
        ("sentence", (Sentence, "The sentence the word is in")),
        ("sentence-furigana", (Sentence, "The sentence with furigana (ruby)")),
        ("sentence-furigana-plain", (Sentence, "The sentence with readings in brackets")),
        ("sentence-translation", (Sentence, "The sentence translated")),
        ("text-block", (Sentence, "The whole text the word was looked up in: the box (with the boxes joined to it), or all")),
        ("text-block-prefix", (Sentence, "That text before the word")),
        ("text-block-suffix", (Sentence, "That text after the word")),
        ("search-query", (Sentence, "What was looked up")),
        ("popup-selection-text", (Sentence, "The text selected in the panel")),
        ("clipboard-text", (Sentence, "The text on the clipboard")),
        ("screenshot", (Pictures, "A screenshot of the whole screen")),
        ("screenshot-region", (Pictures, "The screenshot of just the box")),
        ("screenshot-picture", (Pictures, "The picture the text is on (a manga page, a panel)")),
        ("screenshot-box", (Pictures, "Where the box is in the screenshot, as CSS in percent")),
        ("screenshot-picture-box", (Pictures, "Where the box is in the picture the text is on, as CSS in percent")),
        ("document-title", (Other, "The page's or book's title, else the app's name")),
        ("url", (Other, "A link to the page the word was on")),
        ("url-plain", (Other, "The address of the page the word was on")),
        ("section-url", (Other, "A link to the section of the page the word was in (its heading), else to the page")),
        ("section-url-plain", (Other, "The address of that section")),
        ("link-url", (Other, "A link to where the page's link the word was in goes")),
        ("link-url-plain", (Other, "The address that link goes to")),
        ("playback-time", (Other, "Where the video was")),
        ("local-time", (Other, "When the card was made")),
        ("hiroi-version", (Other, "The version of Hiroi that made the card")),
        ("comment", (Other, "Your comment on the word (✎ in the results)")),
        ("hint", (Other, "A hint written for this card when adding it (＋ Anki long-pressed, More)")),
        ("word-link", (Other, "A link that opens the word in Hiroi's search (hiroi://word…), for a link on the card")),
    ])
});

#[cfg(test)]
#[path = "marker_catalog_tests.rs"]
mod tests;
