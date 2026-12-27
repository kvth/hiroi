//! No Kotlin tests of its own; these are mine, with hiroi-anki.js stood in for.

use std::sync::{Arc, Mutex};

use super::*;
use crate::anki::card_creator::{CardData, translate_now};
use crate::anki::card_edits::CardEdits;
use crate::anki::card_format::field_map;
use crate::dictionary::dictionary_info::DictionaryInfo;
use crate::dictionary::yomitan::{KanjiEntry, TermEntry, TermMeta};

struct Store;

impl DictionaryStore for Store {
    fn find_terms(&self, _forms: &[&str]) -> Vec<TermEntry> {
        Vec::new()
    }

    fn find_term_meta(&self, _expressions: &[&str]) -> Vec<TermMeta> {
        Vec::new()
    }

    fn find_kanji(&self, _character: &str) -> Vec<KanjiEntry> {
        Vec::new()
    }
}

fn options(fields: &[(&str, &str)]) -> RendererOptions {
    RendererOptions {
        format: CardFormat::new("Mining", "Vocab", field_map(fields)),
        templates: None,
        compact_glossaries: true,
        compact_tags: false,
        result_grouping: "split".into(),
    }
}

type Calls = Arc<Mutex<Vec<Value>>>;

/// Stands in for hiroi-anki.js: {expression} is the term's word, {glossary} its number of
/// definitions, which need a dictionary's image
fn renderer(fields: &[(&str, &str)], calls: &Calls) -> YomitanRenderer<Store, impl TemplateCall + use<>> {
    let calls = calls.clone();
    let call = move |method: &str, args: Value| -> io::Result<Value> {
        assert_eq!("createNote", method);
        calls.lock().unwrap().push(args.clone());
        let word = args["dictionaryEntry"]["headwords"][0]["term"].as_str().unwrap_or("").to_string();
        let definitions = args["dictionaryEntry"]["definitions"].as_array().map_or(0, Vec::len);
        let mut out = Map::new();
        for (name, field) in args["cardFormat"]["fields"].as_object().unwrap() {
            let value = field["value"].as_str().unwrap();
            out.insert(
                name.clone(),
                json!(
                    value
                        .replace("{expression}", &word)
                        .replace("{glossary}", &format!("<i>{definitions} {{definitions}}</i>"))
                ),
            );
        }
        Ok(
            json!({"fields": out, "errors": ["{x}: oops"], "requirements": [{"type": "dictionaryMedia", "dictionary": "J", "path": "a.png"}]}),
        )
    };
    let dictionaries = vec![DictionaryInfo::new(1, "J", "", 10, 0, 0)];
    let note_data = YomitanNoteData::new(Store, dictionaries);
    let json = note_data.dictionaries_json(&IndexMap::new());
    YomitanRenderer::of(note_data, json, options(fields), call)
}

fn word(glossaries: &[&str]) -> TermGroup {
    let entries = glossaries
        .iter()
        .map(|g| TermEntry {
            dictionary: "J".into(),
            ..TermEntry::new("食べる", "たべる", "", "v1", 0, *g, 1, "")
        })
        .collect();
    TermGroup::new("食べる", "たべる", "食べる", vec![], entries, vec![])
}

#[tokio::test]
async fn fills_hirois_markers_then_yomitans_and_the_marked_glossary_last() {
    let calls = Calls::default();
    let fields = [
        ("Word", "{expression}"),
        ("Back", "[{marked-glossary}]"),
        ("Hint", "{hint}"),
        ("Translation", "{sentence-translation}"),
    ];
    let renderer = renderer(&fields, &calls);
    let data = CardData {
        marked: Some(word(&["[\"to eat\"]"])),
        edits: CardEdits {
            hint: "a {hint}".into(),
            ..Default::default()
        },
        translate: translate_now(|_| Err("offline".into())),
        ..CardData::new(word(&["[\"to eat\"]", "[\"to live\"]"]), "食べる。", 0, 3)
    };
    let note = renderer.render(&data, None, None).await.unwrap();
    // The marked definitions by Yomitan's {glossary}, put in after the fields' markers are filled
    assert_eq!(
        field_map(&[
            ("Word", "食べる"),
            ("Back", "[<i>1 {definitions}</i>]"),
            ("Hint", "a &#123;hint}"),
            ("Translation", "")
        ]),
        note.fields
    );
    // Yomitan's errors, then why there's no translation; the media both need, once
    assert_eq!(
        vec!["{x}: oops".to_string(), "sentence-translation: offline".to_string()],
        note.errors
    );
    assert_eq!(
        vec![json!({"type": "dictionaryMedia", "dictionary": "J", "path": "a.png"})],
        note.requirements
    );
    let calls = calls.lock().unwrap();
    assert_eq!(2, calls.len());
    // First the marked result, its fields the markers by the glossary markers they're made with
    assert_eq!(
        json!({"value": "{glossary}", "overwriteMode": "coalesce"}),
        calls[0]["cardFormat"]["fields"]["marked-glossary"]
    );
    assert_eq!(1, calls[0]["dictionaryEntry"]["definitions"].as_array().unwrap().len());
    // Then the note, {marked-glossary} kept out of Yomitan's reach
    let request = &calls[1];
    assert_eq!(
        "[\u{E000}marked-glossary\u{E000}]",
        request["cardFormat"]["fields"]["Back"]["value"]
    );
    assert_eq!(
        vec![
            "dictionaryEntry",
            "cardFormat",
            "context",
            "templates",
            "tags",
            "duplicateScope",
            "checkAllModels",
            "glossaryLayoutMode",
            "compactTags",
            "resultOutputMode",
            "requirements",
            "media",
            "dictionaries"
        ],
        request.as_object().unwrap().keys().collect::<Vec<_>>()
    );
    assert_eq!(
        json!({"type": "term", "name": "Hiroi", "deck": "Mining", "model": "Vocab", "icon": "big-circle"}),
        {
            let mut format = request["cardFormat"].clone();
            format.as_object_mut().unwrap().remove("fields");
            format
        }
    );
    assert_eq!(Value::Null, request["templates"]);
    assert_eq!("compact-popup-anki", request["glossaryLayoutMode"]);
    assert_eq!("split", request["resultOutputMode"]);
    assert_eq!(json!([]), request["requirements"]);
    assert_eq!(Value::Null, request["media"]);
    assert_eq!(json!([{"name": "J", "terms": 10, "frequencies": 0}]), request["dictionaries"]);
    assert_eq!("食べる。", request["context"]["sentence"]["text"]);
}

#[tokio::test]
async fn without_marks_the_marked_glossary_is_empty_and_yomitan_is_asked_once() {
    let calls = Calls::default();
    let renderer = renderer(&[("Word", "{expression}"), ("Back", "[{marked-glossary-brief}]")], &calls);
    let data = CardData::new(word(&["[\"to eat\"]"]), "食べる", 0, 3);
    let requirements = vec![json!({"type": "audio"})];
    let media = json!({"audio": "a.mp3"});
    let note = renderer.render(&data, Some(&requirements), Some(&media)).await.unwrap();
    assert_eq!(field_map(&[("Word", "食べる"), ("Back", "[]")]), note.fields);
    let calls = calls.lock().unwrap();
    assert_eq!(1, calls.len());
    // The second pass's requirements and media go to Yomitan's note builder
    assert_eq!(json!([{"type": "audio"}]), calls[0]["requirements"]);
    assert_eq!(media, calls[0]["media"]);
}

#[test]
fn a_renderer_on_the_dictionaries_is_one() {
    fn renderer<R: NoteRenderer>() {}
    renderer::<YomitanRenderer<&'static DictionaryDb, fn(&str, Value) -> io::Result<Value>>>();
}
