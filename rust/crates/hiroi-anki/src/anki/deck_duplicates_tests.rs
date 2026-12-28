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

fn of(notes: &[Note], format: &CardFormat) -> Vec<Duplicate> {
    let words: Vec<(i64, NoteWord)> = notes.iter().map(|n| (n.id, note_word(n, format, None))).collect();
    super::of(words.iter().map(|(id, word)| (*id, word)))
}

/// Notes' ids, words and when they were edited
type Notes = Arc<Mutex<Vec<(i64, String, i64)>>>;

/// An Anki with `notes`, which can or can't tell when they were edited, and how many notes each
/// notesInfo asked it for
fn anki_with(notes: &Notes, tells_mod_time: bool) -> (impl AnkiBackend, Arc<Mutex<Vec<usize>>>) {
    let asked: Arc<Mutex<Vec<usize>>> = Arc::default();
    let (notes, log) = (notes.clone(), asked.clone());
    let anki = AnkiConnect::with_transport(None, move |body: &str| {
        let request: Value = serde_json::from_str(body).unwrap();
        let notes = notes.lock().unwrap();
        let wanted = || {
            let ids: Vec<i64> = request["params"]["notes"].as_array().unwrap().iter().map(|id| id.as_i64().unwrap()).collect();
            notes.iter().filter(move |n| ids.contains(&n.0))
        };
        let result = match request["action"].as_str().unwrap() {
            "findNotes" => json!(notes.iter().map(|n| n.0).collect::<Vec<_>>()),
            "notesModTime" if tells_mod_time => json!(wanted().map(|n| json!({"noteId": n.0, "mod": n.2})).collect::<Vec<_>>()),
            "notesModTime" => return json!({"result": null, "error": "unsupported action"}).to_string(),
            "notesInfo" => {
                log.lock().unwrap().push(request["params"]["notes"].as_array().unwrap().len());
                json!(wanted().map(|n| json!({"noteId": n.0, "modelName": "Vocab", "fields": {"Word": {"value": n.1, "order": 0}}})).collect::<Vec<_>>())
            }
            _ => panic!("unexpected action"),
        };
        json!({"result": result, "error": null}).to_string()
    });
    (anki, asked)
}

#[tokio::test]
async fn only_notes_added_or_edited_since_are_read_again() {
    let notes: Notes = Arc::new(Mutex::new((1..=450).map(|id| (id, format!("語{id}"), 1)).collect()));
    let (anki, asked) = anki_with(&notes, true);
    let mut words = DeckWords::default();
    let mut found = async |format: &CardFormat| find(&anki, format, &mut words, 0).await.unwrap();
    assert_eq!(Vec::<Duplicate>::new(), found(&format()).await);
    assert_eq!(vec![200, 200, 50], std::mem::take(&mut *asked.lock().unwrap()));
    found(&format()).await;
    assert_eq!(Vec::<usize>::new(), *asked.lock().unwrap());
    // One edited, one added
    notes.lock().unwrap()[1] = (2, "語1".to_string(), 2);
    notes.lock().unwrap().push((451, "語3".to_string(), 2));
    let expected = vec![Duplicate::new("語1", "", vec![1, 2]), Duplicate::new("語3", "", vec![3, 451])];
    assert_eq!(expected, found(&format()).await);
    assert_eq!(vec![2], std::mem::take(&mut *asked.lock().unwrap()));
    // One deleted
    notes.lock().unwrap().remove(0);
    assert_eq!(expected[1..], found(&format()).await);
    assert_eq!(Vec::<usize>::new(), *asked.lock().unwrap());
    // Another context field, other words
    found(&CardFormat { context_field: "Context".to_string(), ..format() }).await;
    assert_eq!(vec![200, 200, 50], *asked.lock().unwrap());
}

#[tokio::test]
async fn where_anki_cant_tell_edits_notes_are_read_again_after_an_hour() {
    let notes: Notes = Arc::new(Mutex::new(vec![(1, "友達".to_string(), 1), (2, "友達".to_string(), 1)]));
    let (anki, asked) = anki_with(&notes, false);
    let mut words = DeckWords::default();
    for (now, requests) in [(0, 1), (REREAD_MS - 1, 1), (REREAD_MS, 2)] {
        assert_eq!(vec![Duplicate::new("友達", "", vec![1, 2])], find(&anki, &format(), &mut words, now).await.unwrap());
        assert_eq!(requests, asked.lock().unwrap().len());
    }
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
            "notesModTime" => json!([{"noteId": 1, "mod": 1}, {"noteId": 2, "mod": 1}]),
            _ => panic!("unexpected action"),
        };
        json!({"result": result, "error": null}).to_string()
    });
    let mut words = DeckWords::default();
    assert_eq!(vec![Duplicate::new("友達", "", vec![1, 2])], find(&anki, &format(), &mut words, 0).await.unwrap());
    find(&anki, &CardFormat { check_all_models: true, ..format() }, &mut words, 0).await.unwrap();
    assert_eq!(vec!["\"deck:Mining\" \"note:Vocab\"", "\"deck:Mining\""], *queries.lock().unwrap());
    // Nothing to ask without a deck
    assert_eq!(Vec::<Duplicate>::new(), find(&anki, &CardFormat { deck: String::new(), ..format() }, &mut words, 0).await.unwrap());
    assert_eq!(2, queries.lock().unwrap().len());
}
