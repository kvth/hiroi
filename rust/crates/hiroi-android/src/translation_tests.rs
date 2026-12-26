use std::io;
use std::sync::Mutex;

use hiroi_core::translation::online_translation::HttpResponse;

use super::*;

/// The network: an answer by the start of the address asked for, and what was asked (address and body)
struct FakeHttp {
    answers: Vec<(&'static str, u16, String)>,
    asked: Mutex<Vec<(String, Option<String>)>>,
}

impl FakeHttp {
    fn new(answers: Vec<(&'static str, u16, String)>) -> Self {
        FakeHttp {
            answers,
            asked: Mutex::default(),
        }
    }
}

impl Http for FakeHttp {
    async fn request(&self, url: &str, _headers: &[(&str, &str)], body: Option<&str>) -> io::Result<HttpResponse> {
        self.asked.lock().unwrap().push((url.to_string(), body.map(str::to_string)));
        let (_, code, answer) = self
            .answers
            .iter()
            .find(|(start, _, _)| url.starts_with(start))
            .ok_or_else(|| io::Error::other("no network"))?;
        Ok(HttpResponse::new(*code, answer.as_bytes().to_vec()))
    }
}

fn block<T>(f: impl Future<Output = T>) -> T {
    crate::runtime().block_on(f)
}

#[test]
fn tells_the_models_and_steps_a_translation_takes() {
    assert_eq!(json!([["ja", "en"]]), run("pairs", &json!({"target": "en"})).unwrap());
    assert_eq!(json!([["ja", "en"], ["en", "de"]]), run("pairs", &json!({"target": "de"})).unwrap());
    assert_eq!(
        json!([["de", "en"], ["en", "ja"]]),
        run("pairs", &json!({"source": "de", "target": "ja"})).unwrap()
    );
    assert_eq!(
        json!([{"lfm2": true, "from": "ja", "to": "en"}]),
        run("lfm2Steps", &json!({"target": "en"})).unwrap()
    );
    let steps = run("lfm2Steps", &json!({"target": "de"})).unwrap();
    assert_eq!(
        json!([true, false]),
        json!(steps.as_array().unwrap().iter().map(|s| s["lfm2"].clone()).collect::<Vec<_>>())
    );
    assert_eq!(Value::Null, run("lfm2Steps", &json!({"source": "de", "target": "fr"})).unwrap());
    let lfm2 = run("lfm2", &json!({"target": "en"})).unwrap();
    assert_eq!(lfm2_model::ASSET, lfm2["asset"]);
    assert_eq!(json!(lfm2_model::MAX_TOKENS), lfm2["maxTokens"]);
    assert!(!lfm2["prompt"].as_str().unwrap().is_empty());
    assert_eq!(
        json!(lfm2_model::clean(" It is sunny. ")),
        run("lfm2Clean", &json!({"text": " It is sunny. "})).unwrap()
    );
    assert_eq!(
        json!("ja"),
        run("direction", &json!({"text": "今日はいい天気", "other": "en"})).unwrap()
    );
    assert_eq!(
        json!("en"),
        run("direction", &json!({"text": "Nice weather", "other": "en"})).unwrap()
    );
    assert!(run("nothing", &Value::Null).is_err());
    // A fast core and a slow one: one thread; nothing known about them: as many as cores, up to 4
    assert_eq!(
        json!(1),
        run(
            "lfm2Threads",
            &json!({"capacity": [300, 1024], "maxKhz": [1_800_000, 3_000_000], "cores": 2})
        )
        .unwrap()
    );
    assert_eq!(
        json!(4),
        run("lfm2Threads", &json!({"capacity": [], "maxKhz": [], "cores": 8})).unwrap()
    );
}

#[test]
fn asks_the_online_services() {
    let http = FakeHttp::new(vec![
        (
            "https://libre.example/translate",
            200,
            r#"{"translatedText":"Good weather"}"#.into(),
        ),
        (
            "https://api-free.deepl.com/v2/translate",
            200,
            r#"{"translations":[{"text":"A"},{"text":"B"}]}"#.into(),
        ),
        (
            "https://api-free.deepl.com/v2/usage",
            200,
            r#"{"character_count":10,"character_limit":500000}"#.into(),
        ),
    ]);
    let libre = json!({"type": "libretranslate", "url": "https://libre.example", "key": ""});
    let answer = block(ask(
        &http,
        "translate",
        &json!({"service": libre, "text": "いい天気", "target": "en"}),
    ))
    .unwrap();
    assert_eq!(json!("Good weather"), answer);
    let deepl = json!({"type": "deepl", "url": "", "key": "k:fx"});
    let answer = block(ask(
        &http,
        "translateAll",
        &json!({"service": deepl, "texts": ["あ", "い"], "target": "en", "context": "あい"}),
    ))
    .unwrap();
    assert_eq!(json!(["A", "B"]), answer);
    let usage = block(ask(&http, "deeplUsage", &json!({"key": "k:fx"}))).unwrap();
    assert_eq!(json!({"used": 10, "limit": 500000}), usage);
    // DeepL's request had the text around it
    let asked = http.asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .any(|(url, body)| url.contains("deepl") && body.as_deref().is_some_and(|b| b.contains("あい")))
    );
    // No network: the reason
    let none = FakeHttp::new(vec![]);
    assert!(block(ask(&none, "translate", &json!({"service": libre, "text": "x", "target": "en"}))).is_err());
}

#[test]
fn lists_the_firefox_models_a_translation_needs() {
    let record = |from: &str, to: &str, type_: &str| {
        json!({
            "fromLang": from, "toLang": to, "version": "1.0", "fileType": type_, "name": format!("{type_}.{from}{to}"),
            "filter_expression": "", "attachment": {"size": 10, "hash": format!("{type_}-hash"), "location": format!("models/{from}{to}{type_}.bin")},
        })
    };
    let records: Vec<Value> = ["model", "lex", "vocab"].iter().map(|t| record("ja", "en", t)).collect();
    let http = FakeHttp::new(vec![(firefox_models::RECORDS_URL, 200, json!({ "data": records }).to_string())]);
    let models = block(ask(&http, "firefoxModels", &json!({"pairs": [["ja", "en"]]}))).unwrap();
    assert_eq!("ja", models[0]["from"]);
    assert_eq!("1.0", models[0]["version"]);
    assert_eq!(3, models[0]["files"].as_array().unwrap().len());
    assert!(models[0]["files"][0]["url"].as_str().unwrap().ends_with("models/jaenmodel.bin"));
    assert_eq!("model-hash", models[0]["files"][0]["sha256"]);
    let missing = block(ask(&http, "firefoxModels", &json!({"pairs": [["en", "de"]]})));
    assert_eq!(Err("Firefox can't translate en into de".to_string()), missing);
    let down = FakeHttp::new(vec![(firefox_models::RECORDS_URL, 503, String::new())]);
    assert_eq!(
        Err("Mozilla's list of models: HTTP 503".to_string()),
        block(ask(&down, "firefoxModels", &json!({"pairs": [["ja", "en"]]})))
    );
}
