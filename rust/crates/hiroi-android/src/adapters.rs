//! Core's platform traits over a [Bridge] to Kotlin: the settings (a SharedPreferences store,
//! Kotlin's `KeyValueStore`), HTTP (HttpURLConnection) and the local audio database (Android's
//! SQLite). Kotlin's side is HiroiNative.kt's `StoreBridge`, `HttpBridge` and `LocalAudioBridge`.

use std::io;
use std::sync::Arc;

use hiroi_core::audio::local_audio::{LocalAudioStore, LocalRecording};
use hiroi_core::settings::key_value_store::{Change, Editor, KeyValueStore, StringSet};
use hiroi_core::translation::online_translation::{Http, HttpResponse};
use indexmap::IndexMap;
use serde_json::{Value, json};

use crate::bridge::{Bridge, ask, ask_json};

/// A Kotlin `KeyValueStore` (one of the app's SharedPreferences): each read asks it, so the
/// settings are as the app has them at that moment
pub(crate) struct Store(pub Arc<dyn Bridge>);

impl KeyValueStore for Store {
    fn get_string(&self, key: &str, default: Option<&str>) -> Option<String> {
        match ask_json(&*self.0, "getString", &json!([key, default])) {
            Some(Value::String(s)) => Some(s),
            Some(_) => None,
            None => default.map(str::to_string),
        }
    }

    fn get_string_set(&self, key: &str, default: Option<&StringSet>) -> Option<StringSet> {
        match ask_json(&*self.0, "getStringSet", &json!([key])) {
            Some(Value::Array(items)) => Some(items.into_iter().filter_map(|it| it.as_str().map(str::to_string)).collect()),
            _ => default.cloned(),
        }
    }

    fn get_boolean(&self, key: &str, default: bool) -> bool {
        ask_json(&*self.0, "getBoolean", &json!([key, default]))
            .and_then(|it| it.as_bool())
            .unwrap_or(default)
    }

    fn get_int(&self, key: &str, default: i32) -> i32 {
        ask_json(&*self.0, "getInt", &json!([key, default]))
            .and_then(|it| it.as_i64())
            .map_or(default, |it| it as i32)
    }

    fn edit(&self) -> Editor<'_> {
        Editor::new(self)
    }

    fn apply(&self, changes: Vec<Change>) {
        ask(&*self.0, "apply", &changes_json(&changes).to_string());
    }
}

/// `changes` as Kotlin's `StoreBridge` applies them: `[kind, key, value]` each, kind one of
/// string, set, boolean, int, remove
pub(crate) fn changes_json(changes: &[Change]) -> Value {
    Value::Array(
        changes
            .iter()
            .map(|change| match change {
                Change::PutString(key, value) => json!(["string", key, value]),
                Change::PutStringSet(key, value) => json!(["set", key, value.as_ref().map(|it| it.iter().collect::<Vec<_>>())]),
                Change::PutBoolean(key, value) => json!(["boolean", key, value]),
                Change::PutInt(key, value) => json!(["int", key, value]),
                Change::Remove(key) => json!(["remove", key, null]),
            })
            .collect(),
    )
}

/// How Kotlin's HttpURLConnection is set up for a request: each use as the Kotlin had it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HttpSettings {
    pub user_agent: &'static str,
    pub connect_ms: u32,
    pub read_ms: u32,
    /// Up to how much of a body is read; None for all of it
    pub max_body: Option<usize>,
    /// Redirects followed by hand, also to another host or protocol (Kotlin's
    /// `DictionaryUpdates.open`); else HttpURLConnection's own
    pub redirects_across_hosts: bool,
}

impl HttpSettings {
    /// Word audio's and the example sentences' (Kotlin's `WordAudio.httpGet`): a User-Agent saying
    /// what Hiroi is and where to find it (Wikimedia asks for one), 5 s to connect, 10 s to read,
    /// bodies up to 10 MB
    pub const AUDIO: HttpSettings = HttpSettings {
        user_agent: "Hiroi (https://github.com/kvth/hiroi)",
        connect_ms: 5_000,
        read_ms: 10_000,
        max_body: Some(hiroi_core::audio::word_audio::MAX_DOWNLOAD),
        redirects_across_hosts: false,
    };

    /// Online translation's, DeepL's usage and Mozilla's list of Firefox's models (Kotlin's
    /// `Http.DEFAULT`, the desktop's `ReqwestHttp::translation`): "Hiroi", 10 s to connect, 20 s
    /// to read, whole bodies
    pub const TRANSLATION: HttpSettings = HttpSettings {
        user_agent: "Hiroi",
        connect_ms: 10_000,
        read_ms: 20_000,
        max_body: None,
        redirects_across_hosts: false,
    };

    /// Dictionary update checks' (Kotlin's `DictionaryUpdates.open`): "Hiroi", 15 s to connect,
    /// 30 s to read, whole bodies, redirects followed across hosts (GitHub's downloads go to another)
    pub const UPDATES: HttpSettings = HttpSettings {
        user_agent: "Hiroi",
        connect_ms: 15_000,
        read_ms: 30_000,
        max_body: None,
        redirects_across_hosts: true,
    };
}

/// HTTP through Kotlin's HttpURLConnection (Android's own, with the system's certificates), on
/// tokio's blocking threads, set up as `settings` say
#[derive(Clone)]
pub(crate) struct BridgeHttp {
    pub bridge: Arc<dyn Bridge>,
    pub settings: HttpSettings,
}

impl BridgeHttp {
    /// With word audio's settings ([HttpSettings::AUDIO])
    pub fn new(bridge: Arc<dyn Bridge>) -> Self {
        BridgeHttp { bridge, settings: HttpSettings::AUDIO }
    }

    /// The same Kotlin with other settings
    pub fn with(&self, settings: HttpSettings) -> Self {
        BridgeHttp { bridge: self.bridge.clone(), settings }
    }
}

impl Http for BridgeHttp {
    fn request(&self, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> impl Future<Output = io::Result<HttpResponse>> + Send {
        let bridge = self.bridge.clone();
        let args = request_json(url, headers, body, &self.settings).to_string();
        async move {
            let answer = tokio::task::spawn_blocking(move || bridge.bytes("request", &args))
                .await
                .map_err(io::Error::other)?
                .map_err(io::Error::other)?
                .ok_or_else(|| io::Error::other("no answer"))?;
            response(&answer)
        }
    }
}

/// What Kotlin's `request` is asked: `{url, headers: {name: value}, body, userAgent,
/// connectTimeout, readTimeout, maxBody, redirectsAcrossHosts}` (times in ms, maxBody null for all)
pub(crate) fn request_json(url: &str, headers: &[(&str, &str)], body: Option<&str>, settings: &HttpSettings) -> Value {
    let headers: serde_json::Map<String, Value> = headers.iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect();
    json!({
        "url": url,
        "headers": headers,
        "body": body,
        "userAgent": settings.user_agent,
        "connectTimeout": settings.connect_ms,
        "readTimeout": settings.read_ms,
        "maxBody": settings.max_body,
        "redirectsAcrossHosts": settings.redirects_across_hosts,
    })
}

/// Kotlin's answer: a line of JSON `{code, headers: [[name, value]…]}` (code 0: no answer, its
/// `error` why), then the body's bytes
pub(crate) fn response(answer: &[u8]) -> io::Result<HttpResponse> {
    let split = answer.iter().position(|&b| b == b'\n').unwrap_or(answer.len());
    let head: Value = serde_json::from_slice(&answer[..split]).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let code = head["code"].as_u64().unwrap_or(0);
    if code == 0 {
        return Err(io::Error::other(head["error"].as_str().unwrap_or("no answer").to_string()));
    }
    let headers = head["headers"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|h| Some((h.get(0)?.as_str()?.to_string(), h.get(1)?.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    Ok(HttpResponse {
        code: code as u16,
        body: answer.get(split + 1..).unwrap_or_default().to_vec(),
        headers,
    })
}

/// The local audio database (the Local Audio Server add-on's android.db), read by Android's SQLite
pub(crate) struct LocalAudio(pub Arc<dyn Bridge>);

impl LocalAudioStore for LocalAudio {
    fn recordings(&self, term: &str, readings: &[String]) -> Vec<LocalRecording> {
        let Some(Value::Array(found)) = ask_json(&*self.0, "recordings", &json!([term, readings])) else {
            return Vec::new();
        };
        found.iter().filter_map(recording).collect()
    }

    fn data(&self, source: &str, file: &str) -> Option<Vec<u8>> {
        self.0.bytes("data", &json!([source, file]).to_string()).ok().flatten()
    }

    fn counts(&self) -> IndexMap<String, usize> {
        let Some(Value::Object(counts)) = ask_json(&*self.0, "counts", &Value::Null) else {
            return IndexMap::new();
        };
        counts.into_iter().map(|(k, v)| (k, v.as_u64().unwrap_or(0) as usize)).collect()
    }
}

/// A recording as Kotlin's `LocalAudioBridge` gives it: `{source, speaker, display, file, reading}`
pub(crate) fn recording(v: &Value) -> Option<LocalRecording> {
    let text = |key: &str| v.get(key).and_then(Value::as_str);
    Some(LocalRecording::new(
        text("source")?,
        text("speaker"),
        text("display"),
        text("file")?,
        text("reading"),
    ))
}

#[cfg(test)]
#[path = "adapters_tests.rs"]
mod tests;
