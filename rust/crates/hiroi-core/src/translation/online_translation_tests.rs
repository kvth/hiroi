use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::translation::translation_settings::{FORMALITY_LESS, FORMALITY_MORE};

struct Sent {
    url: String,
    headers: HashMap<String, String>,
    body: Option<String>,
}

/// Answers every request with `code` and `body`, keeping what was sent.
struct FakeHttp {
    code: u16,
    body: String,
    sent: Mutex<Vec<Sent>>,
}

impl FakeHttp {
    fn new(code: u16, body: &str) -> Self {
        FakeHttp {
            code,
            body: body.into(),
            sent: Mutex::new(Vec::new()),
        }
    }

    fn single(&self) -> Sent {
        let mut sent = self.sent.lock().unwrap();
        assert_eq!(1, sent.len());
        sent.remove(0)
    }
}

impl Http for FakeHttp {
    async fn request(&self, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> io::Result<HttpResponse> {
        self.sent.lock().unwrap().push(Sent {
            url: url.into(),
            headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            body: body.map(str::to_string),
        });
        Ok(HttpResponse::new(self.code, self.body.clone()))
    }
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn texts(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn deepl(key: &str) -> TranslationService {
    TranslationService::new("deepl").with_key(key)
}

#[tokio::test]
async fn deepl_as_its_api_wants_it() {
    let http = FakeHttp::new(
        200,
        r#"{"translations":[{"detected_source_language":"JA","text":"It will rain tomorrow."}]}"#,
    );
    let translation = OnlineTranslation::new(&http)
        .translate(&deepl("abc:fx"), "明日は雨が降るでしょう。", "en", &Options::default())
        .await;
    assert_eq!(Ok("It will rain tomorrow.".to_string()), translation);
    let sent = http.single();
    // API Free keys end in :fx and have their own server
    assert_eq!("https://api-free.deepl.com/v2/translate", sent.url);
    assert_eq!("DeepL-Auth-Key abc:fx", sent.headers["Authorization"]);
    let body = json(&sent.body.unwrap());
    assert_eq!("明日は雨が降るでしょう。", body["text"][0]);
    assert_eq!("JA", body["source_lang"]);
    assert_eq!("EN-US", body["target_lang"]);
    assert_eq!("https://api.deepl.com/v2/translate", deepl_url("pro-key", "translate"));
    assert_eq!("ZH-HANS", deepl_target("zh"));
    assert_eq!("DE", deepl_target("de"));
}

#[tokio::test]
async fn deepl_errors_say_whats_wrong() {
    let wrong_key = OnlineTranslation::new(FakeHttp::new(403, ""))
        .translate(&deepl("x"), "猫", "en", &Options::default())
        .await;
    assert_eq!("DeepL refused the API key", wrong_key.unwrap_err().message());
    let quota = OnlineTranslation::new(FakeHttp::new(456, ""))
        .translate(&deepl("x"), "猫", "en", &Options::default())
        .await;
    assert!(quota.unwrap_err().message().contains("quota"));
    // No request without a key
    let http = FakeHttp::new(200, "");
    assert!(
        OnlineTranslation::new(&http)
            .translate(&TranslationService::new("deepl"), "猫", "en", &Options::default())
            .await
            .is_err()
    );
    assert!(http.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn libre_translate() {
    let http = FakeHttp::new(200, r#"{"translatedText":"Cat"}"#);
    let service = TranslationService::new("libretranslate")
        .with_url("https://lt.example.com/")
        .with_key("k");
    assert_eq!(
        Ok("Cat".to_string()),
        OnlineTranslation::new(&http)
            .translate(&service, "猫", "zh", &Options::default())
            .await
    );
    let sent = http.single();
    assert_eq!("https://lt.example.com/translate", sent.url);
    let body = json(&sent.body.unwrap());
    assert_eq!("猫", body["q"]);
    assert_eq!("ja", body["source"]);
    assert_eq!("zh-Hans", body["target"]);
    assert_eq!("k", body["api_key"]);
    // Without a key, none is sent; an endpoint URL stays as it is
    assert!(json(&libre_body("猫", "en", "", "ja")).get("api_key").is_none());
    assert_eq!(
        Ok("http://192.168.1.5:5000/translate".to_string()),
        libre_url("http://192.168.1.5:5000/translate")
    );
    let error = OnlineTranslation::new(FakeHttp::new(400, r#"{"error":"Invalid API key"}"#))
        .translate(
            &TranslationService::new("libretranslate").with_url("https://lt.example.com"),
            "猫",
            "en",
            &Options::default(),
        )
        .await;
    assert_eq!("HTTP 400: Invalid API key", error.unwrap_err().message());
}

#[tokio::test]
async fn custom_urls_and_their_answers() {
    assert_eq!(
        "https://example.com/t?q=%E7%8C%AB%20%E7%8A%AC&sl=ja&tl=en&x={other}",
        custom_url(
            "https://example.com/t?q={text}&sl={source}&tl={target}&x={other}",
            "猫 犬",
            "en",
            "ja"
        )
    );
    let http = FakeHttp::new(200, "Cat\n");
    let service = TranslationService::new("custom").with_url("https://example.com/?q={text}");
    assert_eq!(
        Ok("Cat".to_string()),
        OnlineTranslation::new(&http)
            .translate(&service, "猫", "en", &Options::default())
            .await
    );
    assert_eq!(None, http.single().body); // a GET
    // JSON answers, as various services give them
    let ok = |s: &str| Ok(s.to_string());
    assert_eq!(ok("Cat"), custom_translation(r#"{"translatedText":"Cat"}"#));
    assert_eq!(ok("Cat"), custom_translation(r#"{"translation":"Cat","from":"ja"}"#));
    assert_eq!(
        ok("Cat"),
        custom_translation(r#"{"data":{"translations":[{"translatedText":"Cat"}]}}"#)
    );
    assert_eq!(ok("Cat"), custom_translation(r#"{"translations":[{"text":"Cat"}]}"#));
    assert_eq!(ok("Cat"), custom_translation("\"Cat\""));
    // Google's: the translated parts first in each
    assert_eq!(
        ok("It rains. Tomorrow."),
        custom_translation(r#"[[["It rains. ","雨。",null],["Tomorrow.","明日。",null]],null,"ja"]"#)
    );
    assert!(custom_translation(r#"{"status":"ok"}"#).is_err());
}

#[tokio::test]
async fn no_empty_translations() {
    let service = TranslationService::new("custom").with_url("https://example.com/?q={text}");
    assert!(
        OnlineTranslation::new(FakeHttp::new(200, "  "))
            .translate(&service, "猫", "en", &Options::default())
            .await
            .is_err()
    );
}

/// Answers DeepL with "t" for each text sent, counting the requests
struct Many {
    requests: AtomicUsize,
}

impl Http for Many {
    async fn request(&self, _url: &str, _headers: &[(&str, &str)], body: Option<&str>) -> io::Result<HttpResponse> {
        self.requests.fetch_add(1, Ordering::SeqCst);
        let texts = json(body.unwrap())["text"].as_array().unwrap().len();
        let translations: Vec<Value> = (0..texts).map(|_| serde_json::json!({"text": "t"})).collect();
        Ok(HttpResponse::new(
            200,
            serde_json::json!({"translations": translations}).to_string(),
        ))
    }
}

#[tokio::test]
async fn deepl_takes_many_texts_at_once_with_their_context() {
    let http = FakeHttp::new(
        200,
        r#"{"translations":[{"text":"Good morning."},{"text":""},{"text":" It's sunny. "}]}"#,
    );
    let options = Options {
        context: Some("おはよう。\n晴れだ。"),
        formality: FORMALITY_MORE,
        ..Default::default()
    };
    let translations = OnlineTranslation::new(&http)
        .translate_all(&deepl("k:fx"), &texts(&["おはよう。", "…", "晴れだ。"]), "en", &options)
        .await;
    // In their order; one with nothing stays empty, the others trimmed
    assert_eq!(Ok(texts(&["Good morning.", "", "It's sunny."])), translations);
    let body = json(&http.single().body.unwrap());
    assert_eq!(3, body["text"].as_array().unwrap().len());
    assert_eq!("おはよう。\n晴れだ。", body["context"]);
    assert_eq!("prefer_more", body["formality"]);
    // As many translations as texts, or none
    let one = OnlineTranslation::new(FakeHttp::new(200, r#"{"translations":[{"text":"A"}]}"#));
    assert!(
        one.translate_all(&deepl("k"), &texts(&["あ", "い"]), "en", &Options::default())
            .await
            .is_err()
    );
    // More than DeepL takes at once: several requests
    let many = Many {
        requests: AtomicUsize::new(0),
    };
    let all = OnlineTranslation::new(&many)
        .translate_all(&deepl("k"), &vec!["あ".to_string(); 120], "en", &Options::default())
        .await;
    assert_eq!(120, all.unwrap().len());
    assert_eq!(3, many.requests.load(Ordering::SeqCst));
}

#[tokio::test]
async fn into_japanese_from_another_language() {
    let http = FakeHttp::new(200, r#"{"translations":[{"text":"猫が好きです。"}]}"#);
    let options = Options {
        source: "en",
        formality: FORMALITY_LESS,
        ..Default::default()
    };
    OnlineTranslation::new(&http)
        .translate(&deepl("k"), "I like cats.", "ja", &options)
        .await
        .unwrap();
    let body = json(&http.single().body.unwrap());
    assert_eq!("EN", body["source_lang"]);
    assert_eq!("JA", body["target_lang"]);
    assert_eq!("prefer_less", body["formality"]);
    // DeepL tells the language itself; neither context nor formality unless there are some
    let auto = json(&deepl_body(&texts(&["Hallo"]), "ja", "", Some(" "), FORMALITY_DEFAULT));
    assert!(auto.get("source_lang").is_none() && auto.get("context").is_none() && auto.get("formality").is_none());
    assert_eq!("zh-Hans", json(&libre_body("我喜欢猫", "ja", "", "zh"))["source"]);
    assert_eq!("auto", json(&libre_body("Hallo", "ja", "", ""))["source"]);
    assert_eq!(
        "https://example.com/?sl=de&tl=ja",
        custom_url("https://example.com/?sl={source}&tl={target}", "Hallo", "ja", "de")
    );
}

#[tokio::test]
async fn deepl_usage() {
    let http = FakeHttp::new(200, r#"{"character_count":180118,"character_limit":500000}"#);
    let usage = OnlineTranslation::new(&http).deepl_usage("k:fx").await.unwrap();
    assert_eq!(180118, usage.used);
    assert_eq!(500000, usage.limit);
    let sent = http.single();
    assert_eq!("https://api-free.deepl.com/v2/usage", sent.url);
    assert_eq!(None, sent.body); // a GET
    assert_eq!("DeepL-Auth-Key k:fx", sent.headers["Authorization"]);
    assert!(OnlineTranslation::new(FakeHttp::new(403, "")).deepl_usage("k").await.is_err());
}
