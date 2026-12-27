//! Port of the Kotlin core's `anki/ExampleSentences.kt`.
//!
//! Kotlin's `fetch: (String) -> ByteArray?` is the [Fetch] trait (async: it waits on the
//! network); a plain `Fn(&str) -> Option<Vec<u8>>` is one, as the tests' are, and with the `net`
//! feature [HttpFetch] is Kotlin's `httpFetch` over an [Http]. Positions in sentences are char
//! indices; Kotlin's `IntRange` of the word is a `Range<usize>` (its end exclusive).

use std::future::Future;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex};

use indexmap::IndexMap;
use regex::{Captures, Regex};
use serde_json::Value;

use crate::anki::example_corpus::{self, ExampleCorpus};
use crate::anki::furigana::html;
use crate::anki::structured_html::url_decode;
use crate::audio::word_audio::HttpAnswer;
use crate::japanese::japanese;
use crate::marks::word_matcher::{Options, WordMatcher};
use crate::org_json::{opt_long, opt_string};
use crate::share::share_target::url_encoder_encode;

/// An example sentence with the word, for a card: the `sentence`, where the `word` is in it (to
/// bold it), the sentence with `furigana` in Anki's format (食[た]べる), its English
/// `translation`, the addresses of its `audio` and `image`, and `credit`, who made it and its
/// licenses (HTML). Its files go into Anki as `media` with their extension.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Example {
    pub source: String,
    pub sentence: String,
    pub word: Option<Range<usize>>,
    pub furigana: String,
    pub translation: String,
    pub audio: Option<String>,
    pub image: Option<String>,
    pub credit: String,
    pub media: String,
}

pub const TATOEBA: &str = "tatoeba";
pub const IMMERSION_KIT: &str = "immersion-kit";

/// The sources, in the order {example-sentence} tries them by default
pub const SOURCES: [&str; 2] = [TATOEBA, IMMERSION_KIT];

pub fn label(source: &str) -> &'static str {
    if source == TATOEBA { "Tatoeba" } else { "Immersion Kit" }
}

const KEPT_ANSWERS: usize = 20;

/// How long to wait before asking again, in milliseconds, each time a server is busy or doesn't answer
const RETRY_WAITS: [u64; 2] = [1000, 3000];

/// The longest wait a server's Retry-After is followed for, in seconds; Immersion Kit's is 10
const MAX_RETRY_AFTER: i32 = 15;

/// Why a source's examples couldn't be had (Kotlin throws)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The source didn't answer: "Tatoeba didn't answer"
    NoAnswer(&'static str),
    /// Its answer couldn't be read (Kotlin's JSONException and the like)
    BadAnswer(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoAnswer(source) => write!(f, "{source} didn't answer"),
            Error::BadAnswer(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

/// Gets a URL's bytes, None if it fails
pub trait Fetch: Send + Sync {
    fn fetch(&self, url: &str) -> impl Future<Output = Option<Vec<u8>>> + Send;
}

impl<F: Fn(&str) -> Option<Vec<u8>> + Send + Sync> Fetch for F {
    fn fetch(&self, url: &str) -> impl Future<Output = Option<Vec<u8>>> + Send {
        std::future::ready(self(url))
    }
}

/// Kotlin's `httpFetch`: `url`'s bytes, downloaded as `WordAudio.httpFetch` does, but asked again
/// ([retrying]) when the server is busy. Over any [Http](crate::translation::online_translation::Http):
/// reqwest's with `net`, the platform's on Android.
pub struct HttpFetch<H>(pub H);

impl<H: crate::translation::online_translation::Http> Fetch for HttpFetch<H> {
    fn fetch(&self, url: &str) -> impl Future<Output = Option<Vec<u8>>> + Send {
        let url = url.to_string();
        let http = &self.0;
        async move {
            retrying(
                &url,
                move |u: String| async move { crate::audio::word_audio::http_get(http, &u).await },
                |ms| tokio::time::sleep(std::time::Duration::from_millis(ms)),
            )
            .await
        }
    }
}

/// `url`'s bytes from `get`, asked again after a wait ([RETRY_WAITS], or the server's
/// Retry-After up to [MAX_RETRY_AFTER] seconds) if it didn't answer, asked to slow down
/// (429: Immersion Kit allows about ten searches in a row) or had a problem (5xx); not if it
/// said there's no such file. None if it still fails. (Kotlin's interrupted sleep is a dropped future.)
pub async fn retrying<G, GF, S, SF>(url: &str, get: G, sleep: S) -> Option<Vec<u8>>
where
    G: Fn(String) -> GF,
    GF: Future<Output = HttpAnswer>,
    S: Fn(u64) -> SF,
    SF: Future<Output = ()>,
{
    // After each attempt but the last, the wait before the next
    for next_wait in RETRY_WAITS.iter().copied().map(Some).chain([None]) {
        let answer = get(url.to_string()).await;
        if let Some(body) = answer.body {
            return Some(body);
        }
        let busy = answer.code == 0 || answer.code == 408 || answer.code == 429 || (500..=599).contains(&answer.code);
        let next_wait = next_wait.filter(|_| busy)?;
        let wait = answer
            .retry_after
            .filter(|r| (0..=MAX_RETRY_AFTER).contains(r))
            .map_or(next_wait, |r| r as u64 * 1000);
        sleep(wait).await;
    }
    None
}

/// Finds example sentences for a word: Tatoeba's (sentences and recordings people contributed,
/// under CC licenses) and Immersion Kit's (lines from anime, dramas and games, with their audio
/// and a screenshot). Only sentences that have the word ([word_in]): both also send ones with only
/// some of its parts, anywhere. `fetch` gets a URL's bytes, None if it fails ([HttpFetch]: asked
/// again when the server is busy); tests replace it. Tatoeba's come from the sentences on the
/// phone (`corpus`), if it has them, without asking its website, which is only asked for a word
/// they have no example of. The last few answers are kept, so a card needn't ask again for the
/// examples the panel showed (Immersion Kit allows only a few searches in a row).
pub struct ExampleSentences<F> {
    corpus: Box<dyn Fn() -> Option<Arc<ExampleCorpus>> + Send + Sync>,
    fetch: F,
    /// The last [KEPT_ANSWERS] answers, by URL, the last used last
    answers: Mutex<IndexMap<String, String>>,
}

impl<F: Fetch> ExampleSentences<F> {
    /// With the sentences installed on the phone ([example_corpus::installed])
    pub fn new(fetch: F) -> Self {
        Self::with_corpus(fetch, example_corpus::installed)
    }

    pub fn with_corpus(fetch: F, corpus: impl Fn() -> Option<Arc<ExampleCorpus>> + Send + Sync + 'static) -> Self {
        ExampleSentences { corpus: Box::new(corpus), fetch, answers: Mutex::new(IndexMap::new()) }
    }

    /// `source`'s example of `word` (its dictionary form, read `reading`); None if it has none. An error if `source` can't be asked.
    pub async fn find(&self, source: &str, word: &str, reading: Option<&str>) -> Result<Option<Example>, Error> {
        Ok(self.find_all(source, word, 1, reading).await?.into_iter().next())
    }

    /// `source`'s examples of `word` (its dictionary form), the best first, as many as it gives
    /// (Tatoeba: up to 20 of each search); empty if it has none. An error if `source` can't be
    /// asked. A sentence with the word in kana, as its `reading`, is one too.
    ///
    /// Tatoeba's with a recording that may be used come first: its search for sentences with a
    /// recording and an English translation; if that has fewer than `count` such recordings (its
    /// search can't tell those whose license keeps them on Tatoeba), recorded ones without a
    /// translation too; and if there are still fewer than `count` sentences, those without a
    /// recording.
    pub async fn find_all(&self, source: &str, word: &str, count: usize, reading: Option<&str>) -> Result<Vec<Example>, Error> {
        match source {
            TATOEBA => {
                if let Some(corpus) = (self.corpus)() {
                    let best = corpus.best(word, reading, count);
                    if !best.is_empty() {
                        return Ok(best);
                    }
                }
                let mut found: Vec<Example> = Vec::new();
                let add = |found: &mut Vec<Example>, examples: Vec<Example>| {
                    for e in examples {
                        if !found.iter().any(|f| f.media == e.media) {
                            found.push(e);
                        }
                    }
                };
                let recorded = |found: &Vec<Example>| found.iter().filter(|e| e.audio.is_some()).count();
                add(&mut found, tatoeba_examples(&self.ask(TATOEBA, &tatoeba_url(word, true, true)).await?, word, reading)?);
                if recorded(&found) < count {
                    let more = tatoeba_examples(&self.ask(TATOEBA, &tatoeba_url(word, true, false)).await?, word, reading)?;
                    add(&mut found, more.into_iter().filter(|e| e.audio.is_some()).collect());
                }
                if found.len() < count {
                    add(&mut found, tatoeba_examples(&self.ask(TATOEBA, &tatoeba_url(word, false, true)).await?, word, reading)?);
                }
                // Those with a recording first, each search's in its order
                found.sort_by_key(|e| e.audio.is_none());
                Ok(found)
            }
            IMMERSION_KIT => immersion_kit_examples(&self.ask(IMMERSION_KIT, &immersion_kit_url(word)).await?, word, reading),
            _ => Ok(Vec::new()),
        }
    }

    /// An example's audio or image; None if it can't be had
    pub async fn download(&self, url: &str) -> Option<Vec<u8>> {
        self.fetch.fetch(url).await.filter(|b| !b.is_empty())
    }

    async fn ask(&self, source: &str, url: &str) -> Result<String, Error> {
        {
            let mut answers = self.answers.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(answer) = answers.shift_remove(url) {
                answers.insert(url.to_string(), answer.clone());
                return Ok(answer);
            }
        }
        let bytes = self.fetch.fetch(url).await.ok_or(Error::NoAnswer(label(source)))?;
        let answer = String::from_utf8_lossy(&bytes).into_owned();
        let mut answers = self.answers.lock().unwrap_or_else(|e| e.into_inner());
        answers.insert(url.to_string(), answer.clone());
        while answers.len() > KEPT_ANSWERS {
            answers.shift_remove_index(0);
        }
        Ok(answer)
    }
}

/// Tatoeba's search for Japanese sentences with `word` and an English translation, shortest
/// first; `with_audio`: only those with a recording; not `translated`: also those without an
/// English translation (with it where there is one). (Kotlin's default: translated.)
pub fn tatoeba_url(word: &str, with_audio: bool, translated: bool) -> String {
    let query = tatoeba_query(word);
    let mut params: Vec<(&str, &str)> = vec![("lang", "jpn"), ("q", &query)];
    if with_audio {
        params.push(("has_audio", "yes"));
    }
    if translated {
        params.push(("trans:lang", "eng"));
    }
    params.extend([
        ("showtrans:lang", "eng"),
        ("is_unapproved", "no"),
        ("sort", "words"),
        ("limit", "20"),
        ("include", "audios,transcriptions"),
    ]);
    let joined: Vec<String> = params.iter().map(|(k, v)| format!("{k}={}", url_encoder_encode(v))).collect();
    format!("https://api.tatoeba.org/v1/sentences?{}", joined.join("&"))
}

/// The last kana of verbs and い-adjectives, which their forms change
const INFLECTING_ENDS: &str = "うくぐすつぬぶむるい";

static QUERY_OPERATOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[\\!"$'()\-/<@^|~=*]"#).unwrap());

/// `word` as a ManticoreSearch query, its operators escaped. Tatoeba's search finds each of
/// a word's characters anywhere in a sentence or its reading (ずに: 静かに, まずい), so the
/// query is a phrase, the characters together: for a word that inflects, the part its forms
/// share (食べ for 食べる, 勉強 for 勉強する). A kana word that inflects (ある, する) shares
/// too little of its forms for that, so it's asked for as before, its characters anywhere.
pub fn tatoeba_query(word: &str) -> String {
    let chars: Vec<char> = word.chars().collect();
    let stem: String = if chars.len() > 2 && word.ends_with("する") {
        chars[..chars.len() - 2].iter().collect()
    } else if chars.len() > 1 && INFLECTING_ENDS.contains(chars[chars.len() - 1]) {
        chars[..chars.len() - 1].iter().collect()
    } else {
        word.to_string()
    };
    let escape = |text: &str| QUERY_OPERATOR.replace_all(text, |m: &Captures| format!("\\{}", &m[0])).into_owned();
    if stem != word && japanese::is_kana_only(&stem) { escape(word) } else { format!("\"{}\"", escape(&stem)) }
}

/// The example in Tatoeba's answer: of the shortest sentences with `word` ([word_in]), one
/// that has it as it's written, else the shortest; with a recording whose license allows
/// using it outside Tatoeba (others aren't downloadable), if the answer has such sentences at all.
pub fn tatoeba_example(json: &str, word: &str, reading: Option<&str>) -> Result<Option<Example>, Error> {
    Ok(tatoeba_examples(json, word, reading)?.into_iter().next())
}

/// org.json's `JSONObject(json)`: an error if it isn't a JSON object
fn parse_object(json: &str) -> Result<Value, Error> {
    match serde_json::from_str::<Value>(json) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(_) => Err(Error::BadAnswer("A JSONObject text must begin with '{'".to_string())),
        Err(e) => Err(Error::BadAnswer(e.to_string())),
    }
}

/// Kotlin's `JSONArray?.objects()`: the objects of the array `o[key]`, if it's one
fn objects<'a>(o: &'a Value, key: &str) -> Vec<&'a Value> {
    match o.get(key) {
        Some(Value::Array(a)) => a.iter().filter(|v| v.is_object()).collect(),
        _ => Vec::new(),
    }
}

/// A JSON string that's there: not missing, empty or null
fn value(o: &Value, key: &str) -> Option<String> {
    if o.get(key).is_none_or(Value::is_null) {
        return None;
    }
    Some(opt_string(o, key)).filter(|s| !s.is_empty())
}

/// org.json's `getLong`: an error if it isn't a number
fn get_long(o: &Value, key: &str) -> Result<i64, Error> {
    match o.get(key) {
        Some(Value::Number(n)) => Ok(n.as_i64().unwrap_or_else(|| n.as_f64().map_or(0, |f| f as i64))),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(|f| f as i64).map_err(|e| Error::BadAnswer(e.to_string())),
        _ => Err(Error::BadAnswer(format!("JSONObject[\"{key}\"] is not a long."))),
    }
}

/// org.json's `getString`: an error if it isn't a string
fn get_string(o: &Value, key: &str) -> Result<String, Error> {
    match o.get(key) {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(Error::BadAnswer(format!("JSONObject[\"{key}\"] is not a string."))),
    }
}

/// The examples in Tatoeba's answer with `word` ([word_in]), the best first, as
/// [tatoeba_example] picks one: those with a recording that may be used outside Tatoeba
/// first, and of each, those that have `word` as it's written before the others, shortest first.
pub fn tatoeba_examples(json: &str, word: &str, reading: Option<&str>) -> Result<Vec<Example>, Error> {
    let find = word_finder(word, reading);
    let root = parse_object(json)?;
    let sentences: Vec<(&Value, Range<usize>)> = objects(&root, "data")
        .into_iter()
        .filter_map(|s| find(&opt_string(s, "text"), &|_| true).map(|at| (s, at)))
        .collect();
    let (with_audio, without): (Vec<_>, Vec<_>) = sentences.into_iter().partition(|(s, _)| reusable_audio(s).is_some());
    fn best<'a>(list: Vec<(&'a Value, Range<usize>)>, word: &str) -> Vec<(&'a Value, Range<usize>)> {
        let (mut has, rest): (Vec<_>, Vec<_>) = list.into_iter().partition(|(s, _)| opt_string(s, "text").contains(word));
        has.extend(rest);
        has
    }
    best(with_audio, word).into_iter().chain(best(without, word)).map(|(sentence, at)| tatoeba_sentence(sentence, at)).collect()
}

/// `sentence`, one of Tatoeba's, as an example of the word `at` in it
fn tatoeba_sentence(sentence: &Value, at: Range<usize>) -> Result<Example, Error> {
    let text = get_string(sentence, "text")?;
    let id = get_long(sentence, "id")?;
    let translations: Vec<&Value> = objects(sentence, "translations").into_iter().filter(|t| opt_string(t, "lang") == "eng").collect();
    let translation = translations
        .iter()
        .find(|t| crate::org_json::opt_bool(t, "is_direct", false))
        .or(translations.first())
        .map(|t| opt_string(t, "text"))
        .unwrap_or_default();
    let furigana = objects(sentence, "transcriptions").into_iter().find(|t| opt_string(t, "script") == "Hrkt").map(|t| opt_string(t, "text"));
    let audio = reusable_audio(sentence);
    // Who wrote the sentence and who recorded it, under which licenses (CC BY asks to say so)
    let mut credit = format!("<a href=\"https://tatoeba.org/sentences/show/{id}\">Tatoeba #{id}</a>");
    let by: Vec<String> = [value(sentence, "owner"), value(sentence, "license")].into_iter().flatten().collect();
    if !by.is_empty() {
        credit.push_str(&format!(" ({})", html::escape(&by.join(", "))));
    }
    if let Some(a) = audio {
        let by: Vec<String> = [value(a, "author"), value(a, "license")].into_iter().flatten().collect();
        credit.push_str(&format!(" · audio: {}", html::escape(&by.join(", "))));
    }
    let audio_url = match audio {
        Some(a) => Some(format!("https://api.tatoeba.org/v1/audios/{}/file", get_long(a, "id")?)),
        None => None,
    };
    Ok(Example {
        source: TATOEBA.to_string(),
        sentence: text,
        word: Some(at),
        furigana: furigana.map(|f| anki_furigana(&f)).unwrap_or_default(),
        translation,
        audio: audio_url,
        image: None,
        credit,
        media: format!("hiroi_tatoeba_{id}"),
    })
}

/// A recording of `sentence` that may be used outside Tatoeba: one with a license. It's
/// downloaded from /v1/audios/{id}/file, as the API describes it: the download_url its
/// answers have (/v1/audio/…, singular) is not found.
fn reusable_audio(sentence: &Value) -> Option<&Value> {
    objects(sentence, "audios").into_iter().find(|a| value(a, "license").is_some() && opt_long(a, "id") > 0)
}

static ANKI_RUBY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" ?([^ >]+?)\[(.+?)\]").unwrap());

/// Furigana in Anki's format ( 食[た]べる), already HTML, as ruby, as Anki's {{furigana:}}
/// filter makes it: each run of characters before a space or tag with its reading
pub fn ruby_html(anki: &str) -> String {
    ANKI_RUBY.replace_all(anki, "<ruby><rb>${1}</rb><rt>${2}</rt></ruby>").into_owned()
}

/// A run of characters with its furigana in Anki's format ( 食[た]べる)
static RUBY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" ?([^ \[\]]+?)\[([^\]]+)\]").unwrap());

/// `example`'s furigana as ruby ([ruby_html]) with the word in bold, if its furigana are
/// those of its sentence; else the sentence with the word in bold. Not yet HTML.
pub fn sentence_html(example: &Example) -> String {
    let word = example.word.clone();
    let furigana = &example.furigana;
    let sentence: Vec<char> = example.sentence.chars().collect();
    let sub = |r: Range<usize>| sentence[r].iter().collect::<String>();
    if !furigana.is_empty() {
        // The furigana's text, each run of characters with its reading or none
        let mut parts: Vec<(&str, Option<&str>)> = Vec::new();
        let mut at = 0;
        for m in RUBY.captures_iter(furigana) {
            let whole = m.get(0).unwrap();
            if whole.start() > at {
                parts.push((&furigana[at..whole.start()], None));
            }
            parts.push((m.get(1).unwrap().as_str(), Some(m.get(2).unwrap().as_str())));
            at = whole.end();
        }
        if at < furigana.len() {
            parts.push((&furigana[at..], None));
        }
        if parts.iter().map(|p| p.0).collect::<String>() == example.sentence {
            let mut out = String::new();
            let mut position = 0;
            let mut bold = false;
            for (text, reading) in parts {
                let end = position + text.chars().count();
                // A run with furigana is bold as a whole; one without, by its characters
                let pieces: Vec<Range<usize>> = match (&word, reading) {
                    (Some(w), None) => vec![
                        position..end.min(w.start.max(position)),
                        w.start.max(position)..w.end.min(end),
                        w.end.max(position).min(end)..end,
                    ],
                    _ => std::iter::once(position..end).collect(),
                };
                for piece in pieces {
                    if piece.is_empty() {
                        continue;
                    }
                    let in_word = word.as_ref().is_some_and(|w| piece.start < w.end && piece.end > w.start);
                    if in_word != bold {
                        out.push_str(if in_word { "<b>" } else { "</b>" });
                        bold = in_word;
                    }
                    let piece_text = sub(piece);
                    match reading {
                        None => out.push_str(&html::escape(&piece_text)),
                        Some(reading) => {
                            out.push_str(&format!("<ruby><rb>{}</rb><rt>{}</rt></ruby>", html::escape(&piece_text), html::escape(reading)))
                        }
                    }
                }
                position = end;
            }
            if bold {
                out.push_str("</b>");
            }
            return out;
        }
    }
    let Some(word) = word else { return html::escape(&example.sentence) };
    format!(
        "{}<b>{}</b>{}",
        html::escape(&sub(0..word.start)),
        html::escape(&sub(word.clone())),
        html::escape(&sub(word.end..sentence.len()))
    )
}

static TATOEBA_RUBY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^|\]]+)((?:\|[^|\]]*)+)\]").unwrap());

/// Tatoeba's furigana ([食|た]べる, [日本|に|ほん]) in Anki's format ( 食[た]べる,  日本[にほん])
pub fn anki_furigana(tatoeba: &str) -> String {
    TATOEBA_RUBY
        .replace_all(tatoeba, |m: &Captures| format!(" {}[{}]", &m[1], m[2].replace('|', "")))
        .trim_start()
        .to_string()
}

/// Immersion Kit's search for `word`, with its media as addresses (show_url_in_media; it
/// ignores showUrlInMedia, as it was called, and sends only the files' names), without
/// counting its examples by show; its examples come shortest first.
pub fn immersion_kit_url(word: &str) -> String {
    format!("https://apiv2.immersionkit.com/search?q={}&show_url_in_media=true&is_get_count=false", url_encoder_encode(word))
}

/// The example in Immersion Kit's answer: the shortest with a recording and `word` in it ([word_in])
pub fn immersion_kit_example(json: &str, word: &str, reading: Option<&str>) -> Result<Option<Example>, Error> {
    Ok(immersion_kit_examples(json, word, reading)?.into_iter().next())
}

/// The examples in Immersion Kit's answer with a recording and `word` in them ([word_in]),
/// shortest first. Immersion Kit finds each of the word's words on its own (ずに: ず, which
/// it takes for ぬ, and に), anywhere in the sentence: those are left out. So is the word
/// inside another of the sentence's words, as Immersion Kit splits it (ずに in あず|にゃん).
pub fn immersion_kit_examples(json: &str, word: &str, reading: Option<&str>) -> Result<Vec<Example>, Error> {
    let find = word_finder(word, reading);
    let root = parse_object(json)?;
    let mut out = Vec::new();
    for e in objects(&root, "examples").into_iter().filter(|e| value(e, "sound").is_some()) {
        let text = opt_string(e, "sentence");
        let bounds = word_bounds(e, &text);
        let fits = |r: &Range<usize>| bounds.as_ref().is_none_or(|b| b.contains(&r.start) && b.contains(&r.end));
        if let Some(at) = find(&text, &fits) {
            out.push(immersion_kit_sentence(e, at)?);
        }
    }
    Ok(out)
}

/// Where the sentence's words (word_list) start and end; None if they aren't the sentence
fn word_bounds(example: &Value, text: &str) -> Option<std::collections::HashSet<usize>> {
    let Some(Value::Array(a)) = example.get("word_list") else { return None };
    let words: Vec<String> = a
        .iter()
        .map(|v| match v {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .collect();
    if words.concat() != text {
        return None;
    }
    let mut at = 0;
    let mut bounds = std::collections::HashSet::from([0]);
    for w in &words {
        at += w.chars().count();
        bounds.insert(at);
    }
    Some(bounds)
}

/// Java's `URI(url).rawPath`; None where `URI` throws (characters a URI can't have)
fn raw_path(url: &str) -> Option<String> {
    if url.chars().any(|c| c.is_control() || " \"<>\\^`{|}".contains(c)) {
        return None;
    }
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = match rest.find('/') {
        Some(i) => &rest[i..],
        None => "",
    };
    let end = path.find(['?', '#']).unwrap_or(path.len());
    Some(path[..end].to_string())
}

/// Kotlin's `decode`: a path's part, + kept as it is
fn decode(text: &str) -> Result<String, Error> {
    url_decode(&text.replace('+', "%2B")).ok_or_else(|| Error::BadAnswer(format!("URLDecoder: Illegal hex characters in escape (%) pattern: {text}")))
}

static NOT_MEDIA_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new("[^A-Za-z0-9_-]").unwrap());

/// `example`, one of Immersion Kit's, as an example of the word that's at `word` in it. The
/// show's name comes from where its files are (…/media/anime/My%20Neighbor%20Totoro/media/…),
/// else from its title (my_neighbor_totoro) and its category from its id (anime_…). Its
/// audio and image only if they're addresses: a file's name alone can't be downloaded.
fn immersion_kit_sentence(example: &Value, word: Range<usize>) -> Result<Example, Error> {
    let text = get_string(example, "sentence")?;
    let sound = address(value(example, "sound"));
    let path: Vec<String> = sound
        .as_deref()
        .and_then(raw_path)
        .map(|p| p.split('/').map(str::to_string).collect())
        .unwrap_or_default();
    // media/{category}/{show}/media/{file}
    let at = path.iter().position(|p| p == "media").filter(|&i| path.get(i + 3).is_some_and(|p| p == "media"));
    let id = opt_string(example, "id");
    let category = match at {
        Some(i) => Some(decode(&path[i + 1])?),
        None => id.split_once('_').map(|(c, _)| c.to_string()).filter(|c| !c.is_empty()),
    };
    let show = match at {
        Some(i) => decode(&path[i + 2])?,
        None => opt_string(example, "title")
            .split('_')
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string(),
    };
    let credit = format!(
        "Immersion Kit · {}{}",
        html::escape(&show),
        category.map(|c| format!(" ({})", html::escape(&c))).unwrap_or_default()
    );
    Ok(Example {
        source: IMMERSION_KIT.to_string(),
        sentence: text,
        word: Some(word),
        furigana: opt_string(example, "sentence_with_furigana"),
        translation: opt_string(example, "translation"),
        audio: sound,
        image: address(value(example, "image")),
        credit,
        media: format!("hiroi_immersionkit_{}", NOT_MEDIA_NAME.replace_all(&id, "_")),
    })
}

/// `url` if it's an address that can be downloaded
fn address(url: Option<String>) -> Option<String> {
    url.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

/// Where `word` is in `text` first: as it's written, inflected (食べた for 食べる) or in the
/// other kana; or as its `reading` (ある for 有る), if that's more than one kana. None if
/// it isn't, as in a sentence with only some of the word's characters (ずに: 静かに).
pub fn word_in(text: &str, word: &str, reading: Option<&str>) -> Option<Range<usize>> {
    word_finder(word, reading)(text, &|_| true)
}

/// [word_in] for `word` and `reading`, for many sentences: the first place that `fits`
fn word_finder(word: &str, reading: Option<&str>) -> impl Fn(&str, &dyn Fn(&Range<usize>) -> bool) -> Option<Range<usize>> {
    let matcher = (!word.is_empty()).then(|| {
        let mut words = vec![word.to_string()];
        if let Some(r) = reading.filter(|r| r.chars().count() > 1 && *r != word) {
            words.push(r.to_string());
        }
        WordMatcher::with_options(words.into_iter().map(|w| (w, ())), Options { kana_min_len: 1, ..Options::default() })
    });
    move |text: &str, fits: &dyn Fn(&Range<usize>) -> bool| {
        let matcher = matcher.as_ref()?;
        let chars: Vec<char> = text.chars().collect();
        (0..chars.len()).find_map(|i| matcher.match_at_chars(&chars, i).map(|m| m.start..m.end).filter(|r| fits(r)))
    }
}

#[cfg(test)]
#[path = "example_sentences_tests.rs"]
mod tests;
