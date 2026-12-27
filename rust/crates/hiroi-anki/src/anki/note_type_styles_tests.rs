//! No Kotlin tests of its own; these are mine.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::anki::anki_connect::AnkiConnect;

const SHEET_A: &str = r#".yomitan-glossary [data-dictionary="A"] b { color: red; }"#;
const SHEET_B: &str = r#".yomitan-glossary [data-dictionary="B"] i { margin: 0; }"#;

fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("note-type-styles-{}-{name}.json", std::process::id()))
}

#[test]
fn hashes_as_java() {
    assert_eq!(0, java_hash(""));
    assert_eq!(99162322, java_hash("hello"));
    assert_eq!(java_hash("日本"), ('日' as i32).wrapping_mul(31).wrapping_add('本' as i32));
}

#[test]
fn keeps_each_dictionarys_latest_sheet_and_whether_it_was_copied() {
    let file = temp_file("keeps");
    let _ = std::fs::remove_file(&file);
    let styles = NoteTypeStyles::new(&file);
    assert_eq!(None, styles.section());
    assert!(!styles.changed_since_copied());
    assert!(styles.add(&[SHEET_A.to_string()]).unwrap());
    assert!(!styles.add(&[SHEET_A.to_string()]).unwrap());
    assert!(styles.changed_since_copied());
    styles.copied().unwrap();
    assert!(!styles.changed_since_copied());
    let new_a = SHEET_A.replace("red", "blue");
    assert!(styles.add(&[new_a.clone(), SHEET_B.to_string()]).unwrap());
    assert_eq!(vec![("A", new_a.as_str()), ("B", SHEET_B)], styles.sheets().iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>());
    assert!(styles.changed_since_copied());
    let _ = std::fs::remove_file(&file);
}

#[tokio::test]
async fn puts_the_sheets_into_the_note_types_styling() {
    let file = temp_file("apply");
    let _ = std::fs::remove_file(&file);
    let styles = NoteTypeStyles::new(&file);
    let css: Arc<Mutex<String>> = Arc::new(Mutex::new(".card { }".to_string()));
    let stored = css.clone();
    let anki = AnkiConnect::with_transport(None, move |body: &str| {
        let request: Value = serde_json::from_str(body).unwrap();
        let result = match request["action"].as_str().unwrap() {
            "modelStyling" => json!({"css": stored.lock().unwrap().clone()}),
            "updateModelStyling" => {
                *stored.lock().unwrap() = request["params"]["model"]["css"].as_str().unwrap().to_string();
                Value::Null
            }
            _ => panic!("unexpected action"),
        };
        json!({"result": result, "error": null}).to_string()
    });
    assert_eq!(None, styles.apply(&anki, "Vocab").await.unwrap());
    styles.add(&[SHEET_A.to_string()]).unwrap();
    assert!(styles.needs_applying("Vocab"));
    assert_eq!(Some(true), styles.apply(&anki, "Vocab").await.unwrap());
    assert!(!styles.needs_applying("Vocab"));
    assert!(css.lock().unwrap().contains(SHEET_A));
    // Already there: not written again
    assert_eq!(Some(false), styles.apply(&anki, "Vocab").await.unwrap());
    let _ = std::fs::remove_file(&file);
}
