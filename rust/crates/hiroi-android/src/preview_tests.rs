use hiroi_core::anki::example_sentences::ExampleSentences;

use super::*;
use crate::bridge::FakeBridge;
use crate::test_support::{TempDir, example_db};

/// hiroi-anki.js stood in for: {expression} is the word, {document-title} the page's, each card
/// needs audio and a screenshot
fn templates() -> Arc<FakeBridge> {
    FakeBridge::new(|method, args| {
        assert_eq!("templates", method);
        let call: Value = serde_json::from_str(args).unwrap();
        assert_eq!("createNote", call["method"]);
        let request = &call["args"];
        let word = request["dictionaryEntry"]["headwords"][0]["term"].as_str().unwrap().to_string();
        let title = request["context"]["documentTitle"].as_str().unwrap().to_string();
        let fields: serde_json::Map<String, Value> = request["cardFormat"]["fields"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, f)| {
                let value = f["value"]
                    .as_str()
                    .unwrap()
                    .replace("{expression}", &word)
                    .replace("{document-title}", &title);
                (name.clone(), json!(value))
            })
            .collect();
        let note = json!({"fields": fields, "errors": [], "requirements": [{"type": "audio"}, {"type": "screenshot"}, {"type": "audio"}]});
        Some(json!([note]).to_string())
    })
}

fn preview<'a>(db: &'a Arc<DictionaryDb>, comments: &'a WordComments) -> Preview<'a> {
    let none = || -> Arc<dyn KeyValueStore> { Arc::new(Store(FakeBridge::new(|_, _| None))) };
    Preview {
        db,
        comments,
        examples: Arc::new(ExampleSentences::with_corpus(|_: &str| None, || None)),
        settings: none(),
        anki: none(),
        zone: Zone::UTC,
    }
}

fn args(text: &str) -> Value {
    json!({
        "text": text,
        "fields": {"Word": "{expression}", "Note": "{comment}", "Title": "{document-title}"},
        "templates": null,
        "documentTitle": "Hiroi",
        "commentSample": "A comment",
        "hiroiVersion": "1.0",
    })
}

#[test]
fn fills_the_fields_for_the_first_word_of_the_text() {
    let temp = TempDir::new();
    let db = example_db(&temp);
    let comments = WordComments::new(temp.0.join("comments.json"));
    let bridge = templates();
    let note = crate::runtime()
        .block_on(preview(&db, &comments).fill(&args("Try 勉強"), KotlinTemplates(bridge.clone())))
        .unwrap();
    assert_eq!("勉強", note["word"]);
    assert_eq!(json!({"Word": "勉強", "Note": "A comment", "Title": "Hiroi"}), note["fields"]);
    assert_eq!(json!([]), note["errors"]);
    // Each kind of media once
    assert_eq!(json!(["audio", "screenshot"]), note["media"]);
    // Its own comment, once it has one
    comments.set("勉強", "べんきょう", "study");
    let note = crate::runtime()
        .block_on(preview(&db, &comments).fill(&args("勉強"), KotlinTemplates(bridge)))
        .unwrap();
    assert_eq!("study", note["fields"]["Note"]);
}

#[test]
fn has_nothing_without_a_japanese_word() {
    let temp = TempDir::new();
    let db = example_db(&temp);
    let comments = WordComments::new(temp.0.join("comments.json"));
    let fill = |text: &str| {
        crate::runtime()
            .block_on(preview(&db, &comments).fill(&args(text), KotlinTemplates(templates())))
            .unwrap()
    };
    assert_eq!(Value::Null, fill("no Japanese"));
    // A Japanese text the dictionary hasn't
    assert_eq!(Value::Null, fill("ゞゞ"));
}
