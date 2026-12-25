use std::sync::Mutex;

use hiroi_core::dictionary::translator::DictionaryStore;

use super::*;
use crate::test_support::{TempDir, example_db};

const EXAMPLE: &str = "Hiroi example dictionary";

fn titles(db: &DictionaryDb, kind: &str, args: &str) -> Vec<String> {
    let list: Value = serde_json::from_str(&run(db, kind, args).unwrap().unwrap()).unwrap();
    list.as_array()
        .unwrap()
        .iter()
        .map(|d| d["title"].as_str().unwrap().to_string())
        .collect()
}

fn id(db: &DictionaryDb, title: &str) -> i64 {
    db.dictionaries().iter().find(|d| d.title == title).unwrap().id
}

/// The example dictionary, then A and B
fn three(temp: &TempDir) -> std::sync::Arc<DictionaryDb> {
    let db = example_db(temp);
    for title in ["A", "B"] {
        db.import(&temp.zip(title, &[("犬", "dog")]), &mut |_| {}).unwrap();
    }
    db
}

#[test]
fn switches_moves_and_deletes_as_the_dictionary_page_does() {
    let temp = TempDir::new();
    let db = three(&temp);
    assert_eq!(vec![EXAMPLE, "A", "B"], titles(&db, "list", ""));
    let (a, b) = (id(&db, "A"), id(&db, "B"));
    assert_eq!(None, run(&db, "setEnabled", &json!([a, false]).to_string()).unwrap());
    assert_eq!(vec![EXAMPLE, "B"], titles(&db, "enabled", ""));
    let list: Value = serde_json::from_str(&run(&db, "list", "").unwrap().unwrap()).unwrap();
    assert_eq!(Some(false), list[1]["enabled"].as_bool());
    run(&db, "move", &json!([b, -1]).to_string()).unwrap();
    assert_eq!(vec![EXAMPLE, "B", "A"], titles(&db, "list", ""));
    run(&db, "moveTo", &json!([a, 0]).to_string()).unwrap();
    assert_eq!(vec!["A", EXAMPLE, "B"], titles(&db, "list", ""));
    run(&db, "delete", &b.to_string()).unwrap();
    assert_eq!(vec!["A", EXAMPLE], titles(&db, "list", ""));
    // Lookups use this DictionaryDb: they no longer find B's words (A is off)
    assert!(db.find_terms(&["犬"]).is_empty());
}

#[test]
fn tells_a_dictionarys_details_kinds_and_tabs() {
    let temp = TempDir::new();
    let db = three(&temp);
    let example = id(&db, EXAMPLE);
    let facts: Value = serde_json::from_str(&run(&db, "facts", &example.to_string()).unwrap().unwrap()).unwrap();
    assert_eq!(EXAMPLE, facts["title"]);
    assert_eq!("2026.10.03.0", facts["revision"]);
    assert!(facts["terms"].as_i64().unwrap() > 0);
    assert!(facts["styles"].as_str().is_some());
    assert_eq!(Some("null".to_string()), run(&db, "facts", "999").unwrap());
    assert!(run(&db, "summary", &example.to_string()).unwrap().unwrap().contains("jitendex.org"));
    assert_eq!(None, run(&db, "summary", "999").unwrap());
    run(&db, "setEnabled", &json!([id(&db, "A"), false]).to_string()).unwrap();
    let kinds: Value = serde_json::from_str(&run(&db, "detectedKinds", "false").unwrap().unwrap()).unwrap();
    assert_eq!(json!({EXAMPLE: "words", "A": "words", "B": "words"}), kinds);
    let tabs: Value = serde_json::from_str(&run(&db, "languageTabs", "true").unwrap().unwrap()).unwrap();
    assert_eq!(vec![EXAMPLE, "B"], tabs.as_object().unwrap().keys().collect::<Vec<_>>());
    // No frequency list of that name
    assert_eq!(None, run(&db, "frequencyAscending", "Nothing").unwrap());
}

#[test]
fn keeps_each_profiles_order_and_applies_a_settings_files() {
    let temp = TempDir::new();
    let db = three(&temp);
    run(&db, "copyProfile", "[0, 1]").unwrap();
    assert_eq!(vec![EXAMPLE, "A", "B"], titles(&db, "list", "1"));
    let states = json!({"profile": 1, "states": [["B", false], ["Gone", true], ["A", true]]});
    assert_eq!(
        Some(r#"["Gone"]"#.to_string()),
        run(&db, "applyOrder", &states.to_string()).unwrap()
    );
    assert_eq!(vec!["B", "A", EXAMPLE], titles(&db, "list", "1"));
    let profile_1: Value = serde_json::from_str(&run(&db, "list", "1").unwrap().unwrap()).unwrap();
    assert_eq!(Some(false), profile_1[0]["enabled"].as_bool());
    // Profile 0's, in use, as it was
    assert_eq!(vec![EXAMPLE, "A", "B"], titles(&db, "list", ""));
    run(&db, "removeProfile", "1").unwrap();
    assert_eq!(vec![EXAMPLE, "A", "B"], titles(&db, "list", "1"));
}

#[test]
fn says_what_it_cant_do() {
    let temp = TempDir::new();
    let db = example_db(&temp);
    assert!(run(&db, "fly", "").is_err());
    assert!(run(&db, "setEnabled", "nonsense").is_err());
    assert!(run(&db, "delete", "x").is_err());
}

/// Kotlin's stream for a collection: what's written kept, read back from the start
#[derive(Default)]
struct Stream {
    data: Mutex<Vec<u8>>,
    read: Mutex<usize>,
    progress: Mutex<Vec<String>>,
}

impl Bridge for Stream {
    fn call(&self, method: &str, args: &str) -> Result<Option<String>, String> {
        assert_eq!("progress", method);
        self.progress.lock().unwrap().push(args.to_string());
        Ok(None)
    }

    fn bytes(&self, method: &str, args: &str) -> Result<Option<Vec<u8>>, String> {
        assert_eq!("read", method);
        let data = self.data.lock().unwrap();
        let mut at = self.read.lock().unwrap();
        let end = (*at + args.parse::<usize>().unwrap()).min(data.len());
        let piece = data[*at..end].to_vec();
        *at = end;
        Ok(Some(piece))
    }

    fn send(&self, method: &str, _args: &str, data: &[u8]) -> Result<Option<String>, String> {
        assert_eq!("write", method);
        self.data.lock().unwrap().extend_from_slice(data);
        Ok(None)
    }
}

#[test]
fn writes_a_collection_to_kotlins_stream_and_reads_one_from_it() {
    let here = TempDir::new();
    let db = example_db(&here);
    db.import(&here.zip("A", &[("犬", "dog")]), &mut |_| {}).unwrap();
    let stream = Stream::default();
    assert_eq!("2", collection(&db, "export", &stream).unwrap());
    assert!(!stream.data.lock().unwrap().is_empty());
    assert!(!stream.progress.lock().unwrap().is_empty());

    // Another phone, with an A of its own
    let there = TempDir::new();
    let other = there.db_of(0);
    other.import(&there.zip("A", &[("猫", "cat")]), &mut |_| {}).unwrap();
    stream.progress.lock().unwrap().clear();
    let result: Value = serde_json::from_str(&collection(&other, "import", &stream).unwrap()).unwrap();
    assert_eq!(json!({"added": [EXAMPLE], "skipped": ["A"]}), result);
    assert_eq!(vec!["A", EXAMPLE], titles(&other, "list", ""));
    let read: Vec<u64> = stream
        .progress
        .lock()
        .unwrap()
        .iter()
        .map(|p| serde_json::from_str::<Value>(p).unwrap()[0].as_u64().unwrap())
        .collect();
    assert_eq!(Some(stream.data.lock().unwrap().len() as u64), read.last().copied());
    assert!(collection(&other, "burn", &stream).is_err());
}

/// The dictionary page's notes: a dictionary whose file is cut short can't be opened
#[test]
fn says_which_dictionaries_cant_be_used_and_why() {
    let temp = TempDir::new();
    let db = example_db(&temp);
    assert_eq!(json!([]), serde_json::from_str::<Value>(&run(&db, "problems", "").unwrap().unwrap()).unwrap());
    let before: std::collections::HashSet<_> = std::fs::read_dir(temp.0.join("dictionaries")).unwrap().map(|e| e.unwrap().path()).collect();
    db.import(&temp.zip("A", &[("犬", "dog")]), &mut |_| {}).unwrap();
    let file = std::fs::read_dir(temp.0.join("dictionaries")).unwrap().map(|e| e.unwrap().path()).find(|p| !before.contains(p)).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    std::fs::write(&file, &bytes[..bytes.len() / 3]).unwrap();
    let db = temp.db_of(0);
    let problems: Value = serde_json::from_str(&run(&db, "problems", "").unwrap().unwrap()).unwrap();
    let problems = problems.as_array().unwrap();
    assert_eq!(1, problems.len(), "{problems:?}");
    assert_eq!(json!(id(&db, "A")), problems[0]["id"]);
    assert_eq!("unopenable", problems[0]["kind"]);
    assert!(problems[0]["reason"].as_str().unwrap().contains(".hd "), "{problems:?}");
    // Still listed, so it can be deleted
    assert_eq!(vec![EXAMPLE, "A"], titles(&db, "list", ""));
}
