use serde_json::json;

use super::*;
use crate::anki::anki_backend::Note;
use crate::anki::anki_connect::AnkiConnect;
use crate::anki::anki_settings::AnkiSettings;
use crate::settings::memory_store::MemoryStore;
use crate::stats::lookup_history::tests::TempDir;

type Client = AnkiConnect<Box<dyn Fn(&str) -> String + Send + Sync>>;

/// 食べる learning (not new), 使う new
fn client() -> Client {
    AnkiConnect::with_transport(
        None,
        Box::new(|body: &str| {
            let request: Value = serde_json::from_str(body).unwrap();
            let params = &request["params"];
            let words = [(1i64, ("食べる", false)), (2, ("使う", true))];
            let result = match request["action"].as_str().unwrap() {
                "findNotes" => {
                    let query = params["query"].as_str().unwrap();
                    let found: Vec<i64> = words
                        .iter()
                        .filter(|(_, (_, new))| {
                            if query.contains("-is:new") {
                                !new
                            } else if query.contains("is:new") {
                                *new
                            } else {
                                true
                            }
                        })
                        .map(|(id, _)| *id)
                        .collect();
                    json!(found)
                }
                "notesModTime" => Value::Array(words.iter().map(|(id, _)| json!({"noteId": id, "mod": 10})).collect()),
                "notesInfo" => Value::Array(
                    params["notes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|id| {
                            let id = id.as_i64().unwrap();
                            let word = words.iter().find(|(i, _)| *i == id).unwrap().1.0;
                            json!({"noteId": id, "modelName": "Vocab", "tags": [], "mod": 10,
                                "fields": {"Word": {"value": word, "order": 0}}})
                        })
                        .collect(),
                ),
                _ => json!([]),
            };
            json!({"result": result, "error": null}).to_string()
        }) as Box<dyn Fn(&str) -> String + Send + Sync>,
    )
}

fn rules() -> Vec<MarkRule> {
    vec![
        MarkRule::new("learning", "Learning", "-is:new", "#ffa600"),
        MarkRule::new("new", "New", "is:new", "#408cff"),
    ]
}

fn config() -> Config {
    Config::new("\"deck:Japanese\"", rules(), vec!["Word".into()], "", "http://127.0.0.1:8765")
}

fn no_script(_: &str, _: &[Note]) -> Vec<ScriptResult> {
    Vec::new()
}

fn file(folder: &TempDir) -> KnownWordsFile {
    KnownWordsFile::new(folder.0.join("marks.json"), folder.0.join("marks-notes.json"))
}

#[tokio::test]
async fn a_syncs_words_are_marked_and_kept() {
    let folder = TempDir::new("marks");
    let (store, anki) = (MemoryStore::new(), MemoryStore::new());
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    settings.set_rules(&rules());
    settings.set_memory_levels(false);
    let client = client();

    let known = file(&folder);
    assert_eq!(None, known.sync_info());
    assert!(known.matcher(&settings, &[] as &[&str]).is_none());
    let synced = known.sync(&MarkSync::new(&client, no_script), &config()).await.unwrap();
    assert!(synced.changed);
    assert_eq!(2, synced.info.words);
    let marks: Vec<(String, usize)> = known
        .matcher(&settings, &[] as &[&str])
        .unwrap()
        .find("ご飯を食べた。箸を使う。")
        .into_iter()
        .map(|m| (m.entry.rule_id, m.start))
        .collect();
    assert_eq!(vec![("learning".to_string(), 3), ("new".to_string(), 9)], marks);
    assert_eq!(Some("Learning".to_string()), known.rule(&settings, "食べる").map(|m| m.rule.name));
    assert!(known.in_anki("使う"));
    assert!(!known.in_anki("飲む"));

    // Read again from its file, as after a restart; the same words again aren't a change
    let again = file(&folder);
    assert_eq!(Some(2), again.sync_info().map(|i| i.words));
    assert!(again.in_anki("食べる"));
    assert!(!again.sync(&MarkSync::new(&client, no_script), &config()).await.unwrap().changed);
}

#[tokio::test]
async fn words_looked_up_often_are_marked_unless_theyre_in_anki() {
    let folder = TempDir::new("marks");
    let (store, anki) = (MemoryStore::new(), MemoryStore::new());
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    settings.set_rules(&rules());
    settings.set_memory_levels(false);
    let client = client();
    let known = file(&folder);
    known.sync(&MarkSync::new(&client, no_script), &config()).await.unwrap();
    settings.set_looked_up(true);
    let marks: Vec<String> = known
        .matcher(&settings, &["猫", "食べる"])
        .unwrap()
        .find("猫が食べる")
        .into_iter()
        .map(|m| m.entry.rule_id)
        .collect();
    assert_eq!(vec![LOOKED_UP.to_string(), "learning".to_string()], marks);
}

#[tokio::test]
async fn the_deck_kanji_and_the_rules_come_from_the_last_sync() {
    let folder = TempDir::new("marks");
    let (store, anki) = (MemoryStore::new(), MemoryStore::new());
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    settings.set_rules(&rules());
    let client = client();
    let known = file(&folder);
    assert!(known.deck_kanji(&settings).is_none());
    known.sync(&MarkSync::new(&client, no_script), &config()).await.unwrap();
    let deck = known.deck_kanji(&settings).unwrap();
    assert_eq!(Some("learning"), deck.rule("食"));
    assert_eq!(Some("new"), deck.rule("使"));
    // A word in kana found in the other kana
    assert!(!known.in_anki("たべる"));
    // A file that can't be read is as none
    std::fs::write(folder.0.join("marks.json"), "{").unwrap();
    assert_eq!(None, file(&folder).sync_info());
}

#[test]
fn a_sync_can_run_on_any_tokio_worker() {
    fn send<T: Send>(_: T) {}
    let folder = TempDir::new("marks");
    let client = client();
    let known = file(&folder);
    let sync = MarkSync::new(&client, no_script);
    let config = config();
    send(known.sync(&sync, &config));
}
