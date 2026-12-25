use std::sync::{Arc, Mutex};

use super::*;
use crate::anki::anki_backend::{escape, field_text};

type Requests = Arc<Mutex<Vec<Value>>>;

/// Answers like AnkiConnect, from a deck with these Word fields.
fn anki(requests: &Requests, words: &[&str]) -> AnkiConnect<impl Transport + use<>> {
    let requests = requests.clone();
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    AnkiConnect::with_transport(Some("secret"), move |body: &str| {
        let request: Value = serde_json::from_str(body).unwrap();
        requests.lock().unwrap().push(request.clone());
        let result = match request["action"].as_str().unwrap() {
            "findNotes" => json!((1..=words.len() as i64).collect::<Vec<_>>()),
            "notesInfo" => Value::Array(
                request["params"]["notes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|id| {
                        let id = id.as_i64().unwrap();
                        json!({"noteId": id, "fields": {
                            "Word": {"value": words[(id - 1) as usize], "order": 0},
                            "Meaning": {"value": "…", "order": 1},
                        }})
                    })
                    .collect(),
            ),
            "deckNames" => json!(["Japanese", "Default"]),
            _ => panic!("unexpected action"),
        };
        json!({"result": result, "error": null}).to_string()
    })
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
async fn finds_which_words_have_notes_ignoring_markup() {
    let requests = Requests::default();
    let found = anki(
        &requests,
        &["<b>食べる</b>", "使う[つかう]", "<ruby>友達<rt>ともだち</rt></ruby>", "食べ物"],
    )
    .notes_in_deck("Japanese::Core", "Word", &strings(&["食べる", "使う", "友達", "届く"]))
    .await
    .unwrap();
    let expected: IndexMap<String, Vec<i64>> = [
        ("食べる".to_string(), vec![1]),
        ("使う".to_string(), vec![2]),
        ("友達".to_string(), vec![3]),
    ]
    .into_iter()
    .collect();
    assert_eq!(expected, found);

    let find = requests
        .lock()
        .unwrap()
        .iter()
        .find(|r| r["action"] == "findNotes")
        .unwrap()
        .clone();
    assert_eq!(6, find["version"]);
    assert_eq!("secret", find["key"]);
    assert_eq!(
        "\"deck:Japanese::Core\" (\"Word:*食べる*\" OR \"Word:*使う*\" OR \"Word:*友達*\" OR \"Word:*届く*\")",
        find["params"]["query"]
    );
}

#[test]
fn escapes_search_syntax() {
    assert_eq!(r#"a\*b\_c\"d\\e"#, escape(r#"a*b_c"d\e"#));
    assert_eq!("日本語", field_text(" 日本[にほん] 語[ご]"));
}

#[tokio::test]
async fn lists_decks_and_fields() {
    let anki = anki(&Requests::default(), &["食べる"]);
    assert_eq!(strings(&["Default", "Japanese"]), anki.deck_names().await.unwrap());
    assert_eq!(strings(&["Word", "Meaning"]), anki.field_names("Japanese").await.unwrap());
}

#[tokio::test]
async fn reports_anki_connect_errors() {
    let anki = AnkiConnect::with_transport(None, |_: &str| {
        r#"{"result": null, "error": "valid api key must be provided"}"#.to_string()
    });
    let error = anki.deck_names().await.unwrap_err();
    assert!(AnkiException::is(&error));
}

#[tokio::test]
async fn stores_media_as_base64_and_changes_the_styling() {
    let requests = Requests::default();
    let kept = requests.clone();
    let anki = AnkiConnect::with_transport(None, move |body: &str| {
        let request: Value = serde_json::from_str(body).unwrap();
        kept.lock().unwrap().push(request.clone());
        let result = match request["action"].as_str().unwrap() {
            "storeMediaFile" => json!("a_1.mp3"),
            "modelStyling" => json!({"css": ".card { }"}),
            "updateModelStyling" => Value::Null,
            _ => panic!("unexpected action"),
        };
        json!({"result": result, "error": null}).to_string()
    });
    let last = || requests.lock().unwrap().last().unwrap().clone();
    assert_eq!("a_1.mp3", anki.store_media_file("a.mp3", &[1, 2, 3]).await.unwrap());
    assert_eq!("AQID", last()["params"]["data"]);
    assert_eq!(".card { }", anki.model_styling("Vocab").await.unwrap());
    assert_eq!("Vocab", last()["params"]["modelName"]);
    anki.update_model_styling("Vocab", ".card { color: red; }").await.unwrap();
    assert_eq!(json!({"name": "Vocab", "css": ".card { color: red; }"}), last()["params"]["model"]);
}

/// Not in Kotlin's tests: Java's Base64
#[test]
fn base64_as_java_writes_it() {
    assert_eq!("", base64(b""));
    assert_eq!("Zg==", base64(b"f"));
    assert_eq!("Zm8=", base64(b"fo"));
    assert_eq!("Zm9v", base64(b"foo"));
    assert_eq!("+/8=", base64(&[0xfb, 0xff]));
}

/// Not in Kotlin's tests: the HTTP transport, against a tiny AnkiConnect on localhost
#[cfg(feature = "net")]
#[tokio::test]
async fn talks_to_anki_connect_over_http() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let mut bodies = Vec::new();
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            // The request: headers, then as many bytes as Content-Length says
            let mut data = Vec::new();
            let mut buffer = [0u8; 4096];
            let body = loop {
                let n = socket.read(&mut buffer).await.unwrap();
                data.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&data).to_string();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length: usize = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap())
                        })
                        .unwrap();
                    if body.len() >= length {
                        assert!(head.starts_with("POST / HTTP/1.1"), "{head}");
                        assert!(head.to_ascii_lowercase().contains("content-type: application/json"), "{head}");
                        break body.to_string();
                    }
                }
            };
            let request: Value = serde_json::from_str(&body).unwrap();
            let answer = match request["action"].as_str().unwrap() {
                "deckNames" => json!({"result": ["日本語", "Default"], "error": null}),
                _ => json!({"result": null, "error": "unsupported action"}),
            }
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.shutdown().await.unwrap();
            bodies.push(request);
        }
        bodies
    });
    let anki = AnkiConnect::new(&format!("http://127.0.0.1:{port}"), Some("k"), TIMEOUT);
    assert_eq!(strings(&["Default", "日本語"]), anki.deck_names().await.unwrap());
    // Desktop Anki's actions AnkiConnect Android lacks do nothing there
    anki.replace_note_tags(1, &strings(&["a"])).await.unwrap();
    let bodies = server.await.unwrap();
    assert_eq!("k", bodies[0]["key"]);
    assert_eq!(json!({"note": 1, "tags": ["a"]}), bodies[1]["params"]);
    // Nobody there
    let nobody = AnkiConnect::new(&format!("http://127.0.0.1:{port}"), None, TIMEOUT);
    let error = nobody.deck_names().await.unwrap_err();
    assert!(!AnkiException::is(&error));
}
