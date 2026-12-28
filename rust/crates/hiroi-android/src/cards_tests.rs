use hiroi_core::anki::card_format::CardFormat;

use super::*;
use crate::bridge::FakeBridge;

fn run<T>(future: impl Future<Output = T>) -> T {
    crate::runtime().block_on(future)
}

#[test]
fn anki_is_asked_through_kotlin() {
    let kotlin = FakeBridge::new(|method, args| match method {
        "anki.deckNames" => Some(r#"["Default","日本語"]"#.into()),
        "anki.findNotes" => Some("[1,2]".into()),
        "anki.notesInfo" => {
            Some(r#"[{"id":1,"fields":{"Word":"猫","Reading":"ねこ"},"modelName":"Hiroi","tags":["a"],"mod":5},{"no":"id"}]"#.into())
        }
        "anki.notesModTime" => Some("[[1,5],[2,7]]".into()),
        "anki.duplicateNotes" => {
            // Each note's search worked out by the Rust
            assert!(args.ends_with(r#"["\"Word:猫\""]]"#), "{args}");
            Some("[[3]]".into())
        }
        "anki.addNote" => Some("42".into()),
        "anki.guiBrowse" => Some("null".into()),
        "anki.storeMediaFile|3" => None,
        "anki.modelStyling" => Some(r#"".card{}""#.into()),
        _ => None,
    });
    let anki = KotlinAnki(kotlin.clone());
    assert_eq!(
        vec!["Default".to_string(), "日本語".to_string()],
        run(AnkiBackend::deck_names(&anki)).unwrap()
    );
    let notes = run(anki.notes_info(&[1, 2])).unwrap();
    assert_eq!(1, notes.len());
    assert_eq!(Some(&"ねこ".to_string()), notes[0].fields.get("Reading"));
    assert_eq!(("Hiroi", 5), (notes[0].model_name.as_str(), notes[0].mod_time));
    assert_eq!(Some(7), run(anki.notes_mod_time(&[1, 2])).unwrap().unwrap().get(&2).copied());
    let note = NewNote::new("日本語", "Hiroi", [("Word".to_string(), "猫".to_string())].into_iter().collect());
    assert_eq!(
        vec![vec![3]],
        run(anki.duplicate_notes(std::slice::from_ref(&note), |n| format!("\"Word:{}\"", n.fields["Word"]))).unwrap()
    );
    assert_eq!(42, run(anki.add_note(&note)).unwrap());
    run(AnkiBackend::gui_browse(&anki, "deck:日本語")).unwrap();
    assert_eq!(".card{}", run(anki.model_styling("Hiroi")).unwrap());
    // Bytes go along with the media file; no name back is an error
    assert!(run(anki.store_media_file("a.mp3", b"mp3")).is_err());
    let calls = kotlin.calls();
    let add = calls.iter().find(|(m, _)| m == "anki.addNote").unwrap();
    let sent: Value = serde_json::from_str(&add.1).unwrap();
    assert_eq!(json!("日本語"), sent[0]["deck"]);
    assert_eq!(json!({"Word": "猫"}), sent[0]["fields"]);
    assert_eq!(json!("collection"), sent[0]["duplicateScope"]);
    assert!(calls.iter().any(|(m, a)| m == "anki.storeMediaFile" && a == "a.mp3|3"));
}

#[test]
fn each_batch_of_notes_is_a_call_of_its_own() {
    let kotlin = FakeBridge::new(|_, args| {
        let args: Value = serde_json::from_str(args).unwrap();
        let notes: Vec<Value> = args[0].as_array().unwrap().iter().map(|id| json!({"id": id, "fields": {}, "modelName": "Hiroi", "tags": [], "mod": 1})).collect();
        Some(json!(notes).to_string())
    });
    let notes = run(KotlinAnki(kotlin.clone()).notes_info_in_batches(&[1, 2, 3, 4, 5], 2)).unwrap();
    assert_eq!(vec![1, 2, 3, 4, 5], notes.iter().map(|n| n.id).collect::<Vec<_>>());
    let asked: Vec<String> = kotlin.calls().into_iter().map(|(_, args)| args).collect();
    assert_eq!(vec!["[[1,2],2]", "[[3,4],2]", "[[5],2]"], asked);
}

#[test]
fn templates_answer_their_result() {
    let kotlin = FakeBridge::new(|method, args| {
        assert_eq!("templates", method);
        assert_eq!(
            json!({"method": "render", "args": {"a": 1}}),
            serde_json::from_str::<Value>(args).unwrap()
        );
        Some(r#"[{"fields":{}}]"#.into())
    });
    assert_eq!(
        json!({"fields": {}}),
        run(KotlinTemplates(kotlin).call("render", json!({"a": 1}))).unwrap()
    );
}

#[test]
fn screenshots_are_encoded_by_kotlin_and_let_go_after() {
    let kotlin = FakeBridge::new(|method, args| match method {
        "screenshots" => Some(r#"{"id":9,"full":true,"region":true,"picture":false,"box":[1,2,3,4,10,20],"pictureBox":null}"#.into()),
        "screenshot" => {
            let v: Value = serde_json::from_str(args).unwrap();
            Some(format!(
                "{}:{}:{}",
                v["which"].as_str().unwrap(),
                v["format"].as_str().unwrap(),
                v["quality"]
            ))
        }
        _ => None,
    });
    let bridge: Arc<dyn Bridge> = kotlin.clone();
    let shots = screenshots(&bridge);
    assert!(shots.picture.is_none());
    assert_eq!(Some(ScreenshotBox::new(1, 2, 3, 4, 10, 20)), shots.box_);
    assert_eq!(b"region:webp:80".to_vec(), shots.region.as_ref().unwrap().encode("webp", 80).unwrap());
    // On a runtime's worker too (block_in_place)
    let region = shots.region.clone().unwrap();
    let encoded = crate::runtime().block_on(async move { crate::runtime().spawn(async move { region.encode("png", 100) }).await.unwrap() });
    assert_eq!(b"region:png:100".to_vec(), encoded.unwrap());
    assert!(!kotlin.calls().iter().any(|(m, _)| m == "forgetScreenshots"));
    drop(shots);
    assert!(kotlin.calls().iter().any(|(m, a)| m == "forgetScreenshots" && a == "9"));
    assert!(screenshots(&(FakeBridge::new(|_, _| None) as Arc<dyn Bridge>)).full.is_none());
}

#[test]
fn a_screenshot_kotlin_cant_encode_fails_the_card() {
    let kotlin: Arc<dyn Bridge> = FakeBridge::new(|method, _| match method {
        "screenshots" => Some(r#"{"id":1,"full":true,"region":false,"picture":false,"box":null,"pictureBox":null}"#.into()),
        _ => None,
    });
    assert!(screenshots(&kotlin).full.unwrap().encode("webp", 80).is_err());
}

#[test]
fn the_cards_dialog_in_utf16_units() {
    let editing = CardEditing::new(
        "𠮟る猫が好き",
        (0, 6),
        (2, 3),
        CardFormat::new("Default", "Basic", IndexMap::new()),
        |_, _| {},
        |_| {},
    );
    let v = card_editing_json(&editing);
    assert_eq!(json!([0, 7]), v["sentence"]);
    assert_eq!(json!([3, 4]), v["word"]);
    assert_eq!("Default", CardFormat::from_json(v["format"].as_str().unwrap()).unwrap().deck);

    let edits = card_edits(&json!({
        "sentence": {"text": "𠮟る猫", "offset": 3}, "translation": null, "hint": "h", "picture": "REGION",
        "tags": ["t"], "deck": "D", "fields": {"Notes": "n"}, "context": "c", "duplicate": "OVERWRITE"
    }));
    assert_eq!(Some(CardSentence::new("𠮟る猫", 2)), edits.sentence);
    assert_eq!(
        (None, "h", Picture::Region),
        (edits.translation.clone(), edits.hint.as_str(), edits.picture)
    );
    assert_eq!(
        (vec!["t".to_string()], Some("D".to_string())),
        (edits.tags.clone(), edits.deck.clone())
    );
    assert_eq!(Some(Duplicate::Overwrite), edits.duplicate);
    assert_eq!(CardEdits::default(), card_edits(&json!({"sentence": null, "picture": "FORMAT"})));
}
