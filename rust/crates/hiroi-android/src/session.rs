//! Core's LookupSession for the app's results (DictionaryLookup.kt): the session's host over a
//! [Bridge] to Kotlin ([Host]), what the session's callbacks tell Kotlin, and the JNI entry
//! points. A session is kept in [SESSIONS] under the handle Kotlin holds.
//!
//! What runs on the main thread goes to Kotlin's (`onMain`: Activity.runOnUiThread, which runs it
//! at once when called there) and comes back through `HiroiNative.runMain`; what waits for the
//! user (a choice, a text, a card's dialog) comes back through `HiroiNative.answer`. Both are
//! kept in [WAITING] until then.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use hiroi_core::anki::card_creator::{BoxFuture, Examples, Screenshots};
use hiroi_core::anki::card_edits::{CardEditing, CardEdits};
use hiroi_core::anki::note_type_styles::NoteTypeStyles;
use hiroi_core::audio::audio_settings::AudioSettings;
use hiroi_core::audio::local_audio::LocalAudioStore;
use hiroi_core::audio::word_audio::AudioSource;
use hiroi_core::dictionary::dictionary_db::DictionaryDb;
use hiroi_core::dictionary::dictionary_settings::DictionarySettings;
use hiroi_core::dictionary::translator::Wildcard;
use hiroi_core::lookup_session::{
    AnkiAsk, Cards, Found, LookUp, Lookup, LookupHost, LookupSession, LookupText, MainAction, SessionParts, TextArg,
};
use hiroi_core::marks::known_words_file::KnownWordsFile;
use hiroi_core::result_brief::{self, ResultBrief};
use hiroi_core::results_html::{Colors, WordRule};
use hiroi_core::settings::key_value_store::KeyValueStore;
use hiroi_core::stats::lookup_history::LookupHistory;
use hiroi_core::stats::word_comments::WordComments;
use hiroi_core::text_index::Utf16Indices;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jlong};
use jni::{Env, EnvUnowned};
use serde_json::{Value, json};

use crate::adapters::{BridgeHttp, Store};
use crate::bridge::{Bridge, KotlinBridge, ask};
use crate::cards::KotlinAnki;
use crate::marks::MarkStores;
use crate::outcome::{found_json, message_json, occurrence_based, page_markup, segments_json, string_set};
use crate::{Error, Thrown};

/// How many results Kotlin can hand back by their handles: the last ones found. Kotlin holds three
/// at most (the overlay's results shown, the word in short's and its card button's; the search
/// page the last), and each can be big (every entry of a dictionary like Jitendex for the word), so
/// a few more than those and no more.
const FOUND_KEPT: usize = 8;

/// What waits for Kotlin to come back
enum Waiting {
    /// Runs on the main thread, or is dropped if the window is gone
    Main(MainAction),
    /// Runs on the main thread, or `gone` if the window is closing or gone
    MainOr(MainAction, MainAction),
    /// Text-to-speech failed (only then does Kotlin come back); of a session
    Failure(i64, MainAction),
    /// The index of the item chosen; of a session
    Chosen(i64, Box<dyn FnOnce(usize) + Send>),
    /// The text written; of a session
    Written(i64, Box<dyn FnOnce(String) + Send>),
    /// What a card's dialog chose; of a session, with what the dialog asks while it's open
    Edited(i64, Box<dyn FnOnce(CardEdits) + Send>, Arc<CardEditing>),
}

impl Waiting {
    fn session(&self) -> Option<i64> {
        match self {
            Waiting::Main(_) | Waiting::MainOr(..) => None,
            Waiting::Failure(s, _) | Waiting::Chosen(s, _) | Waiting::Written(s, _) | Waiting::Edited(s, ..) => Some(*s),
        }
    }
}

static WAITING: LazyLock<Mutex<HashMap<i64, Waiting>>> = LazyLock::new(Mutex::default);
static NEXT: AtomicI64 = AtomicI64::new(1);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn wait(waiting: Waiting) -> i64 {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&WAITING).insert(id, waiting);
    id
}

fn take(id: i64) -> Option<Waiting> {
    lock(&WAITING).remove(&id)
}

/// Kotlin came back to the main thread with `id`: `run` false if the window is gone (or, for
/// on_main_or, closing)
pub(crate) fn run_main(id: i64, run: bool) {
    match take(id) {
        Some(Waiting::Main(action)) if run => action(),
        Some(Waiting::MainOr(action, gone)) => {
            if run {
                action()
            } else {
                gone()
            }
        }
        Some(Waiting::Failure(_, action)) => action(),
        _ => {}
    }
}

/// Kotlin's answer to what waited for the user (None: cancelled)
pub(crate) fn answer(id: i64, value: Option<String>) {
    let (Some(waiting), Some(value)) = (take(id), value) else { return };
    match waiting {
        Waiting::Chosen(_, chosen) => {
            if let Ok(i) = value.parse() {
                chosen(i)
            }
        }
        Waiting::Written(_, written) => written(value),
        Waiting::Edited(_, edited, _) => {
            if let Ok(v) = serde_json::from_str::<Value>(&value) {
                edited(crate::cards::card_edits(&v))
            }
        }
        _ => {}
    }
}

/// What a session needs of the app (crate::app's, or a test's)
pub(crate) struct Parts {
    pub db: Arc<DictionaryDb>,
    pub history: Option<Arc<LookupHistory>>,
    pub comments: Option<Arc<WordComments>>,
    pub examples: Arc<dyn Examples>,
    pub http: BridgeHttp,
    pub local_audio: Option<Arc<dyn LocalAudioStore>>,
    pub styles: Arc<NoteTypeStyles>,
    /// The profile's words from Anki (crate::marks), for the results' rules of words and kanji
    pub marks: Option<Arc<KnownWordsFile>>,
}

/// The stores a session's settings are read from (the profile in use's, when it was made)
pub(crate) struct Stores {
    pub settings: Arc<dyn KeyValueStore>,
    pub anki: Arc<dyn KeyValueStore>,
    pub audio: Arc<dyn KeyValueStore>,
    pub marks: Arc<dyn KeyValueStore>,
}

pub(crate) struct Session {
    pub session: LookupSession,
    delivery: Delivery,
    /// Its host's, which tells what it left waiting
    host: i64,
}

/// What makes the session's results into what Kotlin is told, keeping each result found for
/// [FOUND_KEPT] lookups by its handle
#[derive(Clone)]
struct Delivery {
    found: Arc<Mutex<VecDeque<(i64, Arc<Found>)>>>,
    db: Arc<DictionaryDb>,
    settings: Arc<dyn KeyValueStore>,
    briefs: bool,
}

impl Delivery {
    fn json(&self, lookup: &Lookup) -> Value {
        match lookup {
            Lookup::Message(text) => message_json(text),
            Lookup::Found(found) => {
                let handle = NEXT.fetch_add(1, Ordering::Relaxed);
                {
                    let mut kept = lock(&self.found);
                    kept.push_back((handle, found.clone()));
                    while kept.len() > FOUND_KEPT {
                        kept.pop_front();
                    }
                }
                let brief = self.briefs.then(|| self.brief(found)).flatten();
                found_json(handle, found, brief.as_ref())
            }
        }
    }

    /// The word in short, as the overlay's sheet shows it
    fn brief(&self, found: &Found) -> Option<ResultBrief> {
        let languages = result_brief::languages(&self.db, &DictionarySettings::new(&*self.settings));
        ResultBrief::of(&found.result, &occurrence_based(&self.db.enabled_dictionaries()), &languages)
    }

    fn found(&self, handle: i64) -> Option<Arc<Found>> {
        lock(&self.found).iter().find(|(h, _)| *h == handle).map(|(_, f)| f.clone())
    }
}

impl Session {
    pub(crate) fn new(kotlin: Arc<dyn Bridge>, stores: Stores, parts: Parts, colors: Colors, briefs: bool) -> Session {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let host = Arc::new(Host {
            id,
            anki_backend: KotlinAnki(kotlin.clone()),
            kotlin,
            anki: stores.anki.clone(),
            audio: stores.audio.clone(),
            db: parts.db.clone(),
            settings: stores.settings.clone(),
            http: parts.http.clone(),
            local_audio: parts.local_audio.clone(),
            styles: parts.styles.clone(),
            marks: parts.marks.clone().map(|file| {
                (
                    file,
                    MarkStores {
                        marks: stores.marks.clone(),
                        anki: stores.anki.clone(),
                    },
                )
            }),
        });
        let local = parts.local_audio.clone();
        let word_audio = AudioSettings::new(&*stores.audio).word_audio(parts.http.clone(), move || local.clone());
        let delivery = Delivery {
            found: Arc::default(),
            db: parts.db.clone(),
            settings: stores.settings.clone(),
            briefs,
        };
        let session_parts = SessionParts {
            history: parts.history,
            comments: parts.comments,
            example_sentences: parts.examples,
            zone: crate::zone(),
            ..SessionParts::new(
                host,
                parts.db,
                stores.settings,
                stores.anki,
                stores.audio,
                Arc::new(word_audio),
                colors,
            )
        };
        Session {
            session: LookupSession::new(session_parts, crate::runtime().handle().clone()),
            delivery,
            host: id,
        }
    }

    /// Starts what `kind` asks with `args` (JSON); `callback` is told what comes of it, on the
    /// main thread: "lookup" (a [found_json] or [message_json]), "segments" ([segments_json]),
    /// "words" (`[[word, reading]…]`), "examples" (`{words: [[word, reading, meaning]…], next}`, next the
    /// number to ask for more from, null after the last) or "brief" (kanjiBrief's: `{meanings, on,
    /// kun}`). Positions are UTF-16 units of the text.
    pub(crate) fn ask(&self, kind: &str, args: &Value, callback: Arc<dyn Bridge>) -> Result<(), Error> {
        let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let delivery = self.delivery.clone();
        let on_lookup = {
            let callback = callback.clone();
            move |lookup: Lookup| {
                ask(&*callback, "lookup", &delivery.json(&lookup).to_string());
            }
        };
        let session = &self.session;
        match kind {
            "lookUp" => {
                let t = text("text");
                let at = Utf16Indices::new(&t);
                let offset = at.to_char(args["offset"].as_u64().unwrap_or(0) as usize);
                let options = LookUp {
                    screen: args.get("screen").and_then(Value::as_u64),
                    page: args.get("page").map(|p| page_markup(&t, p)).unwrap_or_default(),
                    until: args.get("until").and_then(Value::as_u64).map(|u| at.to_char(u as usize)),
                };
                session.look_up(&t, offset, options, on_lookup);
            }
            "lookUpCompleting" => {
                let t = text("text");
                let offset = Utf16Indices::new(&t).to_char(args["offset"].as_u64().unwrap_or(0) as usize);
                session.look_up_completing(&t, offset, on_lookup);
            }
            "lookUpWord" => session.look_up_word(&text("expression"), &text("reading"), on_lookup),
            "lookUpWildcard" => {
                let wildcard = Wildcard::with_question_marks(text("query"), args["questionMarks"].as_bool().unwrap_or(true));
                session.look_up_wildcard(wildcard, on_lookup);
            }
            "lookUpLatin" => {
                let kana = args.get("kana").and_then(Value::as_str);
                session.look_up_latin(&text("query"), kana, args["correctRomaji"].as_bool().unwrap_or(true), on_lookup);
            }
            "lookUpKanji" => session.look_up_kanji(&text("character"), on_lookup),
            "parse" => session.parse(&text("text"), move |lines| {
                ask(&*callback, "segments", &segments_json(&lines).to_string());
            }),
            "wordsWith" => session.words_with(&text("kanji"), args["limit"].as_u64().unwrap_or(0) as usize, move |words| {
                ask(&*callback, "words", &json!(words).to_string());
            }),
            "exampleWords" => {
                let number = |key: &str| args[key].as_u64().unwrap_or(0) as usize;
                session.example_words(&text("kanji"), number("from"), number("limit"), move |words, next| {
                    let words: Vec<_> = words.iter().map(|w| json!([w.word, w.reading, w.means, w.read])).collect();
                    ask(&*callback, "examples", &json!({"words": words, "next": next}).to_string());
                })
            }
            "kanjiBrief" => session.kanji_brief(&text("character"), move |b| {
                ask(&*callback, "brief", &json!({"meanings": b.meanings, "on": b.on, "kun": b.kun}).to_string());
            }),
            _ => return Err(Error::Failed(format!("no such request: {kind}"))),
        }
        Ok(())
    }

    /// Does what `kind` says at once, with `args` (text, or JSON); its answer, if it has one
    pub(crate) fn run(&self, kind: &str, args: &str) -> Result<Option<String>, Error> {
        let session = &self.session;
        let found = || {
            args.parse::<i64>()
                .ok()
                .and_then(|h| self.delivery.found(h))
                .ok_or_else(|| Error::Failed(format!("no results {args}")))
        };
        Ok(match kind {
            "shell" => Some(session.html().shell()),
            "show" => {
                session.show(&found()?);
                None
            }
            "count" => {
                let v: Value = serde_json::from_str(args).unwrap_or_default();
                let found = v["found"].as_i64().and_then(|h| self.delivery.found(h));
                if let (Some(found), Some(screen)) = (found, v["screen"].as_u64()) {
                    session.count_looked_up(&found, screen);
                }
                None
            }
            "handle" => {
                session.handle(args);
                None
            }
            "back" => Some(session.back().to_string()),
            // The sentence around a word of a text, as cards cut it out: `{text, start, end}`, its start and end (UTF-16)
            "sentence" => {
                let v: Value = serde_json::from_str(args).unwrap_or_default();
                let text = v["text"].as_str().unwrap_or_default();
                let at = Utf16Indices::new(text);
                let word = at.range_to_char(v["start"].as_u64().unwrap_or(0) as usize..v["end"].as_u64().unwrap_or(0) as usize);
                let parsing = DictionarySettings::new(&*self.delivery.settings).sentence_parsing();
                let (start, end) = hiroi_core::anki::yomitan_note_data::sentence(text, word.start, word.end, &parsing);
                Some(json!([at.to_utf16(start), at.to_utf16(end)]).to_string())
            }
            "cancel" => {
                session.cancel();
                None
            }
            "selectTab" => {
                session.select_tab(args);
                None
            }
            "scope" => Some(json!(session.scope().map(|s| s.into_iter().collect::<Vec<_>>())).to_string()),
            "setScope" => {
                session.set_scope(serde_json::from_str::<Value>(args).ok().as_ref().and_then(string_set));
                None
            }
            _ => return Err(Error::Failed(format!("no such call: {kind}"))),
        })
    }

    /// Tells `listener` (or no one, for None) of what `kind` is: "tileSearch" (`[expression,
    /// reading]`: a tile tapped), "practise" (`[kanji]`: a kanji card's practise pencil tapped, which
    /// only shows with a listener), "tabs" (`{tabs: [[name, count]…], selected}`), "card"
    /// (`[index, label, enabled, kind, inAnki]`) or "audio" (`[index, state]`), on the main thread
    pub(crate) fn listen(&self, kind: &str, listener: Option<Arc<dyn Bridge>>) -> Result<(), Error> {
        let session = &self.session;
        match kind {
            "tileSearch" => session.set_on_tile_search(listener.map(|l| {
                move |expression: &str, reading: &str| {
                    ask(&*l, "tileSearch", &json!([expression, reading]).to_string());
                }
            })),
            "practise" => session.set_on_practise(listener.map(|l| {
                move |character: &str| {
                    ask(&*l, "practise", &json!([character]).to_string());
                }
            })),
            "tabs" => session.set_on_tabs(listener.map(|l| {
                move |tabs: &[(String, i32)], selected: &str| {
                    ask(&*l, "tabs", &json!({ "tabs": tabs, "selected": selected }).to_string());
                }
            })),
            "card" => session.set_on_card(listener.map(|l| {
                move |index: usize, label: &str, enabled: bool, kind: &str, in_anki: bool| {
                    ask(&*l, "card", &json!([index, label, enabled, kind, in_anki]).to_string());
                }
            })),
            "audio" => session.set_on_audio(listener.map(|l| {
                move |index: usize, state: &str| {
                    ask(&*l, "audio", &json!([index, state]).to_string());
                }
            })),
            _ => return Err(Error::Failed(format!("no such listener: {kind}"))),
        }
        Ok(())
    }

    /// Stops it (core's LookupSession::close) and drops what its dialogs left waiting
    pub(crate) fn close(&self) {
        self.session.close();
        lock(&WAITING).retain(|_, w| w.session() != Some(self.host));
    }
}

/// The session's host: Kotlin's DictionaryLookup.Host, through its bridge. Methods are Kotlin's
/// names; arguments and answers are text, or JSON where there are several.
pub(crate) struct Host {
    id: i64,
    pub kotlin: Arc<dyn Bridge>,
    /// The settings' stores, for cards
    pub anki: Arc<dyn KeyValueStore>,
    pub audio: Arc<dyn KeyValueStore>,
    pub settings: Arc<dyn KeyValueStore>,
    pub db: Arc<DictionaryDb>,
    pub http: BridgeHttp,
    pub local_audio: Option<Arc<dyn LocalAudioStore>>,
    pub anki_backend: KotlinAnki,
    pub styles: Arc<NoteTypeStyles>,
    /// The profile's words from Anki and the stores of their settings
    marks: Option<(Arc<KnownWordsFile>, MarkStores)>,
}

impl Host {
    fn text_of(&self, method: &str) -> String {
        ask(&*self.kotlin, method, "").unwrap_or_default()
    }
}

impl LookupHost for Host {
    fn on_main(&self, action: MainAction) {
        let id = wait(Waiting::Main(action));
        if self.kotlin.call("onMain", &id.to_string()).is_err() {
            take(id);
        }
    }

    fn on_main_or(&self, action: MainAction, gone: MainAction) {
        let id = wait(Waiting::MainOr(action, gone));
        if self.kotlin.call("onMainOr", &id.to_string()).is_err() {
            run_main(id, false);
        }
    }

    fn run_script(&self, script: &str) {
        ask(&*self.kotlin, "runScript", script);
    }

    fn text(&self, text: LookupText, args: &[TextArg]) -> String {
        let args: Vec<Value> = args
            .iter()
            .map(|a| match a {
                TextArg::Text(t) => json!(t),
                TextArg::Number(n) => json!(n),
            })
            .collect();
        ask(&*self.kotlin, "text", &json!({ "name": text.name(), "args": args }).to_string()).unwrap_or_else(|| text.name().to_string())
    }

    fn toast(&self, text: &str) {
        ask(&*self.kotlin, "toast", text);
    }

    fn message(&self, text: &str) {
        ask(&*self.kotlin, "message", text);
    }

    fn notice(&self, text: &str) {
        ask(&*self.kotlin, "notice", text);
    }

    fn log(&self, message: &str, error: Option<&str>) {
        ask(&*self.kotlin, "log", &json!({ "message": message, "error": error }).to_string());
    }

    fn document_title(&self) -> String {
        self.text_of("documentTitle")
    }

    fn selection(&self) -> String {
        self.text_of("selection")
    }

    fn page_url(&self) -> String {
        self.text_of("pageUrl")
    }

    fn playback_time(&self) -> String {
        self.text_of("playbackTime")
    }

    fn hiroi_version(&self) -> String {
        self.text_of("hiroiVersion")
    }

    fn screenshots(&self) -> Screenshots {
        crate::cards::screenshots(&self.kotlin)
    }

    /// Kotlin's Translations (the translation settings' services), which wait on the network: on a blocking thread
    fn translate(&self, sentence: String) -> BoxFuture<'static, Result<String, String>> {
        let kotlin = self.kotlin.clone();
        Box::pin(async move {
            let answer = crate::runtime()
                .spawn_blocking(move || kotlin.call("translate", &sentence))
                .await
                .map_err(|e| e.to_string())??
                .ok_or_else(|| "no translation".to_string())?;
            let v: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
            match v["text"].as_str() {
                Some(text) => Ok(text.to_string()),
                None => Err(v["error"].as_str().unwrap_or("no translation").to_string()),
            }
        })
    }

    fn card_creator(&self, clipboard: Option<String>) -> io::Result<Box<dyn Cards + '_>> {
        crate::cards::card_creator(self, clipboard)
    }

    fn anki_client(&self) -> io::Result<Box<dyn AnkiAsk + '_>> {
        crate::cards::anki_client(self)
    }

    fn clipboard_text(&self) -> Option<String> {
        ask(&*self.kotlin, "clipboardText", "")
    }

    fn browse_in_local_anki(&self, query: &str, note: i64) -> bool {
        ask(
            &*self.kotlin,
            "browseInLocalAnki",
            &json!({ "query": query, "note": note }).to_string(),
        )
        .as_deref()
            == Some("true")
    }

    fn deck_words(&self, kanji: &str) -> Vec<(String, i32)> {
        let Some((file, stores)) = &self.marks else { return Vec::new() };
        crate::marks::deck_words(file, &stores.settings(), kanji)
    }

    fn kanji_rule(&self, kanji: &str) -> Option<(String, i32)> {
        let (file, stores) = self.marks.as_ref()?;
        crate::marks::kanji_rule(file, &stores.settings(), kanji)
    }

    fn word_rule(&self, word: &str) -> Option<WordRule> {
        let (file, stores) = self.marks.as_ref()?;
        crate::marks::word_rule(file, &stores.settings(), word)
    }

    fn play(&self, audio: Vec<u8>, volume: i32) {
        if let Err(e) = self.kotlin.send("play", &volume.to_string(), &audio) {
            crate::log(&format!("play failed: {e}"));
        }
    }

    fn speak(&self, text: &str, volume: i32, on_failure: MainAction) {
        // Kotlin comes back only if speaking fails, and only the last speech can still fail
        lock(&WAITING).retain(|_, w| !matches!(w, Waiting::Failure(session, _) if *session == self.id));
        let id = wait(Waiting::Failure(self.id, on_failure));
        ask(
            &*self.kotlin,
            "speak",
            &json!({ "text": text, "volume": volume, "failure": id }).to_string(),
        );
    }

    fn play_fallback(&self, sound: &str, volume: i32) {
        ask(
            &*self.kotlin,
            "playFallback",
            &json!({ "sound": sound, "volume": volume }).to_string(),
        );
    }

    fn audio_source_label(&self, source: &AudioSource) -> String {
        ask(
            &*self.kotlin,
            "audioSourceLabel",
            &json!({ "type": source.type_, "url": source.url }).to_string(),
        )
        .unwrap_or_else(|| source.type_.clone())
    }

    fn choose(&self, title: &str, items: Vec<String>, on_chosen: Box<dyn FnOnce(usize) + Send>) {
        let id = wait(Waiting::Chosen(self.id, on_chosen));
        ask(
            &*self.kotlin,
            "choose",
            &json!({ "title": title, "items": items, "id": id }).to_string(),
        );
    }

    fn edit_text(&self, title: &str, text: &str, hint: &str, on_done: Box<dyn FnOnce(String) + Send>) {
        let id = wait(Waiting::Written(self.id, on_done));
        ask(
            &*self.kotlin,
            "editText",
            &json!({ "title": title, "text": text, "hint": hint, "id": id }).to_string(),
        );
    }

    /// The dialog asks for a translation, the decks and the word's notes through
    /// `HiroiNative.editingAsk` ([editing_ask]) while it's open
    fn edit_card(&self, editing: CardEditing, on_done: Box<dyn FnOnce(CardEdits) + Send>) {
        let json = crate::cards::card_editing_json(&editing);
        let id = wait(Waiting::Edited(self.id, on_done, Arc::new(editing)));
        ask(&*self.kotlin, "editCard", &json!({ "editing": json, "id": id }).to_string());
    }
}

/// What the card's dialog `id` asks while it's open (`kind`: "translate" `arg`, "decks" or
/// "notes"); `callback` is told "done" with `{value}` or `{error}`, on the main thread
pub(crate) fn editing_ask(id: i64, kind: &str, arg: String, callback: Arc<dyn Bridge>) -> Result<(), Error> {
    let editing = match lock(&WAITING).get(&id) {
        Some(Waiting::Edited(_, _, editing)) => editing.clone(),
        _ => return Err(Error::Failed(format!("no card dialog {id}"))),
    };
    let done = move |answer: Result<Value, String>| {
        let v = match answer {
            Ok(value) => json!({ "value": value }),
            Err(error) => json!({ "error": error }),
        };
        ask(&*callback, "done", &v.to_string());
    };
    match kind {
        "translate" => (editing.translate)(arg, Box::new(move |r| done(r.map(Value::String)))),
        "decks" => (editing.decks)(Box::new(move |r| done(r.map(|decks| json!(decks))))),
        "notes" => (editing.notes)(Box::new(move |r| {
            done(r.map(|notes| Value::Array(notes.iter().map(crate::cards::word_note_json).collect())))
        })),
        _ => return Err(Error::Failed(format!("no such question: {kind}"))),
    }
    Ok(())
}

// ---- JNI ---------------------------------------------------------------------------------------

/// The sessions, by the handles Kotlin holds (never 0)
static SESSIONS: LazyLock<Mutex<HashMap<i64, Arc<Session>>>> = LazyLock::new(Mutex::default);

/// Session `id` (cloned out, so no lock is held while it calls Kotlin, which may call back)
fn session(id: jlong) -> Result<Arc<Session>, Error> {
    lock(&SESSIONS)
        .get(&id)
        .cloned()
        .ok_or_else(|| Error::Failed(format!("no session {id}")))
}

fn bridge(env: &Env, object: &JObject) -> Result<Arc<dyn Bridge>, Error> {
    let bridge: Arc<dyn Bridge> = KotlinBridge::new(env, object)?.ok_or_else(|| Error::Failed("no bridge".into()))?;
    Ok(bridge)
}

/// `HiroiNative.sessionOpen(host, settings, anki, audio, marks, profile, colors, briefs)`: a session
/// whose host is `host` (DictionaryLookup's), its settings read from the four stores
/// (`StoreBridge`s), the words from Anki profile `profile`'s,
/// `colors` the theme's (JSON: text, secondary, accent, background), `briefs` whether a result
/// found comes with the word in short; its handle
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_sessionOpen<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    host: JObject<'local>,
    settings: JObject<'local>,
    anki: JObject<'local>,
    audio: JObject<'local>,
    marks: JObject<'local>,
    profile: jni::sys::jint,
    colors: JString<'local>,
    briefs: jboolean,
) -> jlong {
    env.with_env(|env| -> Result<jlong, Error> {
        let app = crate::app::app()?;
        let colors: Value = serde_json::from_str(&colors.try_to_string(env)?).unwrap_or_default();
        let color = |i: usize| colors.get(i).and_then(Value::as_str).unwrap_or_default().to_string();
        let stores = Stores {
            settings: Arc::new(Store(bridge(env, &settings)?)),
            anki: Arc::new(Store(bridge(env, &anki)?)),
            audio: Arc::new(Store(bridge(env, &audio)?)),
            marks: Arc::new(Store(bridge(env, &marks)?)),
        };
        let parts = Parts {
            db: app.db.clone(),
            history: Some(app.history.clone()),
            comments: Some(app.comments.clone()),
            examples: app.examples.clone(),
            http: app.http.clone(),
            local_audio: Some(app.local_audio.clone()),
            styles: app.styles.clone(),
            marks: Some(crate::marks::file_of(&app.files, profile)),
        };
        let session = Session::new(
            bridge(env, &host)?,
            stores,
            parts,
            Colors::with_background(color(0), color(1), color(2), color(3)),
            briefs,
        );
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        lock(&SESSIONS).insert(id, Arc::new(session));
        Ok(id)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.sessionAsk(id, kind, args, callback)`: [Session::ask]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_sessionAsk<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    kind: JString<'local>,
    args: JString<'local>,
    callback: JObject<'local>,
) {
    env.with_env(|env| -> Result<(), Error> {
        let session = session(id)?;
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(|e| Error::Failed(e.to_string()))?;
        let callback = bridge(env, &callback)?;
        session.ask(&kind, &args, callback)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.sessionRun(id, kind, args)`: [Session::run]; its answer or null
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_sessionRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    kind: JString<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| -> Result<JString<'local>, Error> {
        let session = session(id)?;
        let kind = kind.try_to_string(env)?;
        let args = args.try_to_string(env)?;
        match session.run(&kind, &args)? {
            Some(answer) => Ok(JString::from_str(env, answer)?),
            None => Ok(JString::null()),
        }
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.sessionListen(id, kind, listener)`: [Session::listen]; a null listener stops it
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_sessionListen<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    kind: JString<'local>,
    listener: JObject<'local>,
) {
    env.with_env(|env| -> Result<(), Error> {
        let session = session(id)?;
        let kind = kind.try_to_string(env)?;
        let listener: Option<Arc<dyn Bridge>> = KotlinBridge::new(env, &listener)?.map(|l| l as Arc<dyn Bridge>);
        session.listen(&kind, listener)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.sessionClose(id)`: the session stops (core's LookupSession::close: cards being
/// added are still added) and is let go
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_sessionClose<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
) {
    env.with_env(|_| -> Result<(), Error> {
        let session = lock(&SESSIONS).remove(&id);
        if let Some(session) = session {
            session.close();
        }
        Ok(())
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.runMain(id, run)`: on the main thread, what was sent there as `id` ([run_main])
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_runMain<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    run: jboolean,
) {
    env.with_env(|_| -> Result<(), Error> {
        run_main(id, run);
        Ok(())
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.editingAsk(id, kind, arg, callback)`: [editing_ask]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_editingAsk<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    kind: JString<'local>,
    arg: JString<'local>,
    callback: JObject<'local>,
) {
    env.with_env(|env| -> Result<(), Error> {
        let kind = kind.try_to_string(env)?;
        let arg = arg.try_to_string(env)?;
        editing_ask(id, &kind, arg, bridge(env, &callback)?)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.answer(id, value)`: the user's answer to what waited as `id` ([answer]); null if they cancelled
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_answer<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    value: JString<'local>,
) {
    env.with_env(|env| -> Result<(), Error> {
        let value = if value.is_null() { None } else { Some(value.try_to_string(env)?) };
        answer(id, value);
        Ok(())
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
