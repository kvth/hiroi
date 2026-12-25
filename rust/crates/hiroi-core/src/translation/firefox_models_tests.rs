use serde_json::json;

use super::*;
use crate::translation::translation_service::TranslationService;

const DESKTOP: &str = "env.appinfo.OS != 'Android' || env.channel != 'release'";
const ANDROID: &str = "env.appinfo.OS == 'Android' ";
const NIGHTLY: &str = "env.channel == 'default' || env.channel == 'nightly'";

const MODEL_LEX_VOCAB: [&str; 3] = ["model", "lex", "vocab"];
const TWO_VOCABS: [&str; 4] = ["model", "lex", "srcvocab", "trgvocab"];

/// A model's records as Remote Settings lists them: each file of `types`, for `from` → `to`
fn records(from: &str, to: &str, version: &str, filter: &str, types: &[&str], size: i64) -> Vec<Value> {
    types
        .iter()
        .map(|type_| {
            json!({
                "fromLang": from, "toLang": to, "version": version, "fileType": type_,
                "name": format!("{type_}.{from}{to}.{version}"), "filter_expression": filter,
                "attachment": {"size": size, "hash": format!("{type_}-hash"), "location": format!("main-workspace/translations-models/{from}{to}{version}{type_}.bin")},
            })
        })
        .collect()
}

fn answer(models: Vec<Vec<Value>>) -> String {
    json!({"data": models.into_iter().flatten().collect::<Vec<_>>()}).to_string()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_string(), b.to_string())
}

#[test]
fn desktop_firefoxs_newest_model_for_each_pair() {
    let models = models(&answer(vec![
        // Japanese → English: the desktop model, bigger and better than Android's newer one
        records("ja", "en", "2.0", DESKTOP, &MODEL_LEX_VOCAB, 600),
        records("ja", "en", "2.1", ANDROID, &MODEL_LEX_VOCAB, 400),
        records("ja", "en", "2.0a1", NIGHTLY, &MODEL_LEX_VOCAB, 100),
        // English → Japanese: two vocabularies, and the newest for all is newer than desktop's
        records("en", "ja", "2.1", DESKTOP, &TWO_VOCABS, 100),
        records("en", "ja", "2.3", "", &TWO_VOCABS, 100),
        // English → German: 2.10 is newer than 2.9; 2.11 has no shortlist
        records("en", "de", "2.9", "", &MODEL_LEX_VOCAB, 100),
        records("en", "de", "2.10", "", &MODEL_LEX_VOCAB, 100),
        records("en", "de", "2.11", "", &["model", "vocab"], 100),
        // Nightly only
        records("en", "xx", "1.0a1", NIGHTLY, &MODEL_LEX_VOCAB, 100),
    ]))
    .unwrap();
    let mut keys: Vec<_> = models.keys().cloned().collect();
    keys.sort();
    let mut expected = vec![pair("ja", "en"), pair("en", "ja"), pair("en", "de")];
    expected.sort();
    assert_eq!(expected, keys);
    let japanese = &models[&pair("ja", "en")];
    assert_eq!("2.0", japanese.version);
    assert_eq!(1800, japanese.size());
    assert_eq!(
        "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/jaen2.0model.bin",
        japanese.file("model").unwrap().url()
    );
    assert_eq!("model-hash", japanese.file("model").unwrap().sha256);
    assert_eq!(None, japanese.file("srcvocab"));
    assert_eq!("2.3", models[&pair("en", "ja")].version);
    assert_eq!("trgvocab.enja.2.3", models[&pair("en", "ja")].file("trgvocab").unwrap().name);
    assert_eq!("2.10", models[&pair("en", "de")].version);
}

#[test]
fn what_desktop_firefox_takes() {
    assert!(for_desktop(""));
    assert!(for_desktop(DESKTOP));
    assert!(!for_desktop(ANDROID));
    assert!(!for_desktop(NIGHTLY));
    assert!(!for_desktop(
        "env.channel == 'default' || env.channel == 'nightly' || env.channel == 'beta'"
    ));
}

#[test]
fn ml_kit_set_up_before_is_firefox_now() {
    let services: Vec<Value> =
        serde_json::from_str(r#"[{"type":"deepl","url":"","key":"k:fx"},{"type":"mlkit","url":"","key":""}]"#).unwrap();
    let types: Vec<String> = services.iter().map(|s| TranslationService::from_json(s).unwrap().type_).collect();
    assert_eq!(vec!["deepl", "firefox"], types);
}

#[test]
fn other_languages_go_through_english() {
    assert_eq!(vec![pair("ja", "en")], pairs("ja", "en"));
    assert_eq!(vec![pair("en", "ja")], pairs("en", "ja"));
    assert_eq!(vec![pair("ja", "en"), pair("en", "de")], pairs("ja", "de"));
    // The Translate page, into Japanese
    assert_eq!(vec![pair("fr", "en"), pair("en", "ja")], pairs("fr", "ja"));
    // Hiroi's Chinese is simplified Chinese, Firefox's zh-Hans
    assert_eq!(vec![pair("ja", "en"), pair("en", "zh-Hans")], pairs("ja", "zh"));
}
