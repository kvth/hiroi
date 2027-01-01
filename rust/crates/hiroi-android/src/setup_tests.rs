use std::io::Write;
use std::sync::Mutex;

use hiroi_core::translation::online_translation::HttpResponse;

use super::*;
use crate::bridge::FakeBridge;
use crate::test_support::{TempDir, example_db};
use hiroi_core::dictionary::zip_archive::{FileOptions, ZipWriter};

fn ran(kind: &str, args: Value) -> Value {
    run(None, None, kind, &args).unwrap()
}

#[test]
fn lists_the_markers_a_field_can_use() {
    let temp = TempDir::new();
    let db = example_db(&temp);
    let args = json!({
        "standard": ["expression", "glossary"],
        "templates": "{{#*inline \"expression\"}}x{{/inline}}{{#*inline \"my-own\"}}y{{/inline}}",
        "defaultTemplates": "{{#*inline \"expression\"}}x{{/inline}}",
    });
    let markers = strings(&run(Some(&db), None, "markers", &args).unwrap());
    assert_eq!(&markers[..2], ["expression", "glossary"]);
    assert!(markers.contains(&"sentence-translation".to_string()));
    assert!(markers.contains(&"marked-glossary".to_string()));
    assert!(markers.iter().any(|m| m.starts_with("single-glossary-hiroi-example")));
    assert_eq!(Some("my-own"), markers.last().map(String::as_str));
    assert_eq!(markers.len(), markers.iter().collect::<HashSet<_>>().len());
    let format = CardFormat::new(
        "D",
        "M",
        hiroi_core::anki::card_format::field_map(&[("Word", "{expression}"), ("X", "{nonsense}")]),
    );
    let unknown = run(
        Some(&db),
        None,
        "unknownMarkers",
        &json!({"format": format.to_json(), "templates": ""}),
    )
    .unwrap();
    assert!(strings(&unknown).contains(&"nonsense".to_string()));
    assert_eq!(json!(true), ran("isMarker", json!({"value": "{expression}"})));
    assert_eq!(json!(false), ran("isMarker", json!({"value": "{a} {b}"})));
    assert_eq!(
        json!("hiroi-example-dictionary"),
        ran("kebab", json!({"name": "Hiroi example dictionary"}))
    );
}

#[test]
fn tells_the_markers_groups_descriptions_and_suggestions() {
    let catalog = ran(
        "catalog",
        json!({"markers": ["expression", "glossary", "screenshot", "my-own"], "fields": ["Word"]}),
    );
    assert_eq!(json!(0), catalog["groups"]["expression"]);
    assert_eq!(json!(9), catalog["groups"]["my-own"]);
    assert!(catalog["descriptions"]["glossary"].is_string());
    assert_eq!("expression", catalog["suggestions"]["Word"][0]);
}

#[test]
fn tells_the_settings_lists() {
    let rows = ran("conjugationRows", Value::Null);
    assert!(!rows["rows"].as_array().unwrap().is_empty());
    assert!(!rows["default"].as_array().unwrap().is_empty());
    let sources = ran("exampleSources", Value::Null);
    assert_eq!(json!(["tatoeba", "immersion-kit"]), sources["sources"]);
    assert!(sources["labels"]["tatoeba"].is_string());
    assert_eq!(3, sources["downloads"].as_array().unwrap().len());
    let flags = ran("tabFlags", json!({"tabs": ["EN", "国語", "名前"]}));
    assert!(flags["flags"]["EN"].is_string());
    assert!(flags["flags"]["国語"].is_string());
    assert!(flags["flags"].get("名前").is_none());
    assert_eq!("国語", flags["japanese"]);
}

#[test]
fn reads_card_formats_from_a_yomitan_export() {
    let export = r#"{"version": 0, "options": {"profiles": [{"name": "Default", "options": {"anki": {"tags": ["yomitan"],
        "checkForDuplicates": true, "duplicateBehavior": "new", "duplicateScope": "collection", "cardFormats": [
        {"name": "Expression", "type": "term", "deck": "Lapis", "model": "Lapis", "fields": {"Expression": {"value": "{expression}"}}}]}}}]}}"#;
    let formats = ran("yomitanFormats", json!({ "json": export }));
    assert_eq!("Default: Expression", formats[0]["name"]);
    let format = CardFormat::from_json(formats[0]["format"].as_str().unwrap()).unwrap();
    assert_eq!("Lapis", format.deck);
    assert!(run(None, None, "yomitanFormats", &json!({"json": "nonsense"})).is_err());
}

#[test]
fn says_whats_new_since_the_version_seen() {
    let markdown = "# Changes\n\n## 1.1.0\n\n- **Later**: not in this build\n\n## 1.0.0\n\n- **Now**: this build's\n\n## 0.9.0\n\n- **Before**: older\n";
    let news = ran("changelog", json!({"markdown": markdown, "current": "1.0.0", "seen": "0.9.0"}));
    assert_eq!(Value::Bool(true), news["updated"]);
    let html = news["html"].as_str().unwrap();
    assert!(html.contains("Now") && html.contains("Before") && !html.contains("Later"));
    let first = ran("changelog", json!({"markdown": markdown, "current": "1.0.0", "seen": ""}));
    assert_eq!(Value::Bool(false), first["updated"]);
    assert_eq!("1.0.0", first["seen"]);
    let versions = ran("changelog", json!({"markdown": "", "current": "1.0.0", "seen": "0.9.0"}));
    assert_eq!(json!({"html": "", "updated": true, "seen": "0.9.0"}), versions);
}

#[test]
fn plans_the_search_pages_search() {
    let romaji = ran("search", json!({"typed": "taberu", "romaji": true, "handed": false}));
    assert_eq!("たべる", romaji["text"]);
    assert_eq!(Value::Null, romaji["wildcard"]);
    assert_eq!(json!(0), romaji["start"]);
    let wildcard = ran("search", json!({"typed": "𠮟*る", "romaji": true, "handed": false}));
    assert_eq!("𠮟*る", wildcard["wildcard"]["query"]);
    assert_eq!("𠮟", wildcard["wildcard"]["literal"]);
    // A handed text's question marks are no wildcards
    assert_eq!(
        Value::Null,
        ran("search", json!({"typed": "何?", "romaji": false, "handed": true}))["wildcard"]
    );
    let meaning = ran("search", json!({"typed": "eat", "romaji": false, "handed": false}));
    assert_eq!(Value::Bool(true), meaning["meaning"]);
    assert_eq!(Value::Null, meaning["start"]);
    // From the Latin letters right before the first Japanese
    assert_eq!(
        json!(1),
        ran("search", json!({"typed": " Tシャツ", "romaji": false, "handed": false}))["start"]
    );
}

/// 右's strokes as KanjiVG has them, as the app sends strokes written in a pad of 900: x, y, x, y…
fn written_migi() -> Vec<Vec<f32>> {
    hiroi_core::japanese::handwriting::kanjivg_strokes("右")
        .unwrap()
        .iter()
        .map(|s| s.iter().flat_map(|&(x, y)| [x * 8.0, y * 8.0]).collect())
        .collect()
}

#[test]
fn finds_kanji_written_by_hand_and_says_which_strokes_were_wrong() {
    assert!(ran("handwritingPrepare", json!({})).as_u64().unwrap() > 6000);
    let strokes = written_migi();
    let found = ran("handwritingKanji", json!({"strokes": strokes, "width": 900.0, "height": 900.0, "strict": true, "count": 5}));
    assert_eq!(Some("右"), found["kanji"][0].as_str());
    assert_eq!(5, found["kanji"].as_array().unwrap().len());
    assert!(!found["wrong"].as_array().unwrap().contains(&json!("右")));
    assert_eq!(json!({"kanji": [], "wrong": []}), ran("handwritingKanji", json!({"strokes": [], "width": 900.0, "height": 900.0})));
    // Strictly, 右 written in 左's order is second, and written wrongly
    let mut swapped = strokes.clone();
    swapped.swap(0, 1);
    let found = ran("handwritingKanji", json!({"strokes": swapped, "width": 900.0, "height": 900.0, "strict": true, "count": 5}));
    assert_eq!(Some("右"), found["kanji"][1].as_str());
    assert!(found["wrong"].as_array().unwrap().contains(&json!("右")));
    // Written in order: no mistakes, and its strokes to show
    let checked = ran("handwritingCheck", json!({"strokes": strokes, "width": 900.0, "height": 900.0, "kanji": "右"}));
    assert_eq!(json!([]), checked["mistakes"]);
    assert_eq!(5, checked["strokes"].as_array().unwrap().len());
    // The first two the other way round, and one left out
    let mut wrong = strokes.clone();
    wrong.swap(0, 1);
    wrong.pop();
    let checked = ran("handwritingCheck", json!({"strokes": wrong, "width": 900.0, "height": 900.0, "kanji": "右"}));
    let kinds: Vec<&str> = checked["mistakes"].as_array().unwrap().iter().map(|m| m["kind"].as_str().unwrap()).collect();
    assert_eq!(vec!["order", "missing"], kinds, "{checked}");
    assert_eq!(json!({"kind": "missing", "stroke": 4}), checked["mistakes"][1]);
    assert_eq!(Value::Null, ran("handwritingCheck", json!({"strokes": strokes, "width": 900.0, "height": 900.0, "kanji": "a"})));
}

#[test]
fn practises_writing_a_stroke_at_a_time() {
    let strokes = written_migi();
    let args = |n: usize, character: &str| json!({"strokes": strokes[..n], "width": 900.0, "height": 900.0, "character": character});
    let first = ran("practiceStroke", args(1, "右"));
    assert_eq!(("right", 0, 5, false), (first["verdict"].as_str().unwrap(), first["stroke"].as_u64().unwrap(), first["total"].as_u64().unwrap(), first["done"].as_bool().unwrap()));
    assert_eq!(Value::Null, first["as"]);
    assert!(first["meant"].as_array().unwrap().len() >= 4);
    assert_eq!(Some(true), ran("practiceStroke", args(5, "右"))["done"].as_bool());
    // 一 first, as 左 is written
    let order = ran("practiceStroke", json!({"strokes": [strokes[1]], "width": 900.0, "height": 900.0, "character": "右"}));
    assert_eq!((Some("order"), Some(1)), (order["verdict"].as_str(), order["as"].as_u64()));
    assert_eq!(Value::Null, ran("practiceStroke", args(1, "a")));
    // Too far right for the rest to fit
    let off: Vec<Vec<f32>> = strokes.iter().map(|s| s.iter().enumerate().map(|(i, v)| if i % 2 == 0 { v + 600.0 } else { *v }).collect()).collect();
    let room = ran("practiceStroke", json!({"strokes": [off[0]], "width": 900.0, "height": 900.0, "character": "右"}));
    assert_eq!((Some("room"), Some("right"), Some(0)), (room["verdict"].as_str(), room["side"].as_str(), room["stroke"].as_u64()));
    assert_eq!(Value::Null, first["side"]);
    let guide = ran("practiceGuide", args(0, "右"));
    assert_eq!(("", 5), (guide["form"].as_str().unwrap(), guide["strokes"].as_array().unwrap().len()));
    assert_eq!(json!(["右", "あ"]), ran("practiceHas", json!({"characters": ["右", "a", "あ", "右"]})));
    let kana = ran("practiceKana", json!({}));
    let sa = kana["rows"].as_array().unwrap().iter().find(|r| r["id"] == "sa").unwrap();
    assert_eq!((json!(["さ", "し", "す", "せ", "そ"]), "plain"), (sa["hiragana"].clone(), sa["group"].as_str().unwrap()));
    assert_eq!(("shi", "シ"), (kana["romaji"]["し"].as_str().unwrap(), kana["other"]["し"].as_str().unwrap()));
    let checked = ran("practiceCheck", json!({"strokes": strokes, "width": 900.0, "height": 900.0, "character": "右"}));
    assert_eq!((json!([]), Some("")), (checked["mistakes"].clone(), checked["form"].as_str()));
    assert_eq!(Value::Null, ran("practiceCheck", json!({"strokes": strokes, "width": 900.0, "height": 900.0, "character": "a"})));
    // The whole kanji checked says which form
    assert_eq!(Some(""), ran("handwritingCheck", json!({"strokes": strokes, "width": 900.0, "height": 900.0, "kanji": "右"}))["form"].as_str());
}

#[test]
fn reads_files_and_sources() {
    assert!(ran("writtenKanji", json!({"candidates": ["日", "x"]})).is_array());
    let summary = r#"{"title":"J","revision":"1","isUpdatable":true,"indexUrl":"https://x/i.json","downloadUrl":"https://x/d.zip"}"#;
    assert_eq!("https://x/i.json", ran("updateSource", json!({ "summary": summary }))["indexUrl"]);
    assert_eq!(Value::Null, ran("updateSource", json!({"summary": null})));
    let mut zip = ZipWriter::new(Vec::new());
    zip.start_file(hiroi_collection::MANIFEST, FileOptions::default()).unwrap();
    zip.write_all(b"{}").unwrap();
    let bytes = zip.finish().unwrap();
    assert_eq!(json!(true), ran("isCollection", json!({ "head": bytes[..60].to_vec() })));
    assert_eq!(json!(false), ran("isCollection", json!({ "head": b"PK\x03\x04nothing".to_vec() })));
    assert_eq!(Value::Null, ran("examplesCount", json!({"file": "/nonexistent"})));
}

#[test]
fn keeps_the_note_types_stylesheets() {
    let temp = TempDir::new();
    let styles = NoteTypeStyles::new(temp.0.join("note-type-styles.json"));
    let state = run(None, Some(&styles), "styles", &json!({"model": "M"})).unwrap();
    assert_eq!(
        json!({"sheets": 0, "needsApplying": false, "changedSinceCopied": false, "section": null}),
        state
    );
    styles.add_with(&[".a { color: red }".to_string()], &[]).ok();
    run(None, Some(&styles), "stylesCopied", &Value::Null).unwrap();
    assert_eq!(
        Value::Bool(false),
        run(None, Some(&styles), "styles", &json!({"model": "M"})).unwrap()["changedSinceCopied"]
    );
}

/// The network: dictionaries' indexes by address
struct Indexes(Mutex<Vec<String>>);

impl Http for Indexes {
    async fn request(&self, url: &str, _headers: &[(&str, &str)], _body: Option<&str>) -> io::Result<HttpResponse> {
        self.0.lock().unwrap().push(url.to_string());
        match url {
            "https://x/new.json" => Ok(HttpResponse::new(
                200,
                br#"{"title":"T","revision":"2","downloadUrl":"https://x/2.zip"}"#.to_vec(),
            )),
            "https://x/same.json" => Ok(HttpResponse::new(
                200,
                br#"{"title":"T","revision":"1","downloadUrl":"https://x/1.zip"}"#.to_vec(),
            )),
            _ => Ok(HttpResponse::new(404, Vec::new())),
        }
    }
}

#[test]
fn checks_updates_and_the_decks_duplicates() {
    let summary =
        |index: &str| format!(r#"{{"title":"T","revision":"1","isUpdatable":true,"indexUrl":"{index}","downloadUrl":"https://x/d.zip"}}"#);
    let sources = json!({"sources": [[1, summary("https://x/new.json")], [2, summary("https://x/same.json")], [3, summary("https://x/gone.json")], [4, null]]});
    let temp = TempDir::new();
    let styles = NoteTypeStyles::new(temp.0.join("s.json"));
    let none = FakeBridge::new(|_, _| None);
    let http = Indexes(Mutex::default());
    let checked = crate::runtime()
        .block_on(ask(none.clone(), &http, &styles, "updateCheck", &sources))
        .unwrap();
    assert_eq!(json!([[1, "2", "https://x/2.zip"]]), checked["found"]);
    assert_eq!(json!([2]), checked["current"]);
    assert_eq!(json!(3), checked["failed"][0][0]);
    assert_eq!(json!(3), checked["updatable"]);
    // Two notes of 猫 in the deck
    let anki = FakeBridge::new(|method, _| match method {
        "anki.findNotes" => Some("[1, 2, 3]".into()),
        "anki.notesInfo" => Some(
            json!([
                {"id": 1, "fields": {"Word": "猫"}, "modelName": "M", "tags": [], "mod": 1},
                {"id": 2, "fields": {"Word": "猫"}, "modelName": "M", "tags": [], "mod": 1},
                {"id": 3, "fields": {"Word": "犬"}, "modelName": "M", "tags": [], "mod": 1},
            ])
            .to_string(),
        ),
        _ => None,
    });
    let format = CardFormat::new("D", "M", hiroi_core::anki::card_format::field_map(&[("Word", "{expression}")]));
    let found = crate::runtime()
        .block_on(ask(anki, &http, &styles, "duplicates", &json!({"format": format.to_json()})))
        .unwrap();
    assert_eq!("猫", found[0]["word"]);
    assert_eq!(json!([1, 2]), found[0]["ids"]);
}
