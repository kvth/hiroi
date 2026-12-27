//! Port of the Kotlin core's `audio/WordAudio.kt`.
//!
//! Kotlin's `fetch` and `post` lambdas are requests through the async [Http] trait (the
//! translation's); `WordAudio.httpFetch` and the like are [audio_http] with the `net` feature.

use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::{Value, json};

use super::local_audio::{self, LocalAudioStore};
use crate::japanese::japanese;
use crate::org_json::opt_string;
use crate::share::share_target::url_encoder_encode;
use crate::translation::online_translation::Http;

/// Where word audio comes from, as Yomitan's audio sources (settings → Audio → Sources): `type_` is
/// "jpod101", "language-pod-101" (JapanesePod101's dictionary), "jisho", "lingua-libre" and
/// "wiktionary" (recordings on Wikimedia Commons), "custom" (a URL with {term}, {reading} and
/// {language}), "custom-json" (a URL answering with a list of audio URLs), "local" (the local
/// audio database, LocalAudio), "text-to-speech" or "text-to-speech-reading".
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AudioSource {
    pub type_: String,
    pub url: String,
}

pub const TYPES: [&str; 10] = [
    "jpod101",
    "language-pod-101",
    "jisho",
    "lingua-libre",
    "wiktionary",
    "local",
    "custom",
    "custom-json",
    "text-to-speech",
    "text-to-speech-reading",
];

impl AudioSource {
    pub fn new(type_: &str) -> Self {
        AudioSource {
            type_: type_.into(),
            url: String::new(),
        }
    }

    pub fn with_url(type_: &str, url: &str) -> Self {
        AudioSource {
            type_: type_.into(),
            url: url.into(),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"type": self.type_, "url": self.url})
    }

    /// The source in `o`; None without a "type" (where org.json's `getString` throws)
    pub fn from_json(o: &Value) -> Option<Self> {
        Some(AudioSource {
            type_: o.get("type")?.as_str()?.to_string(),
            url: opt_string(o, "url"),
        })
    }
}

/// One recording a source offers: a URL to download, or text for the phone's text-to-speech.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AudioInfo {
    pub source: AudioSource,
    pub url: Option<String>,
    pub speak: Option<String>,
    pub name: Option<String>,
}

impl AudioInfo {
    /// A recording to download from `url`
    pub fn url(source: AudioSource, url: &str) -> Self {
        AudioInfo {
            source,
            url: Some(url.into()),
            ..Default::default()
        }
    }

    /// Text to speak
    pub fn speak(source: AudioSource, text: &str) -> Self {
        AudioInfo {
            source,
            speak: Some(text.into()),
            ..Default::default()
        }
    }

    pub fn named(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }
}

/// A recording that's there: its bytes, or for text-to-speech none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub info: AudioInfo,
    pub bytes: Option<Vec<u8>>,
}

/// A server's answer: its status `code` (0: none, as when there's no network or it took too long),
/// the `body` if it's a success, and how many seconds it asked to wait before asking again
/// (`retry_after`, its Retry-After) if it said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpAnswer {
    pub code: u16,
    pub body: Option<Vec<u8>>,
    pub retry_after: Option<i32>,
}

/// The SHA-256 of JapanesePod101's "the audio for this clip is currently not available" clip
pub const JPOD101_NO_AUDIO: &str = "ae6398b5a27bc8c0a771df6c907ade794be15518174773c58c7c7ddd17098906";

/// JapanesePod101's dictionary, which LanguagePod101 asks for a word (a form posted to it)
pub const LANGUAGEPOD101_DICTIONARY: &str = "https://www.japanesepod101.com/learningcenter/reference/dictionary_post";

/// Wikimedia Commons' API, as Yomitan asks it
const COMMONS_API: &str = "https://commons.wikimedia.org/w/api.php?action=query&format=json";

/// The most of a recording downloaded, as Kotlin's `httpFetch`
pub const MAX_DOWNLOAD: usize = 10 * 1024 * 1024;

/// Kotlin's `WordAudio.httpFetch`'s connection: Wikimedia asks for a User-Agent that says what
/// the app is and where to find it; 5 s to connect, 10 s to read, up to 10 MB
#[cfg(feature = "net")]
pub fn audio_http() -> crate::translation::online_translation::ReqwestHttp {
    crate::translation::online_translation::ReqwestHttp::new(
        "Hiroi (https://github.com/kvth/hiroi)",
        std::time::Duration::from_secs(5),
        std::time::Duration::from_secs(10),
        Some(MAX_DOWNLOAD),
    )
}

/// Downloads `url` as Kotlin's `httpFetch` does, with why it failed (Kotlin's `httpGet`)
pub async fn http_get(http: &impl Http, url: &str) -> HttpAnswer {
    match http.request(url, &[], None).await {
        Err(_) => HttpAnswer {
            code: 0,
            body: None,
            retry_after: None,
        },
        Ok(response) if !response.is_success() => {
            let retry_after = response.header("Retry-After").and_then(|v| v.trim().parse().ok());
            HttpAnswer {
                code: response.code,
                body: None,
                retry_after,
            }
        }
        Ok(response) => {
            let mut body = response.body;
            body.truncate(MAX_DOWNLOAD);
            HttpAnswer {
                code: response.code,
                body: Some(body),
                retry_after: None,
            }
        }
    }
}

/// Finds and downloads word audio as Yomitan's AudioDownloader does (audio-downloader.js), source
/// by source. Its [Http] gets a URL's bytes and posts forms; tests replace it, and `no_audio`, the
/// SHA-256 of JapanesePod101's "no audio" clip. `local` is the local audio database, if there's
/// one, and `local_order` the order of its sources.
pub struct WordAudio<H> {
    http: H,
    no_audio: String,
    local: Box<dyn Fn() -> Option<Arc<dyn LocalAudioStore>> + Send + Sync>,
    local_order: Vec<String>,
}

impl<H: Http> WordAudio<H> {
    /// Kotlin's defaults: JapanesePod101's no-audio clip, no local database, its sources in the add-on's order
    pub fn new(http: H) -> Self {
        WordAudio {
            http,
            no_audio: JPOD101_NO_AUDIO.into(),
            local: Box::new(|| None),
            local_order: local_audio::default_order(),
        }
    }

    pub fn with_no_audio(mut self, sha256: &str) -> Self {
        self.no_audio = sha256.into();
        self
    }

    pub fn with_local(mut self, local: impl Fn() -> Option<Arc<dyn LocalAudioStore>> + Send + Sync + 'static) -> Self {
        self.local = Box::new(local);
        self
    }

    /// The order of the local database's sources (Kotlin reads it from a lambda each time; the
    /// settings give it when they make a WordAudio)
    pub fn with_local_order(mut self, order: Vec<String>) -> Self {
        self.local_order = order;
        self
    }

    /// `url`'s bytes, None if it fails (Kotlin's `fetch`)
    async fn fetch(&self, url: &str) -> Option<Vec<u8>> {
        let response = self.http.request(url, &[], None).await.ok()?;
        response.is_success().then_some(response.body)
    }

    /// `form` posted to `url` (application/x-www-form-urlencoded), the answer as [fetch](Self::fetch) (Kotlin's `post`)
    async fn post(&self, url: &str, form: &str) -> Option<Vec<u8>> {
        let response = self
            .http
            .request(url, &[("Content-Type", "application/x-www-form-urlencoded")], Some(form))
            .await
            .ok()?;
        response.is_success().then_some(response.body)
    }

    /// What `source` offers for a word; empty if it has nothing (or failed to say).
    pub async fn infos(&self, source: &AudioSource, term: &str, reading: &str) -> Vec<AudioInfo> {
        self.try_infos(source, term, reading).await.unwrap_or_default()
    }

    async fn try_infos(&self, source: &AudioSource, term: &str, reading: &str) -> Option<Vec<AudioInfo>> {
        let info = |url: &str| AudioInfo::url(source.clone(), url);
        Some(match source.type_.as_str() {
            "jpod101" => vec![info(&jpod101_url(term, reading))],
            "language-pod-101" => self.language_pod101(term, reading).await.iter().map(|u| info(u)).collect(),
            "jisho" => self.jisho_url(term, reading).await.map(|u| vec![info(&u)]).unwrap_or_default(),
            "lingua-libre" => {
                let search = format!("intitle:/-{term}.wav/i incategory:\"Lingua_Libre_pronunciation-jpn\"");
                self.commons(source, &search, |title, user| lingua_libre_name(title, user, term))
                    .await?
            }
            "wiktionary" => {
                let search = format!("intitle:/ja(-[a-zA-Z]{{2}})?-{term}[0123456789]*.ogg/i");
                self.commons(source, &search, |title, user| wiktionary_name(title, user, term))
                    .await?
            }
            "custom" => vec![info(&custom_url(&source.url, term, reading))],
            "custom-json" => {
                let Some(bytes) = self.fetch(&custom_url(&source.url, term, reading)).await else {
                    return Some(Vec::new());
                };
                custom_json(source, &String::from_utf8_lossy(&bytes))?
            }
            "local" => match (self.local)() {
                Some(store) => local_audio::sorted(store.recordings(term, &local_audio::readings(reading)), &self.local_order)
                    .iter()
                    .map(|r| info(&local_audio::url(r)).named(Some(local_audio::name(r))))
                    .collect(),
                None => Vec::new(),
            },
            "text-to-speech" => vec![AudioInfo::speak(source.clone(), term)],
            "text-to-speech-reading" => vec![AudioInfo::speak(source.clone(), if reading.is_empty() { term } else { reading })],
            _ => Vec::new(),
        })
    }

    /// The recording at `info`, or None if there's none (JapanesePod101's "no audio" clip counts as none).
    pub async fn download(&self, info: &AudioInfo) -> Option<Vec<u8>> {
        let url = info.url.as_deref()?;
        // A recording in the local audio database is read from it
        if let Some((source, file)) = local_audio::parse(url) {
            return (self.local)()?.data(&source, &file).filter(|b| !b.is_empty());
        }
        let bytes = self.fetch(url).await.filter(|b| !b.is_empty())?;
        (info.source.type_ != "jpod101" || sha256_hex(&bytes) != self.no_audio).then_some(bytes)
    }

    /// The first recording the `sources` have, in their order, as Yomitan's audio button plays it;
    /// text-to-speech counts only if `speech` is allowed (Kotlin's default). None if none has one.
    pub async fn first(&self, sources: &[AudioSource], term: &str, reading: &str, speech: bool) -> Option<Found> {
        // first_with's loop with download itself: a future of an async closure borrowing self isn't Send
        for source in sources {
            for info in self.infos(source, term, reading).await {
                if info.speak.is_some() {
                    if speech {
                        return Some(Found { info, bytes: None });
                    }
                    continue;
                }
                if let Some(bytes) = self.download(&info).await {
                    return Some(Found { info, bytes: Some(bytes) });
                }
            }
        }
        None
    }

    /// [first](Self::first) with `download` getting a recording's bytes (Kotlin's `download` argument)
    pub async fn first_with(
        &self,
        sources: &[AudioSource],
        term: &str,
        reading: &str,
        speech: bool,
        download: impl AsyncFn(&AudioInfo) -> Option<Vec<u8>>,
    ) -> Option<Found> {
        for source in sources {
            for info in self.infos(source, term, reading).await {
                if info.speak.is_some() {
                    if speech {
                        return Some(Found { info, bytes: None });
                    }
                    continue;
                }
                if let Some(bytes) = download(&info).await {
                    return Some(Found { info, bytes: Some(bytes) });
                }
            }
        }
        None
    }

    async fn language_pod101(&self, term: &str, reading: &str) -> Vec<String> {
        let Some(html) = self.post(LANGUAGEPOD101_DICTIONARY, &language_pod101_form(term)).await else {
            return Vec::new();
        };
        language_pod101_audio(&String::from_utf8_lossy(&html), term, reading, LANGUAGEPOD101_DICTIONARY)
    }

    /// The recordings a Commons `search` finds (up to 10, as Yomitan's), in its order, that `name`
    /// names from their title and who uploaded them; it says None to those that aren't the word's.
    /// Yomitan asks for each file's address on its own; one request asks for all of them here.
    /// None where an answer isn't what it should be (Kotlin throws).
    async fn commons(
        &self,
        source: &AudioSource,
        search: &str,
        name: impl Fn(&str, &str) -> Option<String> + Send,
    ) -> Option<Vec<AudioInfo>> {
        let titles = match self
            .fetch(&format!(
                "{COMMONS_API}&list=search&srnamespace=6&srsearch={}",
                url_encoder_encode(search)
            ))
            .await
        {
            Some(bytes) => commons_titles(&String::from_utf8_lossy(&bytes))?,
            None => Vec::new(),
        };
        if titles.is_empty() {
            return Some(Vec::new());
        }
        let url = format!(
            "{COMMONS_API}&prop=imageinfo&iiprop={}&titles={}",
            url_encoder_encode("user|url"),
            url_encoder_encode(&titles.join("|"))
        );
        let files = match self.fetch(&url).await {
            Some(bytes) => commons_files(&String::from_utf8_lossy(&bytes))?,
            None => Default::default(),
        };
        Some(
            titles
                .iter()
                .filter_map(|title| {
                    let (url, user) = files.get(title)?;
                    Some(AudioInfo::url(source.clone(), url).named(Some(name(title, user)?)))
                })
                .collect(),
        )
    }

    async fn jisho_url(&self, term: &str, reading: &str) -> Option<String> {
        let page = format!("https://jisho.org/search/{}", url_encoder_encode(term).replace('+', "%20"));
        let html = self.fetch(&page).await?;
        jisho_audio(&String::from_utf8_lossy(&html), term, reading, &page)
    }
}

/// JapanesePod101's audio for a word; a word written in kana alone goes by its reading only.
pub fn jpod101_url(term: &str, reading: &str) -> String {
    let kana_only = reading == term && japanese::is_kana_only(term);
    let mut params = Vec::new();
    if !kana_only && !term.is_empty() {
        params.push(format!("kanji={}", url_encoder_encode(term)));
    }
    if !reading.is_empty() {
        params.push(format!("kana={}", url_encoder_encode(reading)));
    }
    format!(
        "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?{}",
        params.join("&")
    )
}

static BRACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([^}]*)\}").unwrap());

/// A custom source's URL with {term}, {reading} and {language} filled in (other {…} stay).
pub fn custom_url(template: &str, term: &str, reading: &str) -> String {
    BRACES
        .replace_all(template, |m: &regex::Captures| match &m[1] {
            "term" => term.to_string(),
            "reading" => reading.to_string(),
            "language" => "ja".to_string(),
            _ => m[0].to_string(),
        })
        .into_owned()
}

/// A custom JSON source's answer: {"type": "audioSourceList", "audioSources": [{"url", "name"?}]};
/// None where it isn't one (Kotlin throws).
pub fn custom_json(source: &AudioSource, json: &str) -> Option<Vec<AudioInfo>> {
    let list: Value = serde_json::from_str(json).ok().filter(Value::is_object)?;
    if opt_string(&list, "type") != "audioSourceList" {
        return None;
    }
    list.get("audioSources")?
        .as_array()?
        .iter()
        .map(|item| {
            let url = item.get("url")?.as_str()?;
            let name = opt_string(item, "name");
            Some(AudioInfo::url(source.clone(), url).named((!name.is_empty()).then_some(name)))
        })
        .collect()
}

/// The form LanguagePod101 posts: an exact search for `term`
pub fn language_pod101_form(term: &str) -> String {
    [
        ("post", "dictionary_reference"),
        ("match_type", "exact"),
        ("search_query", term),
        ("vulgar", "true"),
    ]
    .iter()
    .map(|(k, v)| format!("{k}={}", url_encoder_encode(v)))
    .collect::<Vec<_>>()
    .join("&")
}

/// Java's `\s`: ASCII whitespace only
const S: &str = r"[ \t\n\x0B\x0C\r]";

static CLASS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r#"\bclass{S}*={S}*["']([^"']*)["']"#)).unwrap());
static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("{S}+")).unwrap());
static SOURCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r#"<source[^>]*\bsrc{S}*={S}*["']([^"']+)["']"#)).unwrap());
static KANA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"\bclass{S}*={S}*["'](?:[^"']*{S})?dc-vocab_kana(?:{S}[^"']*)?["'][^>]*>([^<]*)<"#
    ))
    .unwrap()
});
static JISHO_SOURCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<source[^>]*\bsrc="([^"]+)""#).unwrap());

/// The recordings in JapanesePod101's dictionary answer: in each row (class dc-result-row),
/// its first <audio>'s <source>, if the row's kana (dc-vocab_kana) are `reading`; a word
/// written in kana alone takes every row.
pub fn language_pod101_audio(html: &str, term: &str, reading: &str, page_url: &str) -> Vec<String> {
    let starts: Vec<usize> = CLASS
        .captures_iter(html)
        .filter(|c| WHITESPACE.split(&c[1]).any(|class| class == "dc-result-row"))
        .map(|c| c.get(0).unwrap().start())
        .collect();
    let mut urls: Vec<String> = Vec::new();
    for (i, &start) in starts.iter().enumerate() {
        let row = &html[start..starts.get(i + 1).copied().unwrap_or(html.len())];
        let Some(audio) = row.find("<audio") else { continue };
        let Some(src) = SOURCE.captures_at(row, audio).map(|c| c[1].to_string()) else {
            continue;
        };
        let Some(kana) = KANA.captures(row).map(|c| c[1].to_string()).filter(|k| !k.is_empty()) else {
            continue;
        };
        if reading != term && reading != kana {
            continue;
        }
        let url = resolve(page_url, &src.replace("&amp;", "&"));
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls
}

/// The file titles a Commons search found; None where the answer isn't one (Kotlin throws)
pub fn commons_titles(json: &str) -> Option<Vec<String>> {
    let o: Value = serde_json::from_str(json).ok()?;
    o.get("query")?
        .get("search")?
        .as_array()?
        .iter()
        .map(|s| Some(s.get("title")?.as_str()?.to_string()))
        .collect()
}

/// Each file's address and who uploaded it, by title, from Commons' imageinfo; None where the
/// answer isn't one (Kotlin throws)
pub fn commons_files(json: &str) -> Option<indexmap::IndexMap<String, (String, String)>> {
    let o: Value = serde_json::from_str(json).ok()?;
    let pages = o.get("query")?.get("pages")?.as_object()?;
    let mut files = indexmap::IndexMap::new();
    for page in pages.values() {
        let Some(info) = page
            .get("imageinfo")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .filter(|i| i.is_object())
        else {
            continue;
        };
        let get = |o: &Value, key: &str| o.get(key)?.as_str().map(str::to_string);
        files.insert(get(page, "title")?, (get(info, "url")?, get(info, "user")?));
    }
    Some(files)
}

/// A Lingua Libre recording of `term` is File:LL-Q…(jpn)-{who recorded it}-{term}.wav, and named by who that is
pub fn lingua_libre_name(title: &str, user: &str, term: &str) -> Option<String> {
    let pattern = format!(
        r"(?i)^File:LL-Q[0-9]+{S}+\(jpn\)-{}-{}\.wav$",
        regex::escape(user),
        regex::escape(term)
    );
    Regex::new(&pattern).ok()?.is_match(title).then(|| user.to_string())
}

/// A Wiktionary recording of `term` is File:ja-{term}.ogg (a number may follow), or with a
/// region, ja-JP-{term}.ogg; named by who recorded it, after the region's name if there's one.
pub fn wiktionary_name(title: &str, user: &str, term: &str) -> Option<String> {
    let term = regex::escape(term);
    if !Regex::new(&format!(r"(?i)^File:ja(-[a-zA-Z0-9_]{{2}})?-{term}[0-9]*\.ogg$"))
        .ok()?
        .is_match(title)
    {
        return None;
    }
    let Some(region) = Regex::new(&format!(r"(?i)^File:ja-([a-zA-Z0-9_]{{2}})-{term}"))
        .ok()?
        .captures(title)
        .map(|c| c[1].to_uppercase())
    else {
        return Some(user.to_string());
    };
    let name = COUNTRIES
        .iter()
        .find(|(code, _)| *code == region)
        .map_or(region.as_str(), |(_, name)| name);
    Some(format!("({name}) {user}"))
}

/// Jisho's word page lists its recording as <audio id="audio_{term}:{reading}"><source src="…">.
pub fn jisho_audio(html: &str, term: &str, reading: &str, page_url: &str) -> Option<String> {
    let start = html.find(&format!("id=\"audio_{term}:{reading}\""))?;
    let end = start + html[start..].find("</audio>")?;
    let src = JISHO_SOURCE.captures(&html[start..end])?[1].to_string();
    Some(resolve(page_url, &src.replace("&amp;", "&")))
}

/// Java's `URI(base).resolve(reference).toString()` (RFC 2396, as Java has it)
pub(crate) fn resolve(base: &str, reference: &str) -> String {
    let r = Uri::parse(reference);
    if r.scheme.is_some() {
        return reference.to_string();
    }
    let b = Uri::parse(base);
    if r.authority.is_none() && r.path.is_empty() && r.query.is_none() && r.fragment.is_some() {
        return Uri { fragment: r.fragment, ..b }.to_string();
    }
    let (authority, path) = if r.authority.is_some() {
        (r.authority, r.path)
    } else if r.path.starts_with('/') {
        (b.authority, normalize(&r.path))
    } else {
        let directory = b.path.rfind('/').map_or("", |i| &b.path[..=i]);
        (b.authority, normalize(&format!("{directory}{}", r.path)))
    };
    Uri {
        scheme: b.scheme,
        authority,
        path,
        query: r.query,
        fragment: r.fragment,
    }
    .to_string()
}

/// A URI's parts
struct Uri {
    scheme: Option<String>,
    authority: Option<String>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl Uri {
    fn parse(text: &str) -> Uri {
        let (rest, fragment) = match text.split_once('#') {
            Some((r, f)) => (r, Some(f.to_string())),
            None => (text, None),
        };
        let (rest, query) = match rest.split_once('?') {
            Some((r, q)) => (r, Some(q.to_string())),
            None => (rest, None),
        };
        let scheme_end = rest.find(':').filter(|&i| {
            let scheme = &rest[..i];
            !rest[..i].contains('/')
                && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        });
        let (scheme, rest) = match scheme_end {
            Some(i) => (Some(rest[..i].to_string()), &rest[i + 1..]),
            None => (None, rest),
        };
        let (authority, path) = match rest.strip_prefix("//") {
            Some(after) => {
                let end = after.find('/').unwrap_or(after.len());
                (Some(after[..end].to_string()), after[end..].to_string())
            }
            None => (None, rest.to_string()),
        };
        Uri {
            scheme,
            authority,
            path,
            query,
            fragment,
        }
    }
}

impl std::fmt::Display for Uri {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(scheme) = &self.scheme {
            write!(f, "{scheme}:")?;
        }
        if let Some(authority) = &self.authority {
            write!(f, "//{authority}")?;
        }
        f.write_str(&self.path)?;
        if let Some(query) = &self.query {
            write!(f, "?{query}")?;
        }
        if let Some(fragment) = &self.fragment {
            write!(f, "#{fragment}")?;
        }
        Ok(())
    }
}

/// A path without its "." segments and "segment/.." pairs (Java's `URI.normalize`)
fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let segments: Vec<&str> = path.split('/').skip(usize::from(absolute)).collect();
    let last = segments.len().saturating_sub(1);
    let mut out: Vec<&str> = Vec::new();
    let mut directory = false;
    for (i, segment) in segments.iter().enumerate() {
        directory = false;
        match *segment {
            "." => directory = true,
            ".." if out.last().is_some_and(|s| *s != "..") => {
                out.pop();
                directory = true;
            }
            "" if i != last => {}
            s => out.push(s),
        }
    }
    let mut text = if absolute { "/".to_string() } else { String::new() };
    text.push_str(&out.join("/"));
    if directory && !text.ends_with('/') && !out.is_empty() {
        text.push('/');
    }
    text
}

/// SHA-256 of `bytes` as lowercase hex, for the no-audio clip's check
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// ISO 3166 regions by their names in English, as Java's `Locale.getDisplayCountry(Locale.ENGLISH)`
/// (JDK 21) gives them; another code shows as it is, as Java shows one it doesn't know
const COUNTRIES: &[(&str, &str)] = &[
    ("AD", "Andorra"),
    ("AE", "United Arab Emirates"),
    ("AF", "Afghanistan"),
    ("AG", "Antigua & Barbuda"),
    ("AI", "Anguilla"),
    ("AL", "Albania"),
    ("AM", "Armenia"),
    ("AO", "Angola"),
    ("AQ", "Antarctica"),
    ("AR", "Argentina"),
    ("AS", "American Samoa"),
    ("AT", "Austria"),
    ("AU", "Australia"),
    ("AW", "Aruba"),
    ("AX", "Åland Islands"),
    ("AZ", "Azerbaijan"),
    ("BA", "Bosnia & Herzegovina"),
    ("BB", "Barbados"),
    ("BD", "Bangladesh"),
    ("BE", "Belgium"),
    ("BF", "Burkina Faso"),
    ("BG", "Bulgaria"),
    ("BH", "Bahrain"),
    ("BI", "Burundi"),
    ("BJ", "Benin"),
    ("BL", "St. Barthélemy"),
    ("BM", "Bermuda"),
    ("BN", "Brunei"),
    ("BO", "Bolivia"),
    ("BQ", "Caribbean Netherlands"),
    ("BR", "Brazil"),
    ("BS", "Bahamas"),
    ("BT", "Bhutan"),
    ("BV", "Bouvet Island"),
    ("BW", "Botswana"),
    ("BY", "Belarus"),
    ("BZ", "Belize"),
    ("CA", "Canada"),
    ("CC", "Cocos (Keeling) Islands"),
    ("CD", "Congo - Kinshasa"),
    ("CF", "Central African Republic"),
    ("CG", "Congo - Brazzaville"),
    ("CH", "Switzerland"),
    ("CI", "Côte d’Ivoire"),
    ("CK", "Cook Islands"),
    ("CL", "Chile"),
    ("CM", "Cameroon"),
    ("CN", "China"),
    ("CO", "Colombia"),
    ("CR", "Costa Rica"),
    ("CU", "Cuba"),
    ("CV", "Cape Verde"),
    ("CW", "Curaçao"),
    ("CX", "Christmas Island"),
    ("CY", "Cyprus"),
    ("CZ", "Czechia"),
    ("DE", "Germany"),
    ("DJ", "Djibouti"),
    ("DK", "Denmark"),
    ("DM", "Dominica"),
    ("DO", "Dominican Republic"),
    ("DZ", "Algeria"),
    ("EC", "Ecuador"),
    ("EE", "Estonia"),
    ("EG", "Egypt"),
    ("EH", "Western Sahara"),
    ("ER", "Eritrea"),
    ("ES", "Spain"),
    ("ET", "Ethiopia"),
    ("FI", "Finland"),
    ("FJ", "Fiji"),
    ("FK", "Falkland Islands"),
    ("FM", "Micronesia"),
    ("FO", "Faroe Islands"),
    ("FR", "France"),
    ("GA", "Gabon"),
    ("GB", "United Kingdom"),
    ("GD", "Grenada"),
    ("GE", "Georgia"),
    ("GF", "French Guiana"),
    ("GG", "Guernsey"),
    ("GH", "Ghana"),
    ("GI", "Gibraltar"),
    ("GL", "Greenland"),
    ("GM", "Gambia"),
    ("GN", "Guinea"),
    ("GP", "Guadeloupe"),
    ("GQ", "Equatorial Guinea"),
    ("GR", "Greece"),
    ("GS", "South Georgia & South Sandwich Islands"),
    ("GT", "Guatemala"),
    ("GU", "Guam"),
    ("GW", "Guinea-Bissau"),
    ("GY", "Guyana"),
    ("HK", "Hong Kong SAR China"),
    ("HM", "Heard & McDonald Islands"),
    ("HN", "Honduras"),
    ("HR", "Croatia"),
    ("HT", "Haiti"),
    ("HU", "Hungary"),
    ("ID", "Indonesia"),
    ("IE", "Ireland"),
    ("IL", "Israel"),
    ("IM", "Isle of Man"),
    ("IN", "India"),
    ("IO", "British Indian Ocean Territory"),
    ("IQ", "Iraq"),
    ("IR", "Iran"),
    ("IS", "Iceland"),
    ("IT", "Italy"),
    ("JE", "Jersey"),
    ("JM", "Jamaica"),
    ("JO", "Jordan"),
    ("JP", "Japan"),
    ("KE", "Kenya"),
    ("KG", "Kyrgyzstan"),
    ("KH", "Cambodia"),
    ("KI", "Kiribati"),
    ("KM", "Comoros"),
    ("KN", "St. Kitts & Nevis"),
    ("KP", "North Korea"),
    ("KR", "South Korea"),
    ("KW", "Kuwait"),
    ("KY", "Cayman Islands"),
    ("KZ", "Kazakhstan"),
    ("LA", "Laos"),
    ("LB", "Lebanon"),
    ("LC", "St. Lucia"),
    ("LI", "Liechtenstein"),
    ("LK", "Sri Lanka"),
    ("LR", "Liberia"),
    ("LS", "Lesotho"),
    ("LT", "Lithuania"),
    ("LU", "Luxembourg"),
    ("LV", "Latvia"),
    ("LY", "Libya"),
    ("MA", "Morocco"),
    ("MC", "Monaco"),
    ("MD", "Moldova"),
    ("ME", "Montenegro"),
    ("MF", "St. Martin"),
    ("MG", "Madagascar"),
    ("MH", "Marshall Islands"),
    ("MK", "North Macedonia"),
    ("ML", "Mali"),
    ("MM", "Myanmar (Burma)"),
    ("MN", "Mongolia"),
    ("MO", "Macao SAR China"),
    ("MP", "Northern Mariana Islands"),
    ("MQ", "Martinique"),
    ("MR", "Mauritania"),
    ("MS", "Montserrat"),
    ("MT", "Malta"),
    ("MU", "Mauritius"),
    ("MV", "Maldives"),
    ("MW", "Malawi"),
    ("MX", "Mexico"),
    ("MY", "Malaysia"),
    ("MZ", "Mozambique"),
    ("NA", "Namibia"),
    ("NC", "New Caledonia"),
    ("NE", "Niger"),
    ("NF", "Norfolk Island"),
    ("NG", "Nigeria"),
    ("NI", "Nicaragua"),
    ("NL", "Netherlands"),
    ("NO", "Norway"),
    ("NP", "Nepal"),
    ("NR", "Nauru"),
    ("NU", "Niue"),
    ("NZ", "New Zealand"),
    ("OM", "Oman"),
    ("PA", "Panama"),
    ("PE", "Peru"),
    ("PF", "French Polynesia"),
    ("PG", "Papua New Guinea"),
    ("PH", "Philippines"),
    ("PK", "Pakistan"),
    ("PL", "Poland"),
    ("PM", "St. Pierre & Miquelon"),
    ("PN", "Pitcairn Islands"),
    ("PR", "Puerto Rico"),
    ("PS", "Palestinian Territories"),
    ("PT", "Portugal"),
    ("PW", "Palau"),
    ("PY", "Paraguay"),
    ("QA", "Qatar"),
    ("RE", "Réunion"),
    ("RO", "Romania"),
    ("RS", "Serbia"),
    ("RU", "Russia"),
    ("RW", "Rwanda"),
    ("SA", "Saudi Arabia"),
    ("SB", "Solomon Islands"),
    ("SC", "Seychelles"),
    ("SD", "Sudan"),
    ("SE", "Sweden"),
    ("SG", "Singapore"),
    ("SH", "St. Helena"),
    ("SI", "Slovenia"),
    ("SJ", "Svalbard & Jan Mayen"),
    ("SK", "Slovakia"),
    ("SL", "Sierra Leone"),
    ("SM", "San Marino"),
    ("SN", "Senegal"),
    ("SO", "Somalia"),
    ("SR", "Suriname"),
    ("SS", "South Sudan"),
    ("ST", "São Tomé & Príncipe"),
    ("SV", "El Salvador"),
    ("SX", "Sint Maarten"),
    ("SY", "Syria"),
    ("SZ", "Eswatini"),
    ("TC", "Turks & Caicos Islands"),
    ("TD", "Chad"),
    ("TF", "French Southern Territories"),
    ("TG", "Togo"),
    ("TH", "Thailand"),
    ("TJ", "Tajikistan"),
    ("TK", "Tokelau"),
    ("TL", "Timor-Leste"),
    ("TM", "Turkmenistan"),
    ("TN", "Tunisia"),
    ("TO", "Tonga"),
    ("TR", "Türkiye"),
    ("TT", "Trinidad & Tobago"),
    ("TV", "Tuvalu"),
    ("TW", "Taiwan"),
    ("TZ", "Tanzania"),
    ("UA", "Ukraine"),
    ("UG", "Uganda"),
    ("UM", "U.S. Outlying Islands"),
    ("US", "United States"),
    ("UY", "Uruguay"),
    ("UZ", "Uzbekistan"),
    ("VA", "Vatican City"),
    ("VC", "St. Vincent & Grenadines"),
    ("VE", "Venezuela"),
    ("VG", "British Virgin Islands"),
    ("VI", "U.S. Virgin Islands"),
    ("VN", "Vietnam"),
    ("VU", "Vanuatu"),
    ("WF", "Wallis & Futuna"),
    ("WS", "Samoa"),
    ("YE", "Yemen"),
    ("YT", "Mayotte"),
    ("ZA", "South Africa"),
    ("ZM", "Zambia"),
    ("ZW", "Zimbabwe"),
];

#[cfg(test)]
#[path = "word_audio_tests.rs"]
pub(crate) mod tests;
