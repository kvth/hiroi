use super::*;
use crate::bridge::FakeBridge;

#[test]
fn settings_are_read_and_written_through_kotlin() {
    let kotlin = FakeBridge::new(|method, args| match (method, args) {
        ("getString", r#"["format",null]"#) => Some(r#""jpeg""#.into()),
        ("getString", _) => Some("null".into()),
        ("getStringSet", _) => Some(r#"["a","b"]"#.into()),
        ("getBoolean", _) => Some("true".into()),
        ("getInt", _) => Some("7".into()),
        _ => None,
    });
    let store = Store(kotlin.clone());
    assert_eq!(Some("jpeg".to_string()), store.get_string("format", None));
    assert_eq!(None, store.get_string("missing", Some("x")));
    assert_eq!(
        Some(["a", "b"].iter().map(|s| s.to_string()).collect()),
        store.get_string_set("tags", None)
    );
    assert!(store.get_boolean("on", false));
    assert_eq!(7, store.get_int("n", 0));
    store.edit().put_string("format", Some("png")).put_int("n", 3).remove("old").apply();
    assert_eq!(
        (
            "apply".to_string(),
            r#"[["string","format","png"],["int","n",3],["remove","old",null]]"#.to_string()
        ),
        kotlin.calls().last().unwrap().clone()
    );
}

#[test]
fn defaults_when_kotlin_fails() {
    let store = Store(FakeBridge::new(|_, _| None));
    assert_eq!(Some("x".to_string()), store.get_string("k", Some("x")));
    assert!(store.get_boolean("k", true));
    assert_eq!(5, store.get_int("k", 5));
    assert_eq!(None, store.get_string_set("k", None));
}

#[test]
fn http_answers_are_a_line_of_json_then_the_body() {
    let answer = b"{\"code\":429,\"headers\":[[\"Retry-After\",\"3\"]]}\nbody\nwith lines".to_vec();
    let response = response(&answer).unwrap();
    assert_eq!(429, response.code);
    assert_eq!(Some("3"), response.header("retry-after"));
    assert_eq!(b"body\nwith lines".to_vec(), response.body);
    assert_eq!(0, super::response(b"{\"code\":200,\"headers\":[]}\n").unwrap().body.len());
    let failed = super::response(b"{\"code\":0,\"error\":\"timeout\"}").unwrap_err();
    assert_eq!("timeout", failed.to_string());
    assert_eq!(
        json!({
            "url": "https://a", "headers": {"Content-Type": "text/plain"}, "body": "x",
            "userAgent": "Hiroi (https://github.com/kvth/hiroi)", "connectTimeout": 5000, "readTimeout": 10000,
            "maxBody": 10485760, "redirectsAcrossHosts": false
        }),
        request_json("https://a", &[("Content-Type", "text/plain")], Some("x"), &HttpSettings::AUDIO)
    );
}

#[test]
fn each_use_asks_for_its_own_connection() {
    let kotlin = FakeBridge::new(|_, _| Some("{\"code\":200,\"headers\":[]}\n".into()));
    let audio = BridgeHttp::new(kotlin.clone());
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let asked = |http: &BridgeHttp| -> Value {
        runtime.block_on(http.request("https://a", &[], None)).unwrap();
        serde_json::from_str(&kotlin.calls().last().unwrap().1).unwrap()
    };
    // Word audio and example sentences: Kotlin's WordAudio.httpGet
    let a = asked(&audio);
    assert_eq!((json!("Hiroi (https://github.com/kvth/hiroi)"), json!(5000), json!(10000)), (a["userAgent"].clone(), a["connectTimeout"].clone(), a["readTimeout"].clone()));
    assert_eq!((json!(10485760), json!(false)), (a["maxBody"].clone(), a["redirectsAcrossHosts"].clone()));
    // Translation: Kotlin's Http.DEFAULT, the whole body
    let t = asked(&audio.with(HttpSettings::TRANSLATION));
    assert_eq!((json!("Hiroi"), json!(10000), json!(20000)), (t["userAgent"].clone(), t["connectTimeout"].clone(), t["readTimeout"].clone()));
    assert_eq!((Value::Null, json!(false)), (t["maxBody"].clone(), t["redirectsAcrossHosts"].clone()));
    // Update checks: Kotlin's DictionaryUpdates.open, redirects across hosts by hand
    let u = asked(&audio.with(HttpSettings::UPDATES));
    assert_eq!((json!("Hiroi"), json!(15000), json!(30000)), (u["userAgent"].clone(), u["connectTimeout"].clone(), u["readTimeout"].clone()));
    assert_eq!((Value::Null, json!(true)), (u["maxBody"].clone(), u["redirectsAcrossHosts"].clone()));
    // with() keeps the bridge and leaves the app's own as it was
    assert_eq!(3, kotlin.calls().len());
    assert_eq!(HttpSettings::AUDIO, audio.settings);
}

#[test]
fn http_runs_on_a_blocking_thread() {
    let kotlin = FakeBridge::new(|_, args| {
        assert!(args.contains("https://example.org/a.mp3"));
        Some("{\"code\":200,\"headers\":[]}\nmp3".into())
    });
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let response = runtime
        .block_on(BridgeHttp::new(kotlin).request("https://example.org/a.mp3", &[], None))
        .unwrap();
    assert_eq!(b"mp3".to_vec(), response.body);
}

#[test]
fn local_recordings_come_from_kotlin() {
    let kotlin = FakeBridge::new(|method, _| match method {
        "recordings" => {
            Some(r#"[{"source":"nhk16","speaker":null,"display":"0","file":"a.opus","reading":"ねこ"},{"file":"no source"}]"#.into())
        }
        "counts" => Some(r#"{"nhk16":2,"forvo":5}"#.into()),
        "data" => Some("opus".into()),
        _ => None,
    });
    let audio = LocalAudio(kotlin);
    assert_eq!(
        vec![LocalRecording::new("nhk16", None, Some("0"), "a.opus", Some("ねこ"))],
        audio.recordings("猫", &["ねこ".to_string()])
    );
    assert_eq!(Some(5), audio.counts().get("forvo").copied());
    assert_eq!(Some(b"opus".to_vec()), audio.data("nhk16", "a.opus"));
}
