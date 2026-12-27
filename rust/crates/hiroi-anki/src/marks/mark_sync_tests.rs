use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use serde_json::json;

use super::*;
use crate::anki::anki_connect::AnkiConnect;
use crate::marks::mark_settings::{rule_query, union_query};

/// A note: its Word field, whether it's new, and when it was last edited.
struct FakeNote {
    word: String,
    new: bool,
    mod_time: i64,
    glossary: String,
}

fn fake(word: &str, new: bool, glossary: &str) -> FakeNote {
    FakeNote {
        word: word.into(),
        new,
        mod_time: 10,
        glossary: glossary.into(),
    }
}

struct Anki {
    notes: IndexMap<i64, FakeNote>,
    mod_times: bool,
    actions: Vec<String>,
    read: Vec<i64>,
}

type Client = AnkiConnect<Box<dyn Fn(&str) -> String + Send + Sync>>;

/// Understands the rule searches below: "is:new", "-is:new" and "bad:" (an invalid search).
fn client(anki: Arc<Mutex<Anki>>) -> Client {
    AnkiConnect::with_transport(
        None,
        Box::new(move |body: &str| {
            let request: Value = serde_json::from_str(body).unwrap();
            let action = request["action"].as_str().unwrap().to_string();
            let mut anki = anki.lock().unwrap();
            anki.actions.push(action.clone());
            let params = &request["params"];
            let result = match action.as_str() {
                "findNotes" => {
                    let query = params["query"].as_str().unwrap();
                    if query.contains("bad:") {
                        return json!({"result": null, "error": "invalid search"}).to_string();
                    }
                    let found: Vec<i64> = anki
                        .notes
                        .iter()
                        .filter(|(_, n)| {
                            if query.contains("-is:new") {
                                !n.new
                            } else if query.contains("is:new") {
                                n.new
                            } else {
                                true
                            }
                        })
                        .map(|(id, _)| *id)
                        .collect();
                    json!(found)
                }
                "notesModTime" => {
                    if !anki.mod_times {
                        return json!({"result": null, "error": "unsupported action"}).to_string();
                    }
                    let ids = params["notes"].as_array().unwrap();
                    Value::Array(
                        ids.iter()
                            .map(|id| json!({"noteId": id, "mod": anki.notes[&id.as_i64().unwrap()].mod_time}))
                            .collect(),
                    )
                }
                "notesInfo" => {
                    let ids: Vec<i64> = params["notes"].as_array().unwrap().iter().map(|i| i.as_i64().unwrap()).collect();
                    let mut out = Vec::new();
                    for id in ids {
                        anki.read.push(id);
                        let n = &anki.notes[&id];
                        out.push(json!({
                            "noteId": id, "modelName": "Vocab", "tags": [],
                            "fields": {"Word": {"value": n.word, "order": 0}, "Glossary": {"value": n.glossary, "order": 1}},
                            "mod": n.mod_time,
                        }));
                    }
                    Value::Array(out)
                }
                _ => panic!("unexpected action {action}"),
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

struct Fixture {
    anki: Arc<Mutex<Anki>>,
    client: Client,
    config: Config,
}

fn no_script(_: &str, _: &[Note]) -> Vec<ScriptResult> {
    panic!("no script")
}

impl Fixture {
    fn new() -> Self {
        let notes: IndexMap<i64, FakeNote> = [
            (1, fake("食べる", false, "")),
            (2, fake("使う[つかう]", true, "")),
            (3, fake("<b>友達</b>", false, "forms: 友だち")),
        ]
        .into_iter()
        .collect();
        let anki = Arc::new(Mutex::new(Anki {
            notes,
            mod_times: true,
            actions: Vec::new(),
            read: Vec::new(),
        }));
        let config = Config::new("\"deck:Japanese\"", rules(), vec!["Word".into()], "", "http://127.0.0.1:8765");
        Fixture {
            client: client(anki.clone()),
            anki,
            config,
        }
    }

    async fn sync(&self) -> io::Result<SyncResult> {
        self.sync_with(&self.config, None, 1000).await
    }

    async fn sync_with(&self, config: &Config, cache: Option<&NoteCache>, now: i64) -> io::Result<SyncResult> {
        MarkSync::new(&self.client, no_script).run(config, cache, now).await
    }

    fn read(&self) -> Vec<i64> {
        self.anki.lock().unwrap().read.clone()
    }

    fn clear_read(&self) {
        self.anki.lock().unwrap().read.clear();
    }
}

fn rn(rule: &str, note: i64) -> RuleNote {
    RuleNote::new(rule, note)
}

#[tokio::test]
async fn gives_each_word_the_rules_its_notes_match() {
    let f = Fixture::new();
    let result = f.sync().await.unwrap();
    let expected: Dict = [
        ("食べる".to_string(), vec![rn("learning", 1)]),
        ("友達".to_string(), vec![rn("learning", 3)]),
        ("使う".to_string(), vec![rn("new", 2)]),
    ]
    .into_iter()
    .collect();
    assert_eq!(expected, result.dict);
    assert_eq!(3, result.info.notes);
    assert_eq!(3, result.info.words);
    assert_eq!(3, result.info.read);
}

#[tokio::test]
async fn searches_the_notes_memory_only_when_asked() {
    let f = Fixture::new();
    let searches = || f.anki.lock().unwrap().actions.iter().filter(|a| *a == "findNotes").count();
    let without = f.sync().await.unwrap();
    assert!(without.memory.is_empty());
    let before = searches();
    // The fake finds every note for these searches: the lowest level, due, learning…
    let with = f
        .sync_with(
            &Config {
                memory: true,
                ..f.config.clone()
            },
            None,
            1000,
        )
        .await
        .unwrap();
    assert_eq!(
        [1, 2, 3].into_iter().collect::<std::collections::HashSet<i64>>(),
        with.memory.keys().copied().collect()
    );
    assert_eq!(Some(0), with.memory[&1].level);
    assert_eq!(2 + 11, searches() - before);
    assert!(with.info.signature != without.info.signature);
}

#[tokio::test]
async fn reads_only_notes_that_are_new_or_edited() {
    let f = Fixture::new();
    let first = f.sync().await.unwrap();
    f.clear_read();
    {
        let mut anki = f.anki.lock().unwrap();
        let note = anki.notes.get_mut(&2).unwrap();
        note.word = "使用".into();
        note.mod_time = 20;
    }
    let second = f.sync_with(&f.config, Some(&first.cache), 2000).await.unwrap();
    assert_eq!(vec![2], f.read());
    assert_eq!(1, second.info.read);
    assert!(second.dict.contains_key("使用"));
    // Rule searches run every time: the card moved from new to learning.
    f.anki.lock().unwrap().notes.get_mut(&2).unwrap().new = false;
    assert_eq!(
        Some(&vec![rn("learning", 2)]),
        f.sync_with(&f.config, Some(&second.cache), 3000).await.unwrap().dict.get("使用")
    );
}

#[tokio::test]
async fn without_edit_times_rereads_everything_once_a_day() {
    let f = Fixture::new();
    f.anki.lock().unwrap().mod_times = false;
    let first = f.sync().await.unwrap();
    f.clear_read();
    f.sync_with(&f.config, Some(&first.cache), 2000).await.unwrap();
    assert_eq!(Vec::<i64>::new(), f.read());
    f.sync_with(&f.config, Some(&first.cache), 1000 + 25 * 60 * 60 * 1000)
        .await
        .unwrap();
    assert_eq!(vec![1, 3, 2], f.read());
}

#[tokio::test]
async fn changed_fields_invalidate_the_cache() {
    let f = Fixture::new();
    let first = f.sync().await.unwrap();
    f.clear_read();
    let config = Config {
        fields: vec!["Word".into(), "Glossary".into()],
        ..f.config.clone()
    };
    f.sync_with(&config, Some(&first.cache), 2000).await.unwrap();
    assert_eq!(3, f.read().len());
}

#[tokio::test]
async fn adds_the_field_scripts_words() {
    let f = Fixture::new();
    let script = |_: &str, batch: &[Note]| -> Vec<ScriptResult> {
        batch
            .iter()
            .map(|note| {
                ScriptResult::words(vec![
                    note.fields["Glossary"]
                        .strip_prefix("forms: ")
                        .unwrap_or(&note.fields["Glossary"])
                        .to_string(),
                ])
            })
            .collect()
    };
    let config = Config {
        field_script: "return ...".into(),
        ..f.config.clone()
    };
    let result = MarkSync::new(&f.client, script).run(&config, None, 1000).await.unwrap();
    assert_eq!(Some(&vec![rn("learning", 3)]), result.dict.get("友だち"));
    // Only the chosen fields' words, without the other spellings
    assert_eq!(
        ["食べる", "使う", "友達"].into_iter().collect::<std::collections::HashSet<_>>(),
        result.field_dict.keys().map(String::as_str).collect()
    );
    assert_eq!(Some(&vec![rn("learning", 3)]), result.field_dict.get("友達"));
}

#[tokio::test]
async fn rereads_notes_cached_without_which_words_are_the_fields() {
    let f = Fixture::new();
    let cache = f.sync().await.unwrap().cache;
    let old = NoteCache {
        notes: cache
            .notes
            .iter()
            .map(|(id, note)| {
                (
                    *id,
                    CachedNote {
                        fields: -1,
                        ..note.clone()
                    },
                )
            })
            .collect(),
        ..cache.clone()
    };
    f.clear_read();
    f.sync_with(&f.config, Some(&old), 2000).await.unwrap();
    assert_eq!(3, f.read().len());
}

#[tokio::test]
async fn a_failing_field_script_stops_the_sync() {
    let f = Fixture::new();
    let config = Config {
        field_script: "throw 1".into(),
        ..f.config.clone()
    };
    let script = |_: &str, batch: &[Note]| batch.iter().map(|_| ScriptResult::error("boom")).collect::<Vec<_>>();
    let error = MarkSync::new(&f.client, script).run(&config, None, 1000).await.unwrap_err();
    assert!(AnkiException::is(&error));
    assert_eq!("Field script failed on note 1: boom", error.to_string());
}

#[tokio::test]
async fn names_the_rule_with_an_invalid_search() {
    let f = Fixture::new();
    let mut bad_rules = rules();
    bad_rules.push(MarkRule::new("x", "Broken", "bad:", "#000000"));
    let bad = Config {
        rules: bad_rules,
        ..f.config.clone()
    };
    let error = f.sync_with(&bad, None, 1000).await.unwrap_err();
    assert!(AnkiException::is(&error));
    assert_eq!("Rule \"Broken\": invalid search", error.to_string());
    let checked = MarkSync::new(&f.client, |_: &str, _: &[Note]| Vec::new())
        .check_rules(&bad.base_query, &bad.rules)
        .await;
    assert_eq!(2, *checked["learning"].as_ref().unwrap());
    assert!(checked["x"].is_err());
}

#[test]
fn uses_the_first_field_when_none_is_chosen() {
    let note = Note::new(
        1,
        [("Expression", "犬"), ("Meaning", "dog")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    );
    assert_eq!(vec!["犬"], note_words(&note, &[], &[]));
    assert_eq!(vec!["犬"], note_words(&note, &["Missing".to_string()], &[]));
}

#[tokio::test]
async fn note_cache_survives_json() {
    let f = Fixture::new();
    let cache = f.sync().await.unwrap().cache;
    let json: Value = serde_json::from_str(&cache.to_json().to_string()).unwrap();
    assert_eq!(Some(cache), NoteCache::from_json(&json));
}

#[test]
fn rule_queries_combine_the_base_filter() {
    assert_eq!(Some("(deck:A) (is:new)".to_string()), rule_query("deck:A", "is:new"));
    assert_eq!(Some("(deck:A)".to_string()), rule_query("deck:A", " "));
    assert_eq!(None, rule_query("", ""));
    let rules = rules();
    let no_query = MarkRule {
        query: String::new(),
        ..rules[0].clone()
    };
    assert_eq!(
        Some("((deck:A) (is:new)) OR ((deck:A))".to_string()),
        union_query("deck:A", &[rules[1].clone(), no_query])
    );
}

#[test]
fn sync_info_survives_json() {
    let info = SyncInfo {
        notes: 3,
        words: 5,
        read: 2,
        time: 1_700_000_000_000,
        signature: "[\"deck:A\"]".into(),
    };
    let json: Value = serde_json::from_str(&info.to_json().to_string()).unwrap();
    assert_eq!(Some(info), SyncInfo::from_json(&json));
}

#[test]
fn a_sync_can_run_on_any_tokio_worker() {
    fn send<T: Send>(_: T) {}
    let f = Fixture::new();
    let sync = MarkSync::new(&f.client, no_script);
    send(sync.run(&f.config, None, 0));
}
