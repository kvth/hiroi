//! Port of the Kotlin core's `translation/OnlineTranslation.kt`.
//!
//! Kotlin's `Http` interface is the async [Http] trait here, used by word audio too; its default,
//! `Http.DEFAULT` (HttpURLConnection), is [ReqwestHttp] with the `net` feature.

use std::future::Future;
use std::io;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value};

use super::translation_service::{TargetLanguage, TranslationException, TranslationService};
use super::translation_settings::{FORMALITY_DEFAULT, FORMALITY_LESS, FORMALITY_MORE};
use crate::org_json::opt_string;
use crate::share::share_target::url_encoder_encode;

/// An HTTP answer: its status, body and headers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HttpResponse {
    pub code: u16,
    pub body: Vec<u8>,
    /// Names as the server sent them; [header](Self::header) finds one in any case
    pub headers: Vec<(String, String)>,
}

impl HttpResponse {
    pub fn new(code: u16, body: impl Into<Vec<u8>>) -> Self {
        HttpResponse {
            code,
            body: body.into(),
            headers: Vec::new(),
        }
    }

    /// The body as text (UTF-8, as Kotlin's `readText()`)
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// A header's value, by its name in any case
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// A status from 200 to 299
    pub fn is_success(&self) -> bool {
        (200..=299).contains(&self.code)
    }
}

/// Sends an HTTP request: a GET, or with `body` a POST (as JSON, `application/json;
/// charset=utf-8`, unless `headers` has a Content-Type); tests replace it. An error is a request
/// that got no answer (no network, a timeout), as Kotlin's IOException; any status is an answer.
pub trait Http: Send + Sync {
    fn request(&self, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> impl Future<Output = io::Result<HttpResponse>> + Send;
}

impl<H: Http + ?Sized> Http for &H {
    fn request(&self, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> impl Future<Output = io::Result<HttpResponse>> + Send {
        (**self).request(url, headers, body)
    }
}

impl<H: Http + ?Sized> Http for std::sync::Arc<H> {
    fn request(&self, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> impl Future<Output = io::Result<HttpResponse>> + Send {
        (**self).request(url, headers, body)
    }
}

/// HTTP over reqwest (rustls), as Kotlin's HttpURLConnection: a User-Agent, timeouts to connect
/// and to read, and the body up to a limit.
#[cfg(feature = "net")]
#[derive(Debug, Clone)]
pub struct ReqwestHttp {
    client: reqwest::Client,
    max_body: Option<usize>,
}

#[cfg(feature = "net")]
impl ReqwestHttp {
    pub fn new(user_agent: &str, connect_timeout: std::time::Duration, read_timeout: std::time::Duration, max_body: Option<usize>) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(user_agent)
            .connect_timeout(connect_timeout)
            .read_timeout(read_timeout)
            .build()
            .expect("an HTTP client");
        ReqwestHttp { client, max_body }
    }

    /// Kotlin's `Http.DEFAULT`, for translation: "Hiroi", 10 s to connect, 20 s to read
    pub fn translation() -> Self {
        Self::new(
            "Hiroi",
            std::time::Duration::from_secs(10),
            std::time::Duration::from_secs(20),
            None,
        )
    }

    /// Kotlin's `DictionaryUpdates.open`, for update checks: "Hiroi", 15 s to connect, 30 s to
    /// read (reqwest follows redirects across hosts by itself)
    pub fn updates() -> Self {
        Self::new(
            "Hiroi",
            std::time::Duration::from_secs(15),
            std::time::Duration::from_secs(30),
            None,
        )
    }
}

#[cfg(feature = "net")]
impl Http for ReqwestHttp {
    async fn request(&self, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> io::Result<HttpResponse> {
        let mut request = match body {
            Some(_) => self.client.post(url),
            None => self.client.get(url),
        };
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(body) = body {
            if !headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("content-type")) {
                request = request.header("Content-Type", "application/json; charset=utf-8");
            }
            request = request.body(body.to_string());
        }
        let mut response = request.send().await.map_err(io::Error::other)?;
        let code = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(n, v)| Some((n.as_str().to_string(), v.to_str().ok()?.to_string())))
            .collect();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(io::Error::other)? {
            bytes.extend_from_slice(&chunk);
            if self.max_body.is_some_and(|max| bytes.len() >= max) {
                break;
            }
        }
        Ok(HttpResponse {
            code,
            body: bytes,
            headers,
        })
    }
}

/// What DeepL's API Free or Pro key has used of its characters this month ([OnlineTranslation::deepl_usage])
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeepLUsage {
    pub used: i64,
    pub limit: i64,
}

/// Kotlin's default arguments of `translate`: text from `source` (Japanese, another language, or
/// "" for the service to tell), with the `context` it's in and the `formality` asked for (DeepL)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options<'a> {
    pub source: &'a str,
    pub context: Option<&'a str>,
    pub formality: &'a str,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            source: TargetLanguage::JAPANESE,
            context: None,
            formality: FORMALITY_DEFAULT,
        }
    }
}

/// At most this many texts in one request to DeepL, as its API allows
pub const DEEPL_MAX_TEXTS: usize = 50;

/// The services that translate over the network: DeepL, LibreTranslate and custom URLs. Text goes
/// from a source (Japanese, another language, or "" for the service to tell) into a target.
pub struct OnlineTranslation<H> {
    http: H,
}

#[cfg(feature = "net")]
impl Default for OnlineTranslation<ReqwestHttp> {
    fn default() -> Self {
        OnlineTranslation {
            http: ReqwestHttp::translation(),
        }
    }
}

type Result<T> = std::result::Result<T, TranslationException>;

impl<H: Http> OnlineTranslation<H> {
    pub fn new(http: H) -> Self {
        OnlineTranslation { http }
    }

    /// `text` in `target` by `service`; [TranslationException] when there's none. DeepL also
    /// takes the text around it as context (which it doesn't count), and a formality.
    pub async fn translate(&self, service: &TranslationService, text: &str, target: &str, options: &Options<'_>) -> Result<String> {
        let mut all = self.translate_all(service, &[text.to_string()], target, options).await?;
        let single = if all.len() == 1 {
            all.remove(0)
        } else {
            return Err(TranslationException::new("Empty translation"));
        };
        if single.is_empty() {
            Err(TranslationException::new("Empty translation"))
        } else {
            Ok(single)
        }
    }

    /// Each of `texts` in `target`, in their order (empty where the service had nothing): DeepL
    /// takes them all in one request, the others one at a time. [TranslationException] when the
    /// service gives no answer.
    pub async fn translate_all(
        &self,
        service: &TranslationService,
        texts: &[String],
        target: &str,
        options: &Options<'_>,
    ) -> Result<Vec<String>> {
        let translations = match service.type_.as_str() {
            "deepl" => {
                if crate::screen_text::is_blank(&service.key) {
                    return Err(TranslationException::new("No DeepL API key"));
                }
                let mut all = Vec::new();
                for chunk in texts.chunks(DEEPL_MAX_TEXTS) {
                    let body = deepl_body(chunk, target, options.source, options.context, options.formality);
                    let auth = deepl_auth(&service.key);
                    let answer = send(
                        &service.type_,
                        self.http
                            .request(&deepl_url(&service.key, "translate"), &[("Authorization", &auth)], Some(&body)),
                    )
                    .await?;
                    let translations = parsed(&answer, deepl_translations)?;
                    if translations.len() != chunk.len() {
                        return Err(TranslationException::new(format!(
                            "DeepL sent {} translations for {} texts",
                            translations.len(),
                            chunk.len()
                        )));
                    }
                    all.extend(translations);
                }
                all
            }
            "libretranslate" => {
                let mut all = Vec::new();
                for text in texts {
                    let url = libre_url(&service.url)?;
                    let body = libre_body(text, target, &service.key, options.source);
                    let answer = send(&service.type_, self.http.request(&url, &[], Some(&body))).await?;
                    all.push(parsed(&answer, |b| {
                        get_string(&serde_json::from_str::<Value>(b).ok()?, "translatedText")
                    })?);
                }
                all
            }
            "custom" => {
                let mut all = Vec::new();
                for text in texts {
                    let url = custom_url(&service.url, text, target, options.source);
                    let answer = send(&service.type_, self.http.request(&url, &[], None)).await?;
                    all.push(custom_translation(&answer)?);
                }
                all
            }
            other => return Err(TranslationException::new(format!("Not an online service: {other}"))),
        };
        Ok(translations.into_iter().map(|t| t.trim().to_string()).collect())
    }

    /// How much of its characters DeepL's `key` has used this month
    pub async fn deepl_usage(&self, key: &str) -> Result<DeepLUsage> {
        if crate::screen_text::is_blank(key) {
            return Err(TranslationException::new("No DeepL API key"));
        }
        let auth = deepl_auth(key);
        let body = send(
            "deepl",
            self.http.request(&deepl_url(key, "usage"), &[("Authorization", &auth)], None),
        )
        .await?;
        parsed(&body, |b| {
            let o: Value = serde_json::from_str(b).ok()?;
            Some(DeepLUsage {
                used: get_long(o.get("character_count")?)?,
                limit: get_long(o.get("character_limit")?)?,
            })
        })
    }
}

/// The answer's body to a request, or why there's none
async fn send(type_: &str, request: impl Future<Output = io::Result<HttpResponse>>) -> Result<String> {
    let response = request.await.map_err(|e| TranslationException::new(e.to_string()))?;
    if !response.is_success() {
        return Err(TranslationException::new(http_error(type_, &response)));
    }
    Ok(response.text())
}

/// `read` of `body`, or "Unexpected answer" where Kotlin's org.json throws
fn parsed<T>(body: &str, read: impl FnOnce(&str) -> Option<T>) -> Result<T> {
    read(body).ok_or_else(|| TranslationException::new(format!("Unexpected answer: {}", take(body, 200))))
}

/// The first `n` characters of `s`
fn take(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// org.json's `getString` (JVM): a string, else it throws
fn get_string(o: &Value, key: &str) -> Option<String> {
    o.get(key)?.as_str().map(str::to_string)
}

/// org.json's `getLong`: a number (truncated) or a string of one
fn get_long(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .ok()
            .or_else(|| s.trim().parse::<f64>().ok().map(|f| f as i64)),
        _ => None,
    }
}

/// DeepL API Free keys end in ":fx" and have their own server. Kotlin's default endpoint is "translate".
pub fn deepl_url(key: &str, endpoint: &str) -> String {
    if key.trim().ends_with(":fx") {
        format!("https://api-free.deepl.com/v2/{endpoint}")
    } else {
        format!("https://api.deepl.com/v2/{endpoint}")
    }
}

fn deepl_auth(key: &str) -> String {
    format!("DeepL-Auth-Key {}", key.trim())
}

/// DeepL's codes: English and Portuguese need a variant, Chinese its script.
pub fn deepl_target(code: &str) -> String {
    match code {
        "en" => "EN-US".into(),
        "pt" => "PT-BR".into(),
        "zh" => "ZH-HANS".into(),
        _ => code.to_uppercase(),
    }
}

/// `texts` from `source` (none: DeepL tells the language) into `target`, with the `context`
/// they're in, and the `formality` asked for: "prefer_", so languages without one don't make it
/// an error.
pub fn deepl_body(texts: &[String], target: &str, source: &str, context: Option<&str>, formality: &str) -> String {
    let mut o = Map::new();
    o.insert(
        "text".into(),
        Value::Array(texts.iter().map(|t| Value::String(t.clone())).collect()),
    );
    if !crate::screen_text::is_blank(source) {
        o.insert("source_lang".into(), source.to_uppercase().into());
    }
    o.insert("target_lang".into(), deepl_target(target).into());
    if let Some(context) = context.map(str::trim).filter(|c| !c.is_empty()) {
        o.insert("context".into(), context.into());
    }
    match formality {
        FORMALITY_MORE => {
            o.insert("formality".into(), "prefer_more".into());
        }
        FORMALITY_LESS => {
            o.insert("formality".into(), "prefer_less".into());
        }
        _ => {}
    }
    Value::Object(o).to_string()
}

/// DeepL's translations, in the order of the texts sent; None where org.json throws
pub fn deepl_translations(body: &str) -> Option<Vec<String>> {
    let o: Value = serde_json::from_str(body).ok()?;
    o.get("translations")?.as_array()?.iter().map(|t| get_string(t, "text")).collect()
}

/// A server's address, or its /translate endpoint as it is.
pub fn libre_url(url: &str) -> Result<String> {
    let base = url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(TranslationException::new("No LibreTranslate server"));
    }
    Ok(if base.ends_with("/translate") {
        base.to_string()
    } else {
        format!("{base}/translate")
    })
}

/// Kotlin's default `source` is Japanese
pub fn libre_body(text: &str, target: &str, key: &str, source: &str) -> String {
    let mut o = Map::new();
    o.insert("q".into(), text.into());
    o.insert(
        "source".into(),
        libre_code(if crate::screen_text::is_blank(source) { "auto" } else { source }).into(),
    );
    o.insert("target".into(), libre_code(target).into());
    o.insert("format".into(), "text".into());
    if !crate::screen_text::is_blank(key) {
        o.insert("api_key".into(), key.trim().into());
    }
    Value::Object(o).to_string()
}

fn libre_code(code: &str) -> &str {
    if code == "zh" { "zh-Hans" } else { code }
}

static CUSTOM_PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(text|source|target)\}").unwrap());

/// A custom URL with {text}, {source} and {target} filled in (URL-encoded); {source} is "auto"
/// for the service to tell. Kotlin's default `source` is Japanese.
pub fn custom_url(template: &str, text: &str, target: &str, source: &str) -> String {
    CUSTOM_PLACEHOLDER
        .replace_all(template.trim(), |m: &Captures| {
            let value = match &m[1] {
                "text" => text,
                "source" if crate::screen_text::is_blank(source) => "auto",
                "source" => source,
                _ => target,
            };
            url_encoder_encode(value).replace('+', "%20")
        })
        .into_owned()
}

/// A custom URL's answer: plain text, or JSON with the translation in "translatedText",
/// "translation", "text" or "result" (also inside a list or one level down), or Google's
/// [[["translation", "original", ...], ...]]. Malformed JSON is "Unexpected answer" (Kotlin's
/// org.json throws its own exception, which `translate` reports so).
pub fn custom_translation(body: &str) -> Result<String> {
    let trimmed = body.trim();
    if !trimmed.starts_with('{') && !trimmed.starts_with('[') && !trimmed.starts_with('"') {
        return Ok(trimmed.to_string());
    }
    // JSONTokener.nextValue: the first value, whatever follows it
    let value = serde_json::Deserializer::from_str(trimmed)
        .into_iter::<Value>()
        .next()
        .and_then(|v| v.ok())
        .ok_or_else(|| TranslationException::new(format!("Unexpected answer: {}", take(trimmed, 200))))?;
    find_text(&value, 0).ok_or_else(|| TranslationException::new(format!("No translation in the answer: {}", take(trimmed, 200))))
}

const TEXT_KEYS: [&str; 7] = [
    "translatedText",
    "translation",
    "translated",
    "text",
    "result",
    "data",
    "translations",
];

fn find_text(value: &Value, depth: usize) -> Option<String> {
    if depth > 4 {
        return None;
    }
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => TEXT_KEYS.iter().find_map(|key| o.get(*key).and_then(|v| find_text(v, depth + 1))),
        Value::Array(a) => {
            let first = a.first()?;
            // Google's answer: a list of [translation, original, ...] parts
            match first {
                Value::Array(parts) if matches!(parts.first(), Some(Value::Array(_))) => {
                    let text: String = parts.iter().filter_map(|p| p.as_array()?.first()?.as_str()).collect();
                    (!text.is_empty()).then_some(text)
                }
                _ => find_text(first, depth + 1),
            }
        }
        _ => None,
    }
}

fn http_error(type_: &str, response: &HttpResponse) -> String {
    let body = response.text();
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .filter(Value::is_object)
        .map(|o| {
            let message = opt_string(&o, "message");
            if message.is_empty() { opt_string(&o, "error") } else { message }
        })
        .filter(|d| !d.is_empty())
        // not an error page's HTML
        .unwrap_or_else(|| {
            let trimmed = body.trim();
            if trimmed.starts_with('<') {
                String::new()
            } else {
                take(trimmed, 200).to_string()
            }
        });
    match response.code {
        403 if type_ == "deepl" => "DeepL refused the API key".into(),
        456 if type_ == "deepl" => "DeepL: the month's quota is used up".into(),
        429 => "Too many requests, try again later".into(),
        code if !crate::screen_text::is_blank(&detail) => format!("HTTP {code}: {detail}"),
        code => format!("HTTP {code}"),
    }
}

#[cfg(test)]
#[path = "online_translation_tests.rs"]
mod tests;
