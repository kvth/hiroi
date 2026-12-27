use super::*;
use crate::anki::marked_glossary;

/// Yomitan's markers, as the app has them (app/src/main/assets/yomitan/markers.json)
fn standard() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../app/src/main/assets/yomitan/markers.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn available() -> Vec<String> {
    standard()
        .into_iter()
        .chain(anki_markers::HIROI_MARKERS.iter().cloned())
        .chain(marked_glossary::MARKERS.iter().map(|m| m.to_string()))
        .chain(["single-glossary-jitendex".to_string(), "single-frequency-number-jpdb".to_string()])
        .collect()
}

#[test]
fn every_marker_has_a_group_and_a_description() {
    for marker in available().iter().filter(|m| *m != "clipboard-image") {
        assert!(group(marker) != Group::Own, "{marker}");
        assert!(description(marker).is_some(), "{marker}");
    }
    assert_eq!(Group::Own, group("my-own"));
    assert_eq!(Group::Meaning, group("single-glossary-jitendex"));
    assert_eq!(Group::Examples, group("tatoeba-sentence-audio"));
}

#[test]
fn field_names_suggest_markers() {
    let available = available();
    let suggest = |name: &str| suggestions(name, &available);
    let first = |name: &str| suggest(name).into_iter().next().unwrap();
    // The guess comes first, then the others like it
    assert_eq!(vec!["glossary", "glossary-brief", "glossary-first", "glossary-no-dictionary", "glossary-summary", "single-glossary-jitendex"], suggest("Glossary"));
    assert_eq!("glossary-summary", first("ShortMeaning"));
    assert_eq!("expression", first("Expression"));
    assert_eq!("furigana-plain", first("ExpressionFurigana"));
    assert_eq!("sentence-furigana", first("SentenceFurigana"));
    assert_eq!(vec!["example-sentence-audio"], suggest("SentenceAudio"));
    assert_eq!("document-title", first("MiscInfo"));
    assert!(suggest("FreqSort").contains(&"single-frequency-number-jpdb".to_string()));
    assert_eq!(vec!["kanji-strokes"], suggest("KanjiStrokes"));
    assert_eq!("kanji-tree", first("Decomposition"));
    assert_eq!(vec!["screenshot-box", "screenshot-picture-box"], suggest("ScreenshotBox"));
    assert_eq!(vec!["example-sentences", "tatoeba-sentences", "immersion-kit-sentences"], suggest("ExampleSentences"));
    assert_eq!("marked-glossary", first("SelectionText"));
    assert_eq!("marked-glossary", first("MarkedDefinition"));
    assert_eq!("conjugations", first("Conjugations"));
    assert!(suggest("Conjugation").contains(&"conjugations".to_string()));
    // The hint written for the card, and the comment on the word, which is like it
    assert_eq!(vec!["hint", "comment"], suggest("Hint"));
    // Only markers that can be used
    assert_eq!(vec!["glossary"], suggestions("Meaning", &["glossary".to_string(), "expression".to_string()]));
}
