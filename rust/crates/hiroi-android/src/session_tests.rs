use std::time::{Duration, Instant};

use hiroi_core::anki::example_sentences::ExampleSentences;

use super::*;
use crate::bridge::FakeBridge;
use crate::test_support::{TempDir, example_db as db};

/// DictionaryLookup's host as the app's: what it sends to the main thread runs at once (the
/// test's thread stands in for it), texts are their names, the rest answers nothing
fn host() -> Arc<FakeBridge> {
    FakeBridge::new(|method, args| match method {
        "onMain" | "onMainOr" => {
            run_main(args.parse().unwrap(), true);
            None
        }
        "text" => serde_json::from_str::<Value>(args).unwrap()["name"].as_str().map(str::to_string),
        _ => None,
    })
}

fn session(temp: &TempDir, kotlin: Arc<FakeBridge>, briefs: bool) -> Session {
    let none = || -> Arc<dyn KeyValueStore> { Arc::new(Store(FakeBridge::new(|_, _| None))) };
    let examples: Arc<dyn Examples> = Arc::new(ExampleSentences::with_corpus(|_: &str| None, || None));
    let parts = Parts {
        db: db(temp),
        history: Some(Arc::new(LookupHistory::new(temp.0.join("lookups.tsv")))),
        comments: None,
        examples,
        http: BridgeHttp::new(FakeBridge::new(|_, _| None)),
        local_audio: None,
        styles: Arc::new(NoteTypeStyles::new(temp.0.join("note-type-styles.json"))),
        marks: None,
    };
    let stores = Stores {
        settings: none(),
        anki: none(),
        audio: none(),
        marks: none(),
    };
    Session::new(kotlin, stores, parts, Colors::new("#000", "#666", "#08f"), briefs)
}

/// What `bridge` was told by `method` (the first time), once it has been, within 10 s
fn told(bridge: &FakeBridge, method: &str) -> Value {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some((_, args)) = bridge.calls().into_iter().find(|(m, _)| m == method) {
            return serde_json::from_str(&args).unwrap_or(Value::String(args));
        }
        assert!(Instant::now() < until, "never told {method}: {:?}", bridge.calls());
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_word_found_comes_back_with_its_handle_and_utf16_positions() {
    let temp = TempDir::new();
    let kotlin = host();
    let session = session(&temp, kotlin.clone(), true);
    let callback = FakeBridge::new(|_, _| None);
    // 𠮟 is two UTF-16 units: the word starts at unit 2, char 1
    session
        .ask(
            "lookUp",
            &json!({"text": "𠮟日本語を勉強", "offset": 2, "screen": 1}),
            callback.clone(),
        )
        .unwrap();
    let found = told(&callback, "lookup");
    assert_eq!("found", found["type"]);
    assert_eq!(2, found["start"]);
    assert_eq!(5, found["end"]);
    assert_eq!("日本語", found["term"]["expression"]);
    assert_eq!("にほんご", found["term"]["reading"]);
    assert_eq!("日本語", found["brief"]["headword"]);
    assert!(found["brief"]["meanings"][0][0].as_str().unwrap().contains("Japanese"), "{found}");
    // Shown by its handle: the page gets its script
    let scripts = || kotlin.calls().iter().filter(|(m, _)| m == "runScript").count();
    let before = scripts();
    session.run("show", &found["handle"].to_string()).unwrap();
    assert!(scripts() > before);
    assert!(session.run("show", "12345").is_err());
    assert_eq!(Some("false".to_string()), session.run("back", "").unwrap());
    assert!(session.run("shell", "").unwrap().unwrap().contains("<script"));
    session.close();
}

#[test]
fn nothing_found_is_a_message_in_the_apps_words() {
    let temp = TempDir::new();
    let session = session(&temp, host(), false);
    let callback = FakeBridge::new(|_, _| None);
    session
        .ask("lookUp", &json!({"text": "猫", "offset": 0}), callback.clone())
        .unwrap();
    assert_eq!(json!({"type": "message", "text": "NO_MATCH"}), told(&callback, "lookup"));
    session.close();
}

#[test]
fn text_is_parsed_into_words_with_readings() {
    let temp = TempDir::new();
    let session = session(&temp, host(), false);
    let callback = FakeBridge::new(|_, _| None);
    session.ask("parse", &json!({"text": "日本語を勉強"}), callback.clone()).unwrap();
    let lines = told(&callback, "segments");
    assert_eq!(json!(["日本語", "にほんご"]), lines[0][0]);
    assert!(session.ask("nothing", &json!({}), callback).is_err());
    session.close();
}

#[test]
fn the_scope_and_tabs_go_through_kotlin() {
    let temp = TempDir::new();
    let session = session(&temp, host(), false);
    assert_eq!(Some("null".to_string()), session.run("scope", "").unwrap());
    session.run("setScope", r#"["Hiroi example dictionary"]"#).unwrap();
    assert_eq!(
        Some(r#"["Hiroi example dictionary"]"#.to_string()),
        session.run("scope", "").unwrap()
    );
    let listener = FakeBridge::new(|_, _| None);
    session.listen("card", Some(listener)).unwrap();
    assert!(session.listen("nothing", None).is_err());
    session.close();
}

#[test]
fn what_waits_for_kotlin_runs_once_it_comes_back() {
    let ran = Arc::new(Mutex::new(Vec::new()));
    let note = |what: &'static str| {
        let ran = ran.clone();
        Box::new(move || ran.lock().unwrap().push(what)) as MainAction
    };
    let main = wait(Waiting::Main(note("main")));
    let gone = wait(Waiting::Main(note("never")));
    let closing = wait(Waiting::MainOr(note("never"), note("gone")));
    run_main(main, true);
    run_main(gone, false);
    run_main(closing, false);
    run_main(main, true);
    assert_eq!(vec!["main", "gone"], *ran.lock().unwrap());

    let chosen = Arc::new(Mutex::new(None));
    let c = chosen.clone();
    let id = wait(Waiting::Chosen(7, Box::new(move |i| *c.lock().unwrap() = Some(i))));
    answer(id, Some("2".into()));
    assert_eq!(Some(2), *chosen.lock().unwrap());
    // Cancelled: dropped, never called
    let id = wait(Waiting::Written(7, Box::new(|_| panic!("cancelled"))));
    answer(id, None);
    assert!(take(id).is_none());
}

