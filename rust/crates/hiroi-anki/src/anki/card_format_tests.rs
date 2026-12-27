use super::*;
use crate::anki::anki_markers;

// Shape of a Yomitan settings export, trimmed down
const EXPORT: &str = r#"{"version": 0, "options": {"profiles": [
    {"name": "Default", "options": {"anki": {"tags": ["yomitan"], "checkForDuplicates": true, "duplicateBehavior": "new",
        "duplicateScope": "collection", "cardFormats": [
        {"name": "Expression", "type": "term", "deck": "Lapis", "model": "Lapis", "fields": {
            "Expression": {"value": "{expression}", "overwriteMode": "coalesce"},
            "Sentence": {"value": "{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}", "overwriteMode": "coalesce"},
            "PAGraphs": {"value": "{jpmn-pitch-accent-graphs}", "overwriteMode": "coalesce"}}},
        {"name": "Reading", "type": "term", "deck": "", "model": "", "fields": {}},
        {"name": "Kanji", "type": "kanji", "deck": "K", "model": "Kanji", "fields": {"Kanji": {"value": "{character}"}}}]}}},
    {"name": "strict", "options": {"anki": {"tags": [], "checkForDuplicates": true, "duplicateBehavior": "prevent",
        "duplicateScope": "deck", "cardFormats": [
        {"name": "Expression", "type": "term", "deck": "Mining", "model": "Basic", "fields": {"Front": {"value": "{expression}"}}}]}}}
]}}"#;

fn formats(json: &str) -> Vec<YomitanCardFormat> {
    yomitan_settings::card_formats(json).unwrap()
}

#[test]
fn imports_term_card_formats_from_yomitan_settings() {
    let formats = formats(EXPORT);
    assert_eq!(vec!["Default: Expression", "strict: Expression"], formats.iter().map(|f| f.name.as_str()).collect::<Vec<_>>());

    let lapis = &formats[0].format;
    assert_eq!("Lapis", lapis.deck);
    // The export's field order kept, as on Android
    assert_eq!(vec!["Expression", "Sentence", "PAGraphs"], lapis.fields.keys().collect::<Vec<_>>());
    assert_eq!("{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}", lapis.fields["Sentence"]);
    assert_eq!(vec!["yomitan"], lapis.tags);
    assert!(!lapis.prevent_duplicates());
    // Markers the templates don't define (here: JP Mining Note's, without its templates)
    let templates: String =
        ["expression", "cloze-prefix", "cloze-body", "cloze-suffix"].iter().map(|m| format!("{{{{#*inline \"{m}\"}}}}{{{{/inline}}}}")).collect();
    assert_eq!(vec!["jpmn-pitch-accent-graphs"], anki_markers::unknown_markers(lapis, &templates, &[]));

    let strict = &formats[1].format;
    assert!(strict.prevent_duplicates());
    assert_eq!("deck", strict.duplicate_scope);
}

#[test]
fn imports_yomitans_duplicate_options() {
    let formats = formats(EXPORT);
    let lapis = &formats[0].format;
    assert!(lapis.check_for_duplicates);
    assert_eq!("new", lapis.duplicate_behavior);
    assert_eq!("coalesce", lapis.overwrite_mode("Sentence"));
    assert_eq!("prevent", formats[1].format.duplicate_behavior);
    let overwrite = self::formats(
        &EXPORT
            .replace("\"duplicateBehavior\": \"new\"", "\"duplicateBehavior\": \"overwrite\", \"duplicateScopeCheckAllModels\": true")
            .replace("\"overwriteMode\": \"coalesce\"}", "\"overwriteMode\": \"append\"}"),
    )
    .remove(0)
    .format;
    assert_eq!("overwrite", overwrite.duplicate_behavior);
    assert!(overwrite.check_all_models);
    assert!(overwrite.overwrite_modes.values().all(|m| m == "append"));
}

#[test]
fn imports_the_profiles_templates_and_layout() {
    let custom = formats(
        &EXPORT
            .replace("\"tags\": [\"yomitan\"],", "\"tags\": [\"yomitan\"], \"fieldTemplates\": \"{{#*inline \\\"mine\\\"}}x{{/inline}}\",")
            .replace(
                "{\"name\": \"Default\", \"options\": {",
                "{\"name\": \"Default\", \"options\": {\"general\": {\"glossaryLayoutMode\": \"compact-popup-anki\", \"compactTags\": true}, ",
            ),
    )
    .remove(0);
    assert_eq!(Some("{{#*inline \"mine\"}}x{{/inline}}"), custom.templates.as_deref());
    assert!(custom.compact_glossaries);
    assert!(custom.compact_tags);
    let plain = formats(EXPORT).remove(0);
    assert_eq!(None, plain.templates);
    assert!(!plain.compact_glossaries);
}

#[test]
fn imports_the_screenshot_format() {
    let jpeg = formats(&EXPORT.replace("\"tags\": [\"yomitan\"],", "\"tags\": [\"yomitan\"], \"screenshot\": {\"format\": \"jpeg\", \"quality\": 70},"))
        .remove(0);
    assert_eq!("jpeg", jpeg.screenshot_format);
    assert_eq!(70, jpeg.screenshot_quality);
    let plain = formats(EXPORT).remove(0);
    assert_eq!("webp", plain.screenshot_format);
    assert_eq!(92, plain.screenshot_quality);
    let png = formats(&EXPORT.replace("\"tags\": [\"yomitan\"],", "\"tags\": [\"yomitan\"], \"screenshot\": {\"format\": \"png\", \"quality\": 92},"))
        .remove(0);
    assert_eq!("webp", png.screenshot_format);
}

#[test]
fn reads_formats_saved_before_the_duplicate_options() {
    let old = CardFormat::from_json(r#"{"deck":"D","model":"M","fields":{"Front":"{expression}"},"tags":[],"preventDuplicates":true,"duplicateScope":"deck"}"#)
        .unwrap();
    assert_eq!("prevent", old.duplicate_behavior);
    assert!(old.check_for_duplicates);
    assert_eq!("deck", old.duplicate_scope);
    assert_eq!("new", CardFormat::from_json(r#"{"deck":"D","model":"M","fields":{},"preventDuplicates":false}"#).unwrap().duplicate_behavior);
}

#[test]
fn overwrites_like_yomitan() {
    assert_eq!("new", overwrite("overwrite", "old", "new"));
    assert_eq!("", overwrite("overwrite", "old", ""));
    // coalesce ("Fill if empty", Yomitan's default) keeps what's there; coalesce-new ("Overwrite if available") prefers the new value
    assert_eq!("old", overwrite("coalesce", "old", "new"));
    assert_eq!("new", overwrite("coalesce", "", "new"));
    assert_eq!("new", overwrite("coalesce-new", "old", "new"));
    assert_eq!("old", overwrite("coalesce-new", "old", ""));
    assert_eq!("oldnew", overwrite("append", "old", "new"));
    assert_eq!("newold", overwrite("prepend", "old", "new"));
    assert_eq!("old", overwrite("skip", "old", "new"));
}

#[test]
fn survives_storage() {
    let format = formats(EXPORT).remove(0).format;
    assert_eq!(format, CardFormat::from_json(&format.to_json()).unwrap());
}

fn values(map: IndexMap<String, String>) -> Vec<String> {
    map.into_values().collect()
}

#[test]
fn guesses_templates_from_field_names() {
    let lapis = [
        "Expression",
        "ExpressionFurigana",
        "ExpressionReading",
        "ExpressionAudio",
        "Sentence",
        "SentenceFurigana",
        "SentenceAudio",
        "Picture",
        "Glossary",
        "PitchPosition",
        "PitchCategories",
        "FreqSort",
        "MiscInfo",
        "SelectionText",
    ];
    assert_eq!(
        vec![
            "{expression}",
            "{furigana-plain}",
            "{reading}",
            "{audio}",
            "{sentence}",
            "{sentence-furigana}",
            "",
            "{screenshot}",
            "{glossary}",
            "{pitch-accent-positions}",
            "{pitch-accent-categories}",
            "{frequency-harmonic-rank}",
            "",
            "{marked-glossary}"
        ],
        values(guess_templates(&lapis))
    );
    // Hiroi's comment on the word
    assert_eq!(vec!["{comment}", "{comment}", "{comment}", ""], values(guess_templates(&["Comment", "My Comments", "Notes", "Footnote"])));
    // The hint written for the card (jp-mining-note's Hint, not its HintNotHidden)
    assert_eq!(vec!["{hint}", ""], values(guess_templates(&["Hint", "HintNotHidden"])));
}

fn edits(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn keeps_what_the_long_press_offers_and_its_tags() {
    let format = CardFormat {
        long_press_edits: Some(edits(&["hint", "field:Hint"])),
        tag_choices: edits(&["blur", "nsfw"]),
        ..CardFormat::new("D", "M", field_map(&[("Word", "{expression}"), ("Hint", "{hint}")]))
    };
    assert_eq!(format, CardFormat::from_json(&format.to_json()).unwrap());
    // Left to the defaults: still so once stored
    let defaults = CardFormat { long_press_edits: None, ..format.clone() };
    assert_eq!(defaults, CardFormat::from_json(&defaults.to_json()).unwrap());
    assert_eq!(edits(&DEFAULT_TAG_CHOICES), CardFormat::from_json(r#"{"deck":"D","model":"M","fields":{}}"#).unwrap().tag_choices);
    // A field the note type no longer has isn't offered
    assert_eq!(edits(&["hint"]), CardFormat { fields: field_map(&[("Word", "{expression}")]), ..format }.edits());
}

#[test]
fn a_duplicate_is_dealt_with_as_the_format_says() {
    let format = CardFormat::new("D", "M", field_map(&[("Word", "{expression}")]));
    // Added again, or replaced while it's not studied
    assert_eq!(Some(Duplicate::Replace), format.duplicate_choice(|| false));
    assert_eq!(Some(Duplicate::New), format.duplicate_choice(|| true));
    assert_eq!(Some(Duplicate::New), CardFormat { replace_new: false, ..format.clone() }.duplicate_choice(|| false));
    // Prevented: not added, but replaced all the same
    let prevent = CardFormat { duplicate_behavior: "prevent".to_string(), ..format.clone() };
    assert_eq!(None, prevent.duplicate_choice(|| true));
    assert_eq!(Some(Duplicate::Replace), prevent.duplicate_choice(|| false));
    // Overwritten, studied or not, without asking
    let overwrite = CardFormat { duplicate_behavior: "overwrite".to_string(), ..format };
    assert_eq!(Some(Duplicate::Overwrite), overwrite.duplicate_choice(|| panic!("not asked")));
}

#[test]
fn a_context_field_is_kept_and_has_a_box_of_its_own() {
    let fields = field_map(&[("Expression", "{expression}"), ("MiscInfo", ""), ("MainDefinition", "")]);
    let format = CardFormat { context_field: "MiscInfo".to_string(), ..CardFormat::new("D", "Lapis", fields.clone()) };
    assert_eq!(format, CardFormat::from_json(&format.to_json()).unwrap());
    assert_eq!(Some("MiscInfo"), format.context());
    // Not under More as a field: it's above the sentence
    assert_eq!(edits(&["tags", "field:MainDefinition"]), format.edits());
    assert_eq!(
        edits(&["tags", "field:MainDefinition"]),
        CardFormat { long_press_edits: Some(edits(&["tags", "field:MiscInfo", "field:MainDefinition"])), ..format.clone() }.edits()
    );
    // None by default, and none for the first field or one the note type doesn't have
    assert_eq!("", CardFormat::from_json(r#"{"deck":"D","model":"M","fields":{}}"#).unwrap().context_field);
    assert_eq!(None, CardFormat::new("D", "Lapis", fields).context());
    assert_eq!(None, CardFormat { context_field: "Expression".to_string(), ..format.clone() }.context());
    assert_eq!(None, CardFormat { context_field: "Sense".to_string(), ..format }.context());
}

#[test]
fn a_hint_field_gets_the_hint_once_but_stays_as_set_after() {
    // Saved before {hint}: the empty Hint gets it, a Hint with something in it keeps that
    let old = CardFormat::from_json(r#"{"deck":"D","model":"M","fields":{"Word":"{expression}","Hint":""},"fieldOrder":["Word","Hint"]}"#).unwrap();
    assert_eq!(field_map(&[("Word", "{expression}"), ("Hint", "{hint}")]), old.fields);
    assert_eq!("{comment}", CardFormat::from_json(r#"{"deck":"D","model":"M","fields":{"Hint":"{comment}"}}"#).unwrap().fields["Hint"]);
    // Emptied since: stays empty
    let emptied = CardFormat { fields: field_map(&[("Word", "{expression}"), ("Hint", "")]), ..old };
    assert_eq!("", CardFormat::from_json(&emptied.to_json()).unwrap().fields["Hint"]);
    // Imported from Yomitan, where there's no {hint}
    let imported = formats(&EXPORT.replace("\"PAGraphs\"", "\"Hint\": {\"value\": \"\"}, \"PAGraphs\"")).remove(0).format;
    assert_eq!("{hint}", imported.fields["Hint"]);
}

#[test]
fn offers_what_the_format_has_and_the_fields_nothing_fills_by_default() {
    // Lapis as modified for Hiroi, in short
    let fields = field_map(&[
        ("Expression", "{expression}"),
        ("Sentence", "{sentence}"),
        ("SentenceAudio", ""),
        ("Picture", ""),
        ("screenshot", "{screenshot-picture}"),
        ("MiscInfo", ""),
        ("Hint", "{hint}"),
        ("MainDefinition", ""),
        ("DefinitionPicture", ""),
        ("IsSentenceCard", ""),
        ("ShowFurigana", ""),
        ("sentence-translation", "{sentence-translation}"),
        ("sentence-context", ""),
    ]);
    assert_eq!(
        edits(&["translation", "hint", "picture", "tags", "field:MiscInfo", "field:MainDefinition", "field:sentence-context"]),
        CardFormat::new("D", "Lapis", fields).edits()
    );
    // Nothing but the tags for a format without those markers; never the word's field
    assert_eq!(edits(&["tags"]), CardFormat::new("D", "Basic", field_map(&[("Front", ""), ("Back", "{glossary}")])).edits());
    assert!(is_flag_field("IsClickCard"));
    assert!(!is_flag_field("Island"));
}
