use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::anki::anki_connect::AnkiConnect;
use crate::anki::card_format::field_map;

fn format() -> CardFormat {
    CardFormat::new("Mining", "Vocab", field_map(&[("Word", "{expression}"), ("Meaning", "{glossary}"), ("Context", "")]))
}

fn note(id: i64, word: &str, context: &str) -> Note {
    Note { model_name: "Vocab".to_string(), ..Note::new(id, field_map(&[("Word", word), ("Meaning", ""), ("Context", context)])) }
}

#[test]
fn notes_with_the_same_word_are_duplicates() {
    let notes = [note(1, "友達", ""), note(2, "食べる", ""), note(3, "友達", ""), note(4, "いつ", "")];
    assert_eq!(vec![Duplicate::new("友達", "", vec![1, 3])], of(&notes, &format()));
}

#[test]
fn the_word_is_compared_without_html_or_furigana() {
    let notes = [note(1, "<b>友達</b>", ""), note(2, "友達[ともだち]", ""), note(3, "友達&nbsp;", "")];
    assert_eq!(vec![Duplicate::new("友達", "", vec![1, 2, 3])], of(&notes, &format()));
}

#[test]
fn empty_first_fields_are_no_duplicates() {
    assert_eq!(Vec::<Duplicate>::new(), of(&[note(1, "", ""), note(2, "<br>", "")], &format()));
}

#[test]
fn with_a_context_field_only_the_same_context_duplicates() {
    let notes = [note(1, "掛ける", "hang"), note(2, "掛ける", "multiply"), note(3, "掛ける", " hang "), note(4, "掛ける", "multiply")];
    // The context field unset: all four are one word's
    assert_eq!(vec![Duplicate::new("掛ける", "", vec![1, 2, 3, 4])], of(&notes, &format()));
    assert_eq!(
        vec![Duplicate::new("掛ける", "hang", vec![1, 3]), Duplicate::new("掛ける", "multiply", vec![2, 4])],
        of(&notes, &CardFormat { context_field: "Context".to_string(), ..format() })
    );
}

#[test]
fn unseen_are_those_with_a_note_not_hidden() {
    let friend = Duplicate::new("友達", "", vec![1, 3]);
    let when_ = Duplicate::new("いつ", "", vec![4, 5]);
    assert_eq!(vec![when_.clone()], unseen(&[friend.clone(), when_], &HashSet::from([1, 3])));
    // A third note for a word hidden before
    let more = Duplicate { ids: vec![1, 3, 6], ..friend };
    assert_eq!(vec![more.clone()], unseen(std::slice::from_ref(&more), &HashSet::from([1, 3])));
}

#[tokio::test]
async fn find_searches_the_deck_and_note_type() {
    let queries: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let log = queries.clone();
    let anki = AnkiConnect::with_transport(None, move |body: &str| {
        let request: Value = serde_json::from_str(body).unwrap();
        let params = &request["params"];
        let result = match request["action"].as_str().unwrap() {
            "findNotes" => {
                log.lock().unwrap().push(params["query"].as_str().unwrap().to_string());
                json!([1, 2])
            }
            "notesInfo" => Value::Array(
                params["notes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|id| json!({"noteId": id, "modelName": "Vocab", "fields": {"Word": {"value": "友達", "order": 0}}}))
                    .collect(),
            ),
            _ => panic!("unexpected action"),
        };
        json!({"result": result, "error": null}).to_string()
    });
    assert_eq!(vec![Duplicate::new("友達", "", vec![1, 2])], find(&anki, &format()).await.unwrap());
    find(&anki, &CardFormat { check_all_models: true, ..format() }).await.unwrap();
    assert_eq!(vec!["\"deck:Mining\" \"note:Vocab\"", "\"deck:Mining\""], *queries.lock().unwrap());
    // Nothing to ask without a deck
    assert_eq!(Vec::<Duplicate>::new(), find(&anki, &CardFormat { deck: String::new(), ..format() }).await.unwrap());
    assert_eq!(2, queries.lock().unwrap().len());
}
