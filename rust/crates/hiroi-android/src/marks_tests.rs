use hiroi_core::settings::memory_store::MemoryStore;

use super::*;
use crate::bridge::FakeBridge;
use crate::test_support::TempDir;

/// Anki as AnkiBridge answers: notes 1 (猫, mature), 2 (勉強, learning) and 3 (食べる, new);
/// the field script gives each note's word in kana
fn anki() -> Arc<FakeBridge> {
    FakeBridge::new(|method, args| {
        let a: Value = serde_json::from_str(args).unwrap_or_default();
        let note = |id: i64, word: &str| json!({"id": id, "fields": {"Word": word}, "modelName": "Vocab", "tags": [], "mod": 100 + id});
        Some(
            match method {
                "anki.findNotes" => {
                    let query = a[0].as_str().unwrap();
                    if query.contains("ivl") {
                        json!([1])
                    } else if query.contains("-is:new") {
                        json!([1, 2])
                    } else if query.contains("is:new") {
                        json!([3])
                    } else {
                        json!([])
                    }
                }
                "anki.notesModTime" => Value::Null,
                "anki.notesInfo" => Value::Array(
                    a[0].as_array()
                        .unwrap()
                        .iter()
                        .map(|id| match id.as_i64().unwrap() {
                            1 => note(1, "猫"),
                            2 => note(2, "勉強"),
                            _ => note(3, "食べる"),
                        })
                        .collect(),
                ),
                "fieldScript" => json!({"results": [{"words": ["ねこ"]}]}),
                _ => return None,
            }
            .to_string(),
        )
    })
}

fn stores() -> MarkStores {
    MarkStores {
        marks: Arc::new(MemoryStore::new()),
        anki: Arc::new(MemoryStore::new()),
    }
}

fn synced(temp: &TempDir, stores: &MarkStores) -> Arc<KnownWordsFile> {
    let file = file_of(&temp.0, 0);
    let answer = crate::runtime().block_on(ask(&file, stores, anki(), "sync", &Value::Null)).unwrap();
    assert_eq!(3, answer["info"]["notes"]);
    assert_eq!(Value::Bool(true), answer["changed"]);
    file
}

#[test]
fn syncs_the_words_and_finds_them_in_text() {
    let temp = TempDir::new();
    let stores = stores();
    let history = LookupHistory::new(temp.0.join("lookups.tsv"));
    let run = |kind: &str, args: Value| run(&temp.0, 0, &stores, &history, kind, &args).unwrap();
    assert_eq!(None, run("syncInfo", Value::Null));
    assert_eq!(None, run("find", json!(["猫"])));
    synced(&temp, &stores);
    let info = run("syncInfo", Value::Null).unwrap();
    assert_eq!(3, info["notes"]);
    // The settings as they were synced
    assert_eq!(Some(info["signature"].clone()), run("signature", Value::Null));
    assert_eq!(Some(json!([true, false])), run("inAnki", json!(["猫", "犬"])));
    // UTF-16 positions after 𠮟; 猫 is mature (the first rule of its), 勉強 learning, conjugated
    let found = run("find", json!(["𠮟る猫が勉強した", "犬"])).unwrap();
    assert_eq!(json!([[[3, 4, "猫", "mature", 1], [5, 9, "勉強", "learning", 2]], []]), found);
}

#[test]
fn words_looked_up_often_are_marked_too() {
    let temp = TempDir::new();
    let stores = stores();
    stores
        .marks
        .edit()
        .put_boolean("looked_up", true)
        .put_int("looked_up_min", 2)
        .apply();
    synced(&temp, &stores);
    let history = LookupHistory::new(temp.0.join("lookups.tsv"));
    history.looked_up("犬", "いぬ", 1);
    history.looked_up("犬", "いぬ", 2);
    let found = run(&temp.0, 0, &stores, &history, "find", &json!(["犬と猫"])).unwrap().unwrap();
    assert_eq!(json!([[0, 1, "犬", "looked up", -1], [2, 3, "猫", "mature", 1]]), found[0]);
}

#[test]
fn tells_the_results_a_words_and_a_kanjis_rule() {
    let temp = TempDir::new();
    let stores = stores();
    let file = synced(&temp, &stores);
    let settings = stores.settings();
    let rule = word_rule(&file, &settings, "猫").unwrap();
    assert_eq!("Mature", rule.name);
    assert_eq!(None, word_rule(&file, &settings, "犬"));
    assert_eq!(Some("Learning".to_string()), kanji_rule(&file, &settings, "勉").map(|r| r.0));
    assert_eq!(
        vec!["勉強".to_string()],
        deck_words(&file, &settings, "強").into_iter().map(|w| w.0).collect::<Vec<_>>()
    );
    // Marking off: no rule
    stores.marks.edit().put_boolean("enabled", false).apply();
    assert_eq!(None, word_rule(&file, &stores.settings(), "猫"));
}

#[test]
fn checks_rules_and_tries_notes_with_the_field_script() {
    let temp = TempDir::new();
    let stores = stores();
    let file = file_of(&temp.0, 0);
    let ask = |kind: &str, args: Value| crate::runtime().block_on(ask(&file, &stores, anki(), kind, &args)).unwrap();
    let rules = ask("checkRules", Value::Null);
    assert_eq!(json!(1), rules["mature"]);
    assert_eq!(json!(2), rules["learning"]);
    stores.marks.edit().put_string("field_script", Some("return ['ねこ']")).apply();
    let notes = ask("testNotes", json!("prop:ivl>=21"));
    assert_eq!(json!([{"id": 1, "fields": ["猫"], "script": {"words": ["ねこ"]}}]), notes);
}

#[test]
fn copies_and_forgets_a_profiles_words() {
    let temp = TempDir::new();
    let stores = stores();
    let history = LookupHistory::new(temp.0.join("lookups.tsv"));
    synced(&temp, &stores);
    run(&temp.0, 0, &stores, &history, "copy", &json!([0, 1])).unwrap();
    assert!(file_of(&temp.0, 1).in_anki("猫"));
    run(&temp.0, 0, &stores, &history, "remove", &json!(1)).unwrap();
    assert!(!file_of(&temp.0, 1).in_anki("猫"));
    assert!(file_of(&temp.0, 0).in_anki("猫"));
}

#[test]
fn makes_the_kanji_page_coloured_by_the_deck() {
    let temp = TempDir::new();
    let stores = stores();
    let file = synced(&temp, &stores);
    let kanji = MemoryStore::new();
    let colors = json!(["#000", "#666", "#08f", "#fff"]);
    let pages = kanji_page(&file, &stores, &kanji, "pages", &json!({"colors": colors})).unwrap();
    assert!(pages["grid"].as_str().unwrap().contains("勉"));
    assert!(pages["radicals"].as_str().unwrap().contains("<html") || pages["radicals"].as_str().unwrap().contains("<!"));
    kanji.edit().put_boolean("kanken", true).apply();
    let kanken = kanji_page(&file, &stores, &kanji, "pages", &json!({"colors": colors})).unwrap();
    assert!(pages["grid"].as_str().unwrap().contains(">N5</a>") && kanken["grid"].as_str().unwrap().contains(">pre-2</a>"));
    let update = kanji_page(
        &file,
        &stores,
        &kanji,
        "update",
        &json!({"colors": colors, "chosen": ["一"], "query": ""}),
    )
    .unwrap();
    assert!(update.as_str().is_some());
    let common = kanji_page(
        &file,
        &stores,
        &kanji,
        "commonWords",
        &json!({"colors": colors, "kanji": "勉", "words": [["勉強", "べんきょう"]]}),
    )
    .unwrap();
    assert!(!common.as_str().unwrap().is_empty());
    assert!(kanji_page(&file, &stores, &kanji, "radicalNames", &json!("一")).unwrap().is_array());
    assert_eq!(
        Value::Null,
        kanji_page(&file, &stores, &kanji, "radicalNames", &json!("x")).unwrap()
    );
    assert!(kanji_page(&file, &stores, &kanji, "nothing", &Value::Null).is_err());
}

#[test]
fn picks_kanji_to_practise_writing() {
    let temp = TempDir::new();
    let stores = stores();
    let file = synced(&temp, &stores);
    let kanji = MemoryStore::new();
    let page = |kind: &str, args: Value| kanji_page(&file, &stores, &kanji, kind, &args).unwrap();
    let rules = page("practiceRules", Value::Null);
    let count = |id: &str| rules.as_array().unwrap().iter().find(|r| r["id"] == id).unwrap()["kanji"].as_u64().unwrap();
    // 猫 is mature, 勉強 learning
    assert_eq!((1, 2), (count("mature"), count("learning")));
    assert_eq!(json!([{"kanji": "猫", "words": ["猫"]}]), page("practiceSet", json!({"source": "deck", "rules": ["mature"]})));
    let learning = page("practiceSet", json!({"source": "deck", "rules": ["learning"]}));
    assert_eq!(2, learning.as_array().unwrap().len());
    assert_eq!(json!(["勉強"]), learning[0]["words"]);
    let n5 = page("practiceSet", json!({"source": "jlpt", "level": 5}));
    assert!(n5.as_array().unwrap().len() > 70 && n5.as_array().unwrap().iter().any(|k| k["kanji"] == "日"));
    let pre2 = page("practiceSet", json!({"source": "kanken", "level": "pre-2"}));
    assert_eq!(328, pre2.as_array().unwrap().len());
    // A list as it is, each once, only kanji whose strokes are known
    assert_eq!(
        json!([{"kanji": "強", "words": ["勉強"]}, {"kanji": "犬", "words": []}]),
        page("practiceSet", json!({"source": "list", "kanji": ["強", "x", "強", "犬"]}))
    );
}
