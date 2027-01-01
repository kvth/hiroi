//! LookupSessionTest.kt. The session's workers run on a current-thread runtime driven by a thread
//! of its own; the test's thread is the host's main thread, and the host runs what's meant for
//! the main thread at once, on whichever thread asks, as the Kotlin test's host does. Anki's
//! answers (the Kotlin tests' transport lambdas, which may block) are given off the runtime's
//! thread, so a blocked one doesn't hold up the other workers. Waits poll for 10 s at most, as there.

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;

use serde_json::json;

use super::*;
use crate::anki::anki_connect::{AnkiConnect, Transport};
use hiroi_anki::test_support::{FnHttp, no_audio};
use crate::anki::card_creator::{CardSentence, RenderedNote, Screenshot, ScreenshotBox, hiroi_markers};
use crate::anki::card_edits::Picture;
use crate::anki::card_format::field_map;
use crate::page_markup::PageLink;
use crate::ruby::Ruby;
use crate::settings::memory_store::MemoryStore;
use hiroi_base::test_support::TempDir;
use crate::dictionary::zip_archive::{FileOptions, ZipWriter};

const WAIT: Duration = Duration::from_secs(10);

/// Opened once, by [Latch::count_down] (Kotlin's CountDownLatch(1))
#[derive(Default)]
struct Latch {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Latch {
    fn count_down(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    /// Whether it opened within the wait
    fn wait(&self) -> bool {
        let open = self.open.lock().unwrap();
        let (open, _) = self.changed.wait_timeout_while(open, WAIT, |open| !*open).unwrap();
        *open
    }
}

/// Kotlin's transport lambdas: Anki's answer to a request body, given off the runtime's thread
struct Blocking(Arc<dyn Fn(&str) -> String + Send + Sync>);

impl Transport for Blocking {
    async fn send(&self, body: String) -> io::Result<String> {
        let answer = self.0.clone();
        tokio::task::spawn_blocking(move || answer(&body))
            .await
            .map_err(|e| io::Error::other(e.to_string()))
    }
}

/// AnkiConnect answering each request with `result` of it (a panic in it being an error, as Kotlin's exception)
fn anki_connect(result: impl Fn(&Value) -> Value + Send + Sync + 'static) -> Arc<AnkiConnect<Blocking>> {
    Arc::new(AnkiConnect::with_transport(
        None,
        Blocking(Arc::new(move |body: &str| {
            let request: Value = serde_json::from_str(body).unwrap();
            json!({"result": result(&request), "error": null}).to_string()
        })),
    ))
}

fn action(request: &Value) -> &str {
    request["action"].as_str().unwrap()
}

/// Kotlin's renderer lambdas, which see the card's data
type RenderFn = Arc<dyn Fn(&CardData<'_>) -> RenderedNote + Send + Sync>;

#[derive(Clone)]
struct FnRenderer(RenderFn);

impl NoteRenderer for FnRenderer {
    fn render(&self, data: &CardData<'_>, _: Option<&[Value]>, _: Option<&Value>) -> impl Future<Output = io::Result<RenderedNote>> + Send {
        std::future::ready(Ok((self.0)(data)))
    }
}

/// Hiroi's markers filled, then {expression}
#[derive(Clone)]
struct MarkersRenderer(IndexMap<String, String>);

impl NoteRenderer for MarkersRenderer {
    async fn render(&self, data: &CardData<'_>, _: Option<&[Value]>, _: Option<&Value>) -> io::Result<RenderedNote> {
        let fields = hiroi_markers(&self.0, data).await.0;
        let fields = fields
            .into_iter()
            .map(|(k, v)| (k, v.replace("{expression}", &data.term.expression)))
            .collect();
        Ok(RenderedNote::new(fields, Vec::new(), Vec::new()))
    }
}

/// Kotlin's `CardCreator(format, ankiConnect, renderer, wordAudio = false)`, made for each call
struct TestCards<R> {
    format: CardFormat,
    anki: Arc<AnkiConnect<Blocking>>,
    renderer: R,
}

impl<R: NoteRenderer + Clone> TestCards<R> {
    fn creator(&self) -> CardCreator<'_, &AnkiConnect<Blocking>, R, FnHttp> {
        CardCreator::new(self.format.clone(), &*self.anki, self.renderer.clone(), no_audio()).with_word_audio(false)
    }
}

impl<R: NoteRenderer + Clone> Cards for TestCards<R> {
    fn notes_of<'s>(&'s self, terms: &'s [TermGroup]) -> BoxFuture<'s, io::Result<Vec<IndexMap<i64, String>>>> {
        Box::pin(async move { self.creator().notes_of(terms).await })
    }

    fn studied<'s>(&'s self, ids: &'s [i64]) -> BoxFuture<'s, io::Result<IndexSet<i64>>> {
        Box::pin(async move { self.creator().studied(ids).await })
    }

    fn duplicates<'s>(&'s self, terms: &'s [TermGroup], context: &'s str) -> BoxFuture<'s, io::Result<Vec<Vec<i64>>>> {
        Box::pin(async move { self.creator().duplicates(terms, context).await })
    }

    fn word_notes<'s>(&'s self, term: &'s TermGroup) -> BoxFuture<'s, io::Result<Vec<WordNote>>> {
        Box::pin(async move { self.creator().word_notes(term).await })
    }

    fn add<'s, 'd: 's>(
        &'s self,
        data: &'s mut CardData<'d>,
        screenshots: &'s Screenshots,
        cancelled: &'s (dyn Fn() -> bool + Sync),
        allow_duplicate: bool,
    ) -> BoxFuture<'s, Result<AddResult, card_creator::Error>> {
        Box::pin(async move { self.creator().add_with(data, screenshots, cancelled, allow_duplicate).await })
    }

    fn overwrite<'s, 'd: 's>(
        &'s self,
        id: i64,
        data: &'s mut CardData<'d>,
        screenshots: &'s Screenshots,
        cancelled: &'s (dyn Fn() -> bool + Sync),
        replace: bool,
    ) -> BoxFuture<'s, Result<AddResult, card_creator::Error>> {
        Box::pin(async move { self.creator().overwrite_with(id, data, screenshots, cancelled, replace).await })
    }
}

type Creator = Arc<dyn Fn() -> Box<dyn Cards> + Send + Sync>;
type Translations = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// A host whose main thread is whichever thread calls it, which keeps what the session runs on the page
#[derive(Default)]
struct Host {
    scripts: Mutex<Vec<String>>,
    /// Whether the results are closed, for what's done after
    gone: AtomicBool,
    notices: Mutex<Vec<String>>,
    /// The address of the page the text is from
    url: Mutex<String>,
    /// The screenshots a card gets
    screenshots: Mutex<Screenshots>,
    /// Translates for the card's dialog
    translations: Mutex<Option<Translations>>,
    /// Makes the cards, if the test has Anki
    creator: Mutex<Option<Creator>>,
    /// The clipboard's text, and what the last card was made with
    clipboard: Mutex<Option<String>>,
    card_clipboard: Mutex<Option<String>>,
    /// What the text editor was opened with, and what it gives back (None: nothing, as cancelled)
    editing: Mutex<Option<(String, String)>>,
    edited: Mutex<Option<String>>,
    /// What the card's dialog was opened with, and what it gives back (None: cancelled)
    card_editing: Mutex<Option<CardEditing>>,
    card_edits: Mutex<Option<CardEdits>>,
    /// What was said with text-to-speech, whether there's no voice for it, and the fallback sounds and toasts
    spoken: Mutex<Vec<String>>,
    voiceless: AtomicBool,
    fallbacks: Mutex<Vec<String>>,
    toasts: Mutex<Vec<String>>,
    /// The words from Anki with a mark rule
    word_rules: Mutex<HashMap<String, WordRule>>,
}

impl Host {
    fn scripts(&self) -> Vec<String> {
        self.scripts.lock().unwrap().clone()
    }

    fn last(&self) -> String {
        self.scripts.lock().unwrap().last().cloned().unwrap_or_default()
    }

    fn has(&self, script: &str) -> bool {
        self.scripts.lock().unwrap().iter().any(|s| s == script)
    }

    fn any(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.scripts.lock().unwrap().iter().any(|s| matches(s))
    }

    fn clear(&self) {
        self.scripts.lock().unwrap().clear();
    }

    /// Waits until a script the page got matches
    fn wait_for(&self, matches: impl Fn(&str) -> bool) {
        let until = Instant::now() + WAIT;
        while !self.any(&matches) {
            assert!(Instant::now() < until, "No such script: {:?}", self.scripts());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_starting(&self, start: &str) {
        self.wait_for(|s| s.starts_with(start));
    }

    fn set_creator(&self, creator: impl Fn() -> Box<dyn Cards> + Send + Sync + 'static) {
        *self.creator.lock().unwrap() = Some(Arc::new(creator));
    }
}

impl LookupHost for Host {
    fn on_main(&self, action: MainAction) {
        action()
    }

    fn on_main_or(&self, action: MainAction, gone: MainAction) {
        if self.gone.load(Ordering::SeqCst) { gone() } else { action() }
    }

    fn run_script(&self, script: &str) {
        self.scripts.lock().unwrap().push(script.to_string());
    }

    fn text(&self, text: LookupText, args: &[TextArg]) -> String {
        std::iter::once(text.name().to_string())
            .chain(args.iter().map(TextArg::to_string))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn toast(&self, text: &str) {
        self.toasts.lock().unwrap().push(text.to_string());
    }

    fn message(&self, _: &str) {}

    fn notice(&self, text: &str) {
        self.notices.lock().unwrap().push(text.to_string());
    }

    fn log(&self, _: &str, _: Option<&str>) {}

    fn document_title(&self) -> String {
        String::new()
    }

    fn selection(&self) -> String {
        String::new()
    }

    fn page_url(&self) -> String {
        self.url.lock().unwrap().clone()
    }

    fn playback_time(&self) -> String {
        String::new()
    }

    fn hiroi_version(&self) -> String {
        String::new()
    }

    fn screenshots(&self) -> Screenshots {
        self.screenshots.lock().unwrap().clone()
    }

    fn translate(&self, sentence: String) -> BoxFuture<'static, Result<String, String>> {
        let translations = self.translations.lock().unwrap().clone();
        let answer = match translations {
            Some(translate) => translate(&sentence),
            None => Err("UnsupportedOperationException".to_string()),
        };
        Box::pin(std::future::ready(answer))
    }

    fn card_creator(&self, clipboard: Option<String>) -> io::Result<Box<dyn Cards + '_>> {
        *self.card_clipboard.lock().unwrap() = clipboard;
        let creator = self.creator.lock().unwrap().clone();
        creator
            .map(|c| c())
            .ok_or_else(|| io::Error::other("UnsupportedOperationException"))
    }

    fn anki_client(&self) -> io::Result<Box<dyn AnkiAsk + '_>> {
        Err(io::Error::other("UnsupportedOperationException"))
    }

    fn clipboard_text(&self) -> Option<String> {
        self.clipboard.lock().unwrap().clone()
    }

    fn browse_in_local_anki(&self, _: &str, _: i64) -> bool {
        false
    }

    fn word_rule(&self, word: &str) -> Option<WordRule> {
        self.word_rules.lock().unwrap().get(word).cloned()
    }

    fn play(&self, _: Vec<u8>, _: i32) {}

    fn speak(&self, text: &str, _: i32, on_failure: MainAction) {
        self.spoken.lock().unwrap().push(text.to_string());
        if self.voiceless.load(Ordering::SeqCst) {
            on_failure();
        }
    }

    fn play_fallback(&self, sound: &str, _: i32) {
        self.fallbacks.lock().unwrap().push(sound.to_string());
    }

    fn audio_source_label(&self, source: &AudioSource) -> String {
        source.type_.clone()
    }

    fn choose(&self, _: &str, _: Vec<String>, _: Box<dyn FnOnce(usize) + Send>) {}

    fn edit_text(&self, title: &str, text: &str, _: &str, on_done: Box<dyn FnOnce(String) + Send>) {
        *self.editing.lock().unwrap() = Some((title.to_string(), text.to_string()));
        let edited = self.edited.lock().unwrap().clone();
        if let Some(edited) = edited {
            on_done(edited);
        }
    }

    fn edit_card(&self, editing: CardEditing, on_done: Box<dyn FnOnce(CardEdits) + Send>) {
        *self.card_editing.lock().unwrap() = Some(editing);
        let edits = self.card_edits.lock().unwrap().clone();
        if let Some(edits) = edits {
            on_done(edits);
        }
    }
}

/// The runtime the session's workers run on, driven by a thread of its own
struct Runtime {
    handle: Handle,
    stop: Option<oneshot::Sender<()>>,
}

impl Runtime {
    fn new() -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let handle = runtime.handle().clone();
        let (stop, stopped) = oneshot::channel::<()>();
        std::thread::spawn(move || {
            runtime.block_on(async {
                let _ = stopped.await;
            });
            runtime.shutdown_background();
        });
        Runtime { handle, stop: Some(stop) }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// The Kotlin test class's fields: a session over dictionaries in a temporary folder
struct Test {
    session: LookupSession,
    host: Arc<Host>,
    settings: Arc<MemoryStore>,
    anki: Arc<MemoryStore>,
    audio: Arc<MemoryStore>,
    dictionaries: Arc<DictionaryDb>,
    history: Arc<LookupHistory>,
    comments: Arc<WordComments>,
    runtime: Runtime,
    temp: TempDir,
}

impl Test {
    fn new() -> Self {
        let temp = TempDir::new("lookup-session");
        let runtime = Runtime::new();
        let host = Arc::new(Host::default());
        let settings = Arc::new(MemoryStore::new());
        let anki = Arc::new(MemoryStore::new());
        let audio = Arc::new(MemoryStore::new());
        let dictionaries = Arc::new(DictionaryDb::new(
            temp.0.join("dictionaries"),
            temp.0.join("dictionaries.json"),
            || 0,
            |_| None,
        ));
        let history = Arc::new(LookupHistory::new(temp.0.join("lookups.tsv")));
        let comments = Arc::new(WordComments::new(temp.0.join("comments.json")));
        let parts = SessionParts {
            history: Some(history.clone()),
            comments: Some(comments.clone()),
            ..SessionParts::new(
                host.clone(),
                dictionaries.clone(),
                settings.clone(),
                anki.clone(),
                audio.clone(),
                Arc::new(no_audio()),
                Colors::new("#000", "#666", "#00f"),
            )
        };
        let session = LookupSession::new(parts, runtime.handle.clone());
        Test {
            session,
            host,
            settings,
            anki,
            audio,
            dictionaries,
            history,
            comments,
            runtime,
            temp,
        }
    }

    fn settings(&self) -> DictionarySettings<'_> {
        DictionarySettings::new(&*self.settings)
    }

    fn set_card_format(&self, format: &CardFormat) {
        AnkiSettings::new(&*self.anki).set_card_format(format);
    }

    fn zip(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let path = self.temp.0.join(name);
        let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, text) in files {
            zip.start_file(name, FileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    /// The test dictionary, with `more` terms (each a JSON array after a comma)
    fn import(&self, more: &str) {
        let terms = format!(r#"[["食べる","たべる","","v1",0,["to eat"],0,""],["猫","ねこ","","n",0,["cat"],0,""]{more}]"#);
        let zip = self.zip(
            "test.zip",
            &[
                ("index.json", r#"{"title":"Test","revision":"1","format":3}"#),
                ("term_bank_1.json", &terms),
            ],
        );
        self.dictionaries.import(&zip, &mut |_| {}).unwrap();
    }

    fn look_up_with(&self, text: &str, offset: usize, options: LookUp) -> Lookup {
        let (tx, rx) = mpsc::channel();
        self.session.look_up(text, offset, options, move |outcome| {
            let _ = tx.send(outcome);
        });
        rx.recv_timeout(WAIT).expect("no outcome")
    }

    fn look_up(&self, text: &str) -> Lookup {
        self.look_up_with(text, 0, LookUp::default())
    }

    fn on_screen(&self, text: &str, screen: u64) -> Lookup {
        self.look_up_with(
            text,
            0,
            LookUp {
                screen: Some(screen),
                ..Default::default()
            },
        )
    }

    fn handle(&self, message: &str) {
        self.session.handle(message);
    }

    /// Anki whose duplicate check (canAddNotes) is `can_add` for each note, after `answer`; findNotes finds note 7
    fn duplicate_checking(
        &self,
        format: CardFormat,
        answer: impl Fn() + Send + Sync + 'static,
        can_add: impl Fn() -> Value + Send + Sync + 'static,
    ) {
        self.set_card_format(&format);
        let anki = anki_connect(move |request| match action(request) {
            "canAddNotes" => {
                answer();
                can_add()
            }
            "findNotes" => json!([7]),
            _ => Value::Null,
        });
        self.host.set_creator(move || {
            Box::new(TestCards {
                format: format.clone(),
                anki: anki.clone(),
                renderer: FnRenderer(Arc::new(|_: &CardData<'_>| panic!("no cards here"))),
            })
        });
    }

    /// Cards with `format`, their fields made by `render`, added to `anki`
    fn cards(
        &self,
        format: &CardFormat,
        anki: Arc<AnkiConnect<Blocking>>,
        render: impl Fn(&CardData<'_>) -> RenderedNote + Send + Sync + 'static,
    ) {
        self.set_card_format(format);
        let format = format.clone();
        let render: RenderFn = Arc::new(render);
        self.host.set_creator(move || {
            Box::new(TestCards {
                format: format.clone(),
                anki: anki.clone(),
                renderer: FnRenderer(render.clone()),
            })
        });
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        self.session.close();
    }
}

fn found(outcome: Lookup) -> Arc<Found> {
    match outcome {
        Lookup::Found(found) => found,
        Lookup::Message(text) => panic!("no results: {text}"),
    }
}

fn message(outcome: Lookup) -> String {
    match outcome {
        Lookup::Message(text) => text,
        Lookup::Found(found) => panic!("results for {}", found.text),
    }
}

fn format(fields: &[(&str, &str)]) -> CardFormat {
    CardFormat::new("Mining", "Vocab", field_map(fields))
}

fn unchecked(fields: &[(&str, &str)]) -> CardFormat {
    CardFormat {
        check_for_duplicates: false,
        ..format(fields)
    }
}

fn prevented(fields: &[(&str, &str)]) -> CardFormat {
    CardFormat {
        duplicate_behavior: "prevent".to_string(),
        ..format(fields)
    }
}

/// Anki that adds every note as note 42
fn adds_42() -> Arc<AnkiConnect<Blocking>> {
    anki_connect(|request| if action(request) == "addNote" { json!(42) } else { Value::Null })
}

fn word_note(data: &CardData<'_>) -> RenderedNote {
    RenderedNote::new(field_map(&[("Word", &data.term.expression)]), Vec::new(), Vec::new())
}

/// Note 7's fields in a notesInfo answer
fn note_7(fields: &[(&str, &str)]) -> Value {
    let fields: serde_json::Map<String, Value> = fields
        .iter()
        .enumerate()
        .map(|(i, (name, value))| (name.to_string(), json!({"value": value, "order": i})))
        .collect();
    json!([{"noteId": 7, "fields": fields}])
}

/// What the card's dialog was opened with, then let go of
fn card_editing(t: &Test) -> CardEditing {
    t.host.card_editing.lock().unwrap().take().expect("no dialog")
}

type Shared<T> = Arc<Mutex<T>>;

fn shared<T: Default>() -> Shared<T> {
    Arc::new(Mutex::new(T::default()))
}

#[test]
fn finds_the_word_and_shows_it() {
    let t = Test::new();
    t.import("");
    let found = found(t.look_up_with("猫が食べた", 2, LookUp::default()));
    assert_eq!("食べる", found.result.terms[0].expression);
    t.session.show(&found);
    assert!(t.host.scripts()[0].starts_with("showResults("));
    assert!(t.host.any(|s| s.starts_with("useTab(")));
}

#[test]
fn the_word_in_short_has_its_own_rule_not_its_parts_one() {
    let t = Test::new();
    t.import(r#",["大麦","おおむぎ","","n",0,["barley"],0,""],["大","だい","","n",0,["large"],0,""]"#);
    *t.host.word_rules.lock().unwrap() = [
        ("大".to_string(), WordRule::new("Mature", 0xFF28C85Au32 as i32, "")),
        (
            "食べる".to_string(),
            WordRule {
                form_of: Some("喰べる".into()),
                ..WordRule::new("Learning", 0, "")
            },
        ),
    ]
    .into_iter()
    .collect();
    let barley = found(t.look_up("大麦"));
    assert_eq!("大麦", barley.result.terms[0].expression);
    assert!(barley.rule.is_none());
    assert_eq!(Some("Mature".to_string()), found(t.look_up("大")).rule.as_ref().and_then(WordRule::short_name));
    // Conjugated in the text, and another spelling of a note's word
    assert_eq!(Some("Learning · 喰べる".to_string()), found(t.look_up("食べた")).rule.as_ref().and_then(WordRule::short_name));
}

#[test]
fn tells_the_tabs_chosen_from_outside_the_page_and_chooses_one() {
    let t = Test::new();
    let told: Shared<Option<(Vec<(String, i32)>, String)>> = shared();
    let tell = told.clone();
    t.session.set_on_tabs(Some(move |tabs: &[(String, i32)], selected: &str| {
        *tell.lock().unwrap() = Some((tabs.to_vec(), selected.to_string()));
    }));
    assert!(t.host.has("window.tabPicker = true;"));
    t.handle(r#"{"type": "tabs", "selected": "EN", "tabs": [["", 3], ["EN", 2], ["漢字", 1]]}"#);
    let tabs = vec![("".to_string(), 3), ("EN".to_string(), 2), ("漢字".to_string(), 1)];
    assert_eq!(Some((tabs, "EN".to_string())), told.lock().unwrap().clone());
    t.handle(r#"{"type": "tabs", "selected": "", "tabs": []}"#);
    assert_eq!(Some((Vec::new(), String::new())), told.lock().unwrap().clone());
    t.session.select_tab("漢字");
    assert_eq!("漢字", t.settings().last_tab());
    assert!(t.host.any(|s| s.starts_with("useTab(\"漢字\")")));
}

#[test]
fn counts_a_word_once_per_screen_and_shows_the_count() {
    let t = Test::new();
    t.import("");
    t.look_up("食べた");
    assert_eq!(None, t.history.stats("食べる"), "not counted without a screen");
    t.on_screen("食べた", 1);
    t.on_screen("食べる", 1);
    assert_eq!(Some(1), t.history.stats("食べる").map(|s| s.lookups));
    let found = found(t.on_screen("食べなかった", 2));
    assert_eq!(Some(2), t.history.stats("食べる").map(|s| s.lookups));
    assert!(found.script.contains(">2×<"), "{}", found.script);
    // Lookups from a definition don't count
    t.session.show(&found);
    t.handle(r#"{"type": "lookUpIn", "text": "猫", "offset": 0}"#);
    t.host.wait_starting("backBar(");
    assert_eq!(None, t.history.stats("猫"));
}

#[test]
fn counts_the_cards_added() {
    let t = Test::new();
    t.import("");
    // Where the box is in the screenshot, as the card is made with it
    let boxes: Shared<(Option<ScreenshotBox>, Option<ScreenshotBox>)> = shared();
    let seen = boxes.clone();
    *t.host.screenshots.lock().unwrap() = Screenshots {
        box_: Some(ScreenshotBox::new(10, 20, 110, 70, 1080, 2400)),
        ..Default::default()
    };
    // Anki that adds every note as note 42; the word is the field
    t.cards(&unchecked(&[("Word", "{expression}")]), adds_42(), move |data| {
        *seen.lock().unwrap() = (data.screenshot_box, data.screenshot_picture_box);
        word_note(data)
    });
    t.session.show(&found(t.look_up("食べた")));
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    let (box_, picture_box) = *boxes.lock().unwrap();
    assert_eq!(Some(ScreenshotBox::new(10, 20, 110, 70, 1080, 2400)), box_);
    // Without a picture, {screenshot-picture} is the whole screenshot, and so is where the box is on it
    assert_eq!(box_, picture_box);
    assert_eq!(Some(1), t.history.stats("食べる").map(|s| s.cards));
    assert_eq!(Some(0), t.history.stats("食べる").map(|s| s.lookups));
    // With one, where the box is on the picture
    let picture: Arc<dyn Screenshot> = Arc::new(|_: &str, _: i32| Vec::new());
    *t.host.screenshots.lock().unwrap() = Screenshots {
        picture: Some(picture),
        box_,
        picture_box: Some(ScreenshotBox::new(5, 5, 105, 55, 500, 700)),
        ..Default::default()
    };
    t.host.clear();
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    assert_eq!(Some(ScreenshotBox::new(5, 5, 105, 55, 500, 700)), boxes.lock().unwrap().1);
}

#[test]
fn a_card_has_what_the_page_said_about_its_text() {
    let t = Test::new();
    t.import("");
    let card: Shared<Option<(String, String, Vec<Ruby>)>> = shared();
    let seen = card.clone();
    t.cards(&unchecked(&[("Word", "{expression}")]), adds_42(), move |data| {
        *seen.lock().unwrap() = Some((data.section_url().to_string(), data.link_url.clone(), data.rubies.clone()));
        word_note(data)
    });
    *t.host.url.lock().unwrap() = "https://ja.wikipedia.org/wiki/猫#歴史".to_string();
    // 猫が食べた, 猫 a link, under the heading 生態, with the page's furigana over 猫
    let page = PageMarkup {
        rubies: vec![Ruby::new(0, 1, "ねこ")],
        links: vec![PageLink::new(0, 1, "https://ja.wikipedia.org/wiki/ネコ")],
        anchor: Some("生態".to_string()),
    };
    let on_page = || LookUp {
        page: page.clone(),
        ..Default::default()
    };
    t.session.show(&found(t.look_up_with("猫が食べた", 0, on_page())));
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    let (section_url, link_url, rubies) = card.lock().unwrap().clone().unwrap();
    assert_eq!("https://ja.wikipedia.org/wiki/猫#%E7%94%9F%E6%85%8B", section_url);
    assert_eq!("https://ja.wikipedia.org/wiki/ネコ", link_url);
    assert_eq!(page.rubies, rubies);
    // 食べた isn't in the link
    t.host.clear();
    t.session.show(&found(t.look_up_with("猫が食べた", 2, on_page())));
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    assert_eq!("", card.lock().unwrap().as_ref().unwrap().1);
}

#[test]
fn a_card_being_added_when_the_results_close_is_still_added_and_told_of() {
    let t = Test::new();
    t.import("");
    // Anki that holds the note until it's let go
    let (asked, let_go) = (Arc::new(Latch::default()), Arc::new(Latch::default()));
    let (asking, holding) = (asked.clone(), let_go.clone());
    let anki = anki_connect(move |request| {
        if action(request) == "addNote" {
            asking.count_down();
            holding.wait();
            json!(42)
        } else {
            Value::Null
        }
    });
    t.cards(
        &unchecked(&[("Word", "{expression}"), ("Clip", "{clipboard-text}")]),
        anki,
        word_note,
    );
    *t.host.clipboard.lock().unwrap() = Some("コピーした".to_string());
    t.session.show(&found(t.look_up("食べた")));
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    assert!(asked.wait());
    // Closed while Anki has it, and the clipboard is no longer Hiroi's to read
    *t.host.clipboard.lock().unwrap() = None;
    t.host.gone.store(true, Ordering::SeqCst);
    t.session.close();
    let_go.count_down();
    let until = Instant::now() + WAIT;
    while t.host.notices.lock().unwrap().is_empty() {
        assert!(Instant::now() < until, "Not told");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(vec!["ANKI_CARD_OF 食べる ANKI_ADDED".to_string()], *t.host.notices.lock().unwrap());
    assert_eq!(Some(1), t.history.stats("食べる").map(|s| s.cards));
    assert_eq!(
        Some("コピーした".to_string()),
        *t.host.card_clipboard.lock().unwrap(),
        "read as the card was asked for"
    );
    assert!(!t.host.any(|s| s.starts_with("setCard(0, \"ANKI_ADDED\"")));
}

#[test]
fn card_buttons_wait_hidden_for_the_duplicate_check_asked_while_the_page_is_made() {
    let t = Test::new();
    t.import("");
    let (asked, let_go) = (Arc::new(Latch::default()), Arc::new(Latch::default()));
    let (asking, holding) = (asked.clone(), let_go.clone());
    t.duplicate_checking(
        prevented(&[("Word", "{expression}")]),
        move || {
            asking.count_down();
            holding.wait();
        },
        || json!([false]),
    );
    let told: Shared<Vec<String>> = shared();
    let tell = told.clone();
    t.session
        .set_on_card(Some(move |index: usize, label: &str, enabled: bool, kind: &str, in_anki: bool| {
            tell.lock().unwrap().push(format!("{index} {label} {enabled} {kind} {in_anki}"));
        }));
    let first = found(t.look_up("食べた"));
    // Anki is asked before the results show, and their button waits for it, hidden and not to be tapped
    assert!(asked.wait());
    assert!(
        first.script.contains(r#"class=\"card icon checking\" disabled id=\"card0\""#),
        "{}",
        first.script
    );
    t.session.show(&first);
    assert!(!t.host.any(|s| s.starts_with("cardsChecked(")));
    // 食べる has a note: its button says so, and can't be tapped (prevent)
    let_go.count_down();
    t.host.wait_starting("cardsChecked(");
    assert!(
        t.host.has(r#"duplicate(0, "ANKI_DUPLICATE", false, "ANKI_OPEN", 'dup', 1)"#),
        "{:?}",
        t.host.scripts()
    );
    assert_eq!(r#"cardsChecked({"0":["ANKI_DUPLICATE",false,"ANKI_OPEN","dup",1]})"#, t.host.last());
    assert_eq!(Some(vec![7]), first.state().duplicates.get(&0).cloned());
    // The word in short is told it's in Anki, the card button not shown: Open in Anki's icon instead
    assert_eq!(vec!["0 ANKI_DUPLICATE false dup true".to_string()], *told.lock().unwrap());
    told.lock().unwrap().clear();
    // Without duplicates the button shows as it is
    t.host.clear();
    t.duplicate_checking(format(&[("Word", "{expression}")]), || {}, || json!([true]));
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    assert_eq!("cardsChecked({})", t.host.last());
    assert!(!t.host.any(|s| s.starts_with("duplicate(")));
    // ＋ and Anki's card, to add it
    assert_eq!(vec!["0 ANKI_ADD true add false".to_string()], *told.lock().unwrap());
}

#[test]
fn a_word_without_a_recording_is_said_with_text_to_speech_and_marked() {
    let t = Test::new();
    t.import("");
    let told: Shared<Vec<String>> = shared();
    let tell = told.clone();
    t.session.set_on_audio(Some(move |index: usize, state: &str| {
        tell.lock().unwrap().push(format!("{index} {state}"));
    }));
    t.session.show(&found(t.look_up("食べた")));
    t.handle(r#"{"type": "playAudio", "index": 0}"#);
    t.host.wait_for(|s| s == "audioState(0, 'speech')");
    let until = Instant::now() + WAIT;
    while t.host.spoken.lock().unwrap().is_empty() {
        assert!(Instant::now() < until, "Not said");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Its reading, and the 🔊 elsewhere told as the page's is
    assert_eq!(vec!["たべる".to_string()], *t.host.spoken.lock().unwrap());
    assert_eq!(vec!["0 loading".to_string(), "0 speech".to_string()], *told.lock().unwrap());
    assert!(t.host.fallbacks.lock().unwrap().is_empty() && t.host.toasts.lock().unwrap().is_empty());
}

#[test]
fn a_word_with_neither_a_recording_nor_a_voice_has_the_fallback_sound() {
    let t = Test::new();
    t.import("");
    t.host.voiceless.store(true, Ordering::SeqCst);
    let fallbacks = |n: usize| {
        let until = Instant::now() + WAIT;
        while t.host.fallbacks.lock().unwrap().len() < n {
            assert!(Instant::now() < until, "No fallback sound");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    // Played by itself, nothing says why it's silent; tapped, it does
    AudioSettings::new(&*t.audio).set_auto_play(true);
    t.session.show(&found(t.look_up("食べた")));
    fallbacks(1);
    assert_eq!("audioState(0, 'none')", t.host.last());
    assert!(t.host.toasts.lock().unwrap().is_empty());
    t.handle(r#"{"type": "playAudio", "index": 0}"#);
    fallbacks(2);
    assert_eq!(vec!["AUDIO_NO_TTS".to_string()], *t.host.toasts.lock().unwrap());
}

#[test]
fn tiles_that_search_their_word_have_no_result_in_the_page_nor_ask_anki() {
    let t = Test::new();
    t.import(r#",["食べ物","たべもの","","n",0,["food"],0,""]"#);
    let asked: Shared<Vec<usize>> = shared();
    let asking = asked.clone();
    let anki = anki_connect(move |request| match action(request) {
        "canAddNotes" => {
            let n = request["params"]["notes"].as_array().unwrap().len();
            asking.lock().unwrap().push(n);
            json!(vec![true; n])
        }
        "findNotes" => json!([]),
        _ => Value::Null,
    });
    t.cards(&format(&[("Word", "{expression}")]), anki, |_| panic!("no cards here"));
    let searched: Shared<Option<(String, String)>> = shared();
    let search = searched.clone();
    t.session.set_on_tile_search(Some(move |word: &str, reading: &str| {
        *search.lock().unwrap() = Some((word.to_string(), reading.to_string()));
    }));
    let (tx, rx) = mpsc::channel();
    t.session.look_up_completing("食べ", 0, move |outcome| {
        let _ = tx.send(outcome);
    });
    let found = found(rx.recv_timeout(WAIT).unwrap());
    // 食べる, the result, and 食べ物 as a tile starting with it, which only has its word, reading and gloss
    assert_eq!(
        vec!["食べる", "食べ物"],
        found.result.terms.iter().map(|t| t.expression.as_str()).collect::<Vec<_>>()
    );
    assert!(!found.script.contains("tile-full"), "{}", found.script);
    t.session.show(&found);
    t.host.wait_starting("cardsChecked(");
    assert_eq!(vec![1], *asked.lock().unwrap(), "only 食べる's card is checked");
    t.handle(r#"{"type": "searchTile", "index": 1}"#);
    assert_eq!(
        Some(("食べ物".to_string(), "たべもの".to_string())),
        searched.lock().unwrap().clone()
    );
}

#[test]
fn a_duplicate_not_studied_yet_is_replaced() {
    let t = Test::new();
    t.import("");
    let format = prevented(&[("Word", "{expression}"), ("Sentence", "{sentence}")]);
    // Note 7 is 食べる's, with a card that's new until `studied`
    let studied = Arc::new(AtomicBool::new(false));
    let updated: Shared<Vec<Value>> = shared();
    let (is_studied, updating) = (studied.clone(), updated.clone());
    let anki = anki_connect(move |request| {
        let params = &request["params"];
        match action(request) {
            "canAddNotes" => json!([false]),
            "findNotes" => {
                if params["query"].as_str().unwrap().ends_with("-is:new") && !is_studied.load(Ordering::SeqCst) {
                    json!([])
                } else {
                    json!([7])
                }
            }
            "notesInfo" => note_7(&[("Word", "食べる"), ("Sentence", "古い文")]),
            "updateNoteFields" => {
                updating.lock().unwrap().push(params["note"].clone());
                Value::Null
            }
            _ => Value::Null,
        }
    });
    t.cards(&format, anki.clone(), |data| {
        RenderedNote::new(
            field_map(&[("Word", &data.term.expression), ("Sentence", "新しい文")]),
            Vec::new(),
            Vec::new(),
        )
    });
    // Not studied: the button replaces it, though duplicates are prevented
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    assert_eq!(r#"cardsChecked({"0":["ANKI_REPLACE",true,"ANKI_OPEN","dup",1]})"#, t.host.last());
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_REPLACED\"");
    assert!(t.host.has("setCard(0, \"ANKI_REPLACING\", true, 'text')"));
    // Each field the new one
    {
        let updated = updated.lock().unwrap();
        assert_eq!(1, updated.len());
        assert_eq!(Some(7), updated[0]["id"].as_i64());
        assert_eq!("新しい文", updated[0]["fields"]["Sentence"]);
    }
    // Studied, it's in Anki as before
    studied.store(true, Ordering::SeqCst);
    t.host.clear();
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    assert_eq!(r#"cardsChecked({"0":["ANKI_DUPLICATE",false,"ANKI_OPEN","dup",1]})"#, t.host.last());
    // Studied after the button said Replace: it isn't replaced
    studied.store(false, Ordering::SeqCst);
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting(r#"cardsChecked({"0":["ANKI_REPLACE""#);
    studied.store(true, Ordering::SeqCst);
    t.host.clear();
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_REPLACE\", true, 'dup')");
    assert_eq!(1, updated.lock().unwrap().len());
    // Without the option, a duplicate is a duplicate
    t.set_card_format(&CardFormat {
        replace_new: false,
        ..format.clone()
    });
    studied.store(false, Ordering::SeqCst);
    t.host.clear();
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    assert_eq!(r#"cardsChecked({"0":["ANKI_DUPLICATE",false,"ANKI_OPEN","dup",1]})"#, t.host.last());
}

#[test]
fn a_card_with_a_context_is_a_note_of_its_own() {
    let t = Test::new();
    t.import("");
    let format = CardFormat {
        context_field: "Sense".to_string(),
        ..format(&[("Word", "{expression}"), ("Sentence", "{sentence}"), ("Sense", "")])
    };
    // Note 7 is 食べる's, not studied yet, with `sense` as its context
    let sense: Shared<String> = shared();
    let added: Shared<Vec<Value>> = shared();
    let updated: Shared<Vec<Value>> = shared();
    let (context, adding, updating) = (sense.clone(), added.clone(), updated.clone());
    let anki = anki_connect(move |request| {
        let params = &request["params"];
        match action(request) {
            "canAddNotes" => json!([false]),
            "findNotes" => {
                if params["query"].as_str().unwrap().ends_with("-is:new") {
                    json!([])
                } else {
                    json!([7])
                }
            }
            "notesInfo" => {
                let sense = context.lock().unwrap().clone();
                note_7(&[("Word", "食べる"), ("Sentence", "古い文"), ("Sense", &sense)])
            }
            "updateNoteFields" => {
                updating.lock().unwrap().push(params["note"].clone());
                Value::Null
            }
            "addNote" => {
                adding.lock().unwrap().push(params["note"].clone());
                json!(8)
            }
            _ => Value::Null,
        }
    });
    t.cards(&format, anki, |data| {
        RenderedNote::new(
            field_map(&[("Word", &data.term.expression), ("Sentence", "新しい文"), ("Sense", "")]),
            Vec::new(),
            Vec::new(),
        )
    });
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    // Without a context the card would replace 食べる's note, which has none
    assert_eq!(r#"cardsChecked({"0":["ANKI_REPLACE",true,"ANKI_OPEN","dup",1]})"#, t.host.last());
    // With one it's a note of its own, the context in its field
    *t.host.card_edits.lock().unwrap() = Some(CardEdits {
        context: "multiply".to_string(),
        ..Default::default()
    });
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    assert!(updated.lock().unwrap().is_empty());
    {
        let added = added.lock().unwrap();
        assert_eq!(1, added.len());
        assert_eq!("multiply", added[0]["fields"]["Sense"]);
    }
    // The dialog is told the word's notes, with their contexts and whether they're studied
    let (tx, rx) = mpsc::channel();
    (card_editing(&t).notes)(Box::new(move |notes| {
        let _ = tx.send(notes);
    }));
    let notes = rx.recv_timeout(WAIT).unwrap().unwrap();
    assert_eq!(
        vec![WordNote {
            id: 7,
            context: String::new(),
            studied: false
        }],
        notes
    );
    // The context 食べる's note has: that note is replaced
    *sense.lock().unwrap() = "hang".to_string();
    t.host.clear();
    *t.host.card_edits.lock().unwrap() = Some(CardEdits {
        context: "hang".to_string(),
        ..Default::default()
    });
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_REPLACED\"");
    {
        let updated = updated.lock().unwrap();
        assert_eq!(1, updated.len());
        assert_eq!(Some(7), updated[0]["id"].as_i64());
        assert_eq!("新しい文", updated[0]["fields"]["Sentence"]);
    }
    assert_eq!(1, added.lock().unwrap().len());
}

#[test]
fn the_dialog_chooses_what_to_do_about_a_duplicate() {
    let t = Test::new();
    t.import("");
    // Duplicates prevented, 食べる's note 7 studied: the button can't add it
    let format = prevented(&[("Word", "{expression}"), ("Sentence", "{sentence}")]);
    let added: Shared<Vec<Value>> = shared();
    let updated: Shared<Vec<Value>> = shared();
    let (adding, updating) = (added.clone(), updated.clone());
    let anki = anki_connect(move |request| {
        let params = &request["params"];
        match action(request) {
            "canAddNotes" => json!([false]),
            "findNotes" => json!([7]),
            "notesInfo" => note_7(&[("Word", "食べる"), ("Sentence", "")]),
            "updateNoteFields" => {
                updating.lock().unwrap().push(params["note"].clone());
                Value::Null
            }
            "addNote" => {
                adding.lock().unwrap().push(params["note"].clone());
                json!(8)
            }
            _ => Value::Null,
        }
    });
    t.cards(&format, anki, |data| {
        RenderedNote::new(
            field_map(&[("Word", &data.term.expression), ("Sentence", "新しい文")]),
            Vec::new(),
            Vec::new(),
        )
    });
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    assert_eq!(r#"cardsChecked({"0":["ANKI_DUPLICATE",false,"ANKI_OPEN","dup",1]})"#, t.host.last());
    let choose = |duplicate: Duplicate| {
        *t.host.card_edits.lock().unwrap() = Some(CardEdits {
            duplicate: Some(duplicate),
            ..Default::default()
        });
    };
    // Another note chosen in the dialog: added all the same
    choose(Duplicate::New);
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    assert_eq!(1, added.lock().unwrap().len());
    assert_eq!(Some(true), added.lock().unwrap()[0]["options"]["allowDuplicate"].as_bool());
    assert!(updated.lock().unwrap().is_empty());
    // Overwrite chosen: note 7 gets the sentence it doesn't have, by the field's overwrite mode
    t.host.clear();
    choose(Duplicate::Overwrite);
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_OVERWRITTEN\"");
    assert!(t.host.has("setCard(0, \"ANKI_OVERWRITING\", true, 'text')"));
    {
        let updated = updated.lock().unwrap();
        assert_eq!(1, updated.len());
        assert_eq!(Some(7), updated[0]["id"].as_i64());
        assert_eq!("新しい文", updated[0]["fields"]["Sentence"]);
    }
    // Replace chosen, but the note is studied: it isn't replaced
    t.host.clear();
    choose(Duplicate::Replace);
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host
        .wait_for(|s| s.starts_with("ANKI_ADD_FAILED") || s.starts_with("setCard(0, \"ANKI_DUPLICATE\""));
    assert_eq!(1, updated.lock().unwrap().len());
    assert_eq!(1, added.lock().unwrap().len());
}

#[test]
fn a_words_notes_with_contexts_are_all_in_anki_and_counted() {
    let t = Test::new();
    t.import("");
    let format = CardFormat {
        context_field: "Sense".to_string(),
        ..format(&[("Word", "{expression}"), ("Sense", "")])
    };
    // 食べる has notes 7 and 9, both with a context
    let contexts: HashMap<i64, &str> = [(7, "hang"), (9, "<i>multiply</i>")].into_iter().collect();
    let anki = anki_connect(move |request| {
        let params = &request["params"];
        match action(request) {
            "canAddNotes" => json!([false]),
            "findNotes" => {
                if params["query"].as_str().unwrap().ends_with("-is:new") {
                    json!([])
                } else {
                    json!([7, 9])
                }
            }
            "notesInfo" => Value::Array(
                params["notes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|id| {
                        let id = id.as_i64().unwrap();
                        json!({"noteId": id, "fields": {
                            "Word": {"value": "食べる", "order": 0},
                            "Sense": {"value": contexts[&id], "order": 1},
                        }})
                    })
                    .collect(),
            ),
            "addNote" => json!(8),
            _ => Value::Null,
        }
    });
    t.cards(&format, anki, |data| {
        RenderedNote::new(field_map(&[("Word", &data.term.expression), ("Sense", "")]), Vec::new(), Vec::new())
    });
    let found = found(t.look_up("食べた"));
    t.session.show(&found);
    t.host.wait_starting("cardsChecked(");
    // Not a duplicate of a card without a context, but in Anki: Open in Anki has both notes, the tag says which contexts
    assert_eq!("cardsChecked({})", t.host.last());
    assert!(t.host.has("openNotes(0, \"ANKI_OPEN_NOTES 2\", 2)"), "{:?}", t.host.scripts());
    let tag = format!(
        "contextsTag(0, \"ANKI_CONTEXTS 2\", {})",
        quote("ANKI_CONTEXTS_DETAILS “hang”\n“multiply”")
    );
    assert!(t.host.has(&tag), "{:?}", t.host.scripts());
    assert!(t.host.any(|s| s.starts_with("inAnki(0, ")));
    assert_eq!(Some(vec![7, 9]), found.state().notes.get(&0).cloned());
    // Added without a context: one more, listed last
    t.host.clear();
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("contextsTag(");
    let tag = format!(
        "contextsTag(0, \"ANKI_CONTEXTS 3\", {})",
        quote("ANKI_CONTEXTS_DETAILS “hang”\n“multiply”\nANKI_NO_CONTEXT")
    );
    assert!(t.host.has(&tag), "{:?}", t.host.scripts());
    assert!(t.host.has("openNotes(0, \"ANKI_OPEN_NOTES 3\", 3)"));
}

#[test]
fn a_warning_says_when_another_form_of_the_word_is_in_anki() {
    let t = Test::new();
    let zip = t.zip(
        "spellings.zip",
        &[
            ("index.json", r#"{"title":"Spellings","revision":"1","format":3}"#),
            ("term_bank_1.json", r#"[["いつ","いつ","","",0,["when"],100,""],["何時","いつ","","",0,["when"],100,""],["五","いつ","","",0,["five"],101,""]]"#),
        ],
    );
    t.dictionaries.import(&zip, &mut |_| {}).unwrap();
    // Anki has 何時, not いつ; 五 is another word, with a sequence of its own
    let anki = anki_connect(|request| {
        let params = &request["params"];
        match action(request) {
            "canAddNotes" => Value::Array(
                params["notes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| json!(n["fields"]["Word"] != "何時"))
                    .collect(),
            ),
            "findNotes" => {
                if params["query"].as_str().unwrap().contains("何時") {
                    json!([7])
                } else {
                    json!([])
                }
            }
            "addNote" => json!(8),
            _ => Value::Null,
        }
    });
    t.cards(&format(&[("Word", "{expression}")]), anki, word_note);
    let found = found(t.look_up("いつ"));
    let words: Vec<&str> = found
        .result
        .terms
        .iter()
        .map(|t| t.expression.as_str())
        .filter(|e| *e != "五")
        .collect();
    assert_eq!(vec!["いつ", "何時"], words);
    assert_eq!(Some(1), found.result.terms.iter().position(|t| t.spelling_of.is_some()));
    t.session.show(&found);
    t.host.wait_starting("cardsChecked(");
    // いつ's ⚠ shows, before the buttons do; 何時's doesn't: いつ has no note
    assert!(t.host.has("otherForms(0, \"ANKI_OTHER_FORMS 何時\")"), "{:?}", t.host.scripts());
    assert!(!t.host.any(|s| s.starts_with("otherForms(1, ") || s.starts_with("otherForms(2, ")));
    assert!(t.host.last().starts_with("cardsChecked("));
    // The results that didn't fit the first part (五), and their card buttons, before the card's added
    let until = Instant::now() + WAIT;
    while !t.host.scripts().iter().skip_while(|s| !s.contains("addResults(")).any(|s| s.starts_with("cardsChecked(")) {
        assert!(Instant::now() < until, "No rest: {:?}", t.host.scripts());
        std::thread::sleep(Duration::from_millis(10));
    }
    // Once いつ is added, neither shows: each is in Anki itself (inAnki() hides いつ's)
    t.host.clear();
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("openNotes(0, ");
    assert!(!t.host.any(|s| s.starts_with("otherForms(")), "{:?}", t.host.scripts());
}

#[test]
fn no_contexts_tag_for_a_words_one_note_without_a_context() {
    let t = Test::new();
    t.import("");
    let format = CardFormat {
        context_field: "Sense".to_string(),
        ..format(&[("Word", "{expression}"), ("Sense", "")])
    };
    let anki = anki_connect(|request| match action(request) {
        "canAddNotes" => json!([false]),
        "findNotes" => json!([7]),
        "notesInfo" => note_7(&[("Word", "食べる"), ("Sense", "")]),
        _ => Value::Null,
    });
    t.cards(&format, anki, |_| panic!("no card"));
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    // Its duplicate, as without a context field
    assert_eq!(r#"cardsChecked({"0":["ANKI_ADD_AGAIN",true,"ANKI_OPEN","dup",1]})"#, t.host.last());
    assert!(!t.host.any(|s| s.starts_with("contextsTag(")));
}

#[test]
fn card_buttons_show_when_the_duplicate_check_fails_or_isnt_done() {
    let t = Test::new();
    t.import("");
    t.duplicate_checking(format(&[("Word", "{expression}")]), || {}, || panic!("Anki is gone"));
    t.session.show(&found(t.look_up("食べた")));
    t.host.wait_starting("cardsChecked(");
    assert_eq!("cardsChecked({})", t.host.last());
    // Not checked, they don't wait
    t.duplicate_checking(unchecked(&[("Word", "{expression}")]), || {}, || json!([false]));
    let found = found(t.look_up("食べた"));
    assert!(found.script.contains(r#"class=\"card icon\" id=\"card0\""#), "{}", found.script);
    assert!(found.state().duplicate_check.is_none());
}

#[test]
fn an_anki_check_for_results_already_replaced_is_dropped() {
    let t = Test::new();
    t.import("");
    let checks = Arc::new(AtomicUsize::new(0));
    let (asked, let_go) = (Arc::new(Latch::default()), Arc::new(Latch::default()));
    let (counting, asking, holding) = (checks.clone(), asked.clone(), let_go.clone());
    t.duplicate_checking(
        format(&[("Word", "{expression}")]),
        move || {
            if counting.fetch_add(1, Ordering::SeqCst) + 1 == 1 {
                asking.count_down();
                holding.wait();
            }
        },
        || json!([false]),
    );
    // The first lookup's check holds Anki while two more come: the second one's is dropped, the third one's done
    t.look_up("食べた");
    assert!(asked.wait());
    let second = found(t.look_up("猫"));
    let third = found(t.look_up("食べる"));
    let_go.count_down();
    let check = |found: &Found| found.state().duplicate_check.clone().unwrap().wait(WAIT).expect("no answer");
    assert_eq!(vec![vec![7]], check(&third).unwrap().notes);
    assert_eq!(None, check(&second));
    assert_eq!(2, checks.load(Ordering::SeqCst));
}

#[test]
fn a_card_button_tapped_again_while_the_card_is_made_cancels_it() {
    let t = Test::new();
    t.import("");
    let added = Arc::new(AtomicUsize::new(0));
    let adding = added.clone();
    let anki = anki_connect(move |request| {
        if action(request) == "addNote" {
            adding.fetch_add(1, Ordering::SeqCst);
            json!(42)
        } else {
            Value::Null
        }
    });
    // A card whose fields take until they're let go
    let (rendering, let_go) = (Arc::new(Latch::default()), Arc::new(Latch::default()));
    let (rendered_tx, rendered) = mpsc::channel::<()>();
    let rendered_tx = Mutex::new(rendered_tx);
    let (started, holding) = (rendering.clone(), let_go.clone());
    t.cards(&unchecked(&[("Word", "{expression}")]), anki, move |data| {
        started.count_down();
        holding.wait();
        let _ = rendered_tx.lock().unwrap().send(());
        word_note(data)
    });
    t.session.show(&found(t.look_up("食べた")));
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    assert!(t.host.has("setCard(0, \"ANKI_ADDING\", true, 'text')"));
    assert!(rendering.wait());
    // A long press meanwhile doesn't start another
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    assert!(t.host.card_editing.lock().unwrap().is_none());
    // Tapped again: the button is back at once, and the card never reaches Anki
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    assert_eq!("setCard(0, \"ANKI_ADD\", true, 'add')", t.host.last());
    let_go.count_down();
    assert!(rendered.recv_timeout(WAIT).is_ok());
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(0, added.load(Ordering::SeqCst));
    assert!(
        !t.host.any(|s| s.starts_with("setCard(0, \"ANKI_ADDED\"")),
        "{:?}",
        t.host.scripts()
    );
    assert_eq!(0, t.history.stats("食べる").map_or(0, |s| s.cards));
    // Tapped once more, it's added
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    assert_eq!(1, added.load(Ordering::SeqCst));
}

#[test]
fn a_long_pressed_card_button_makes_the_card_with_the_sentence_chosen() {
    let t = Test::new();
    t.import("");
    let format = unchecked(&[("Word", "{expression}")]);
    let context: Shared<Value> = shared();
    let seen = context.clone();
    t.cards(&format, adds_42(), move |data| {
        *seen.lock().unwrap() = yomitan_note_data::context(data);
        word_note(data)
    });
    t.session.show(&found(t.look_up_with("猫だ。昨日食べたよ", 5, LookUp::default())));
    // Cancelled: no card
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    let editing = card_editing(&t);
    assert_eq!(
        ("猫だ。昨日食べたよ", (3, 9), (5, 8)),
        (editing.text.as_str(), editing.sentence, editing.word)
    );
    assert_eq!("食べた", editing.word_text());
    assert_eq!(format, editing.format);
    assert!(!t.host.any(|s| s.starts_with("setCard(")));
    // Chosen: the card has it, the word where it says
    *t.host.card_edits.lock().unwrap() = Some(CardEdits::with_sentence(Some(CardSentence::new("食べた", 0))));
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    {
        let context = context.lock().unwrap();
        assert_eq!("食べた", context["sentence"]["text"]);
        assert_eq!(0, context["sentence"]["offset"]);
        assert_eq!("猫だ。昨日食べたよ", context["fullQuery"]);
    }
    // Without a sentence: an empty one, so the sentence and cloze markers are empty
    t.host.clear();
    *t.host.card_edits.lock().unwrap() = Some(CardEdits::with_sentence(Some(CardSentence::new("", 0))));
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    {
        let context = context.lock().unwrap();
        assert_eq!("", context["sentence"]["text"]);
        assert_eq!("猫だ。昨日食べたよ", context["fullQuery"]);
    }
    // A tap still cuts the sentence out around the word
    t.host.clear();
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    let context = context.lock().unwrap();
    assert_eq!("昨日食べたよ", context["sentence"]["text"]);
    assert_eq!(2, context["sentence"]["offset"]);
}

#[test]
fn a_cards_dialog_translates_and_the_card_gets_what_more_chose() {
    let t = Test::new();
    t.import("");
    let format = unchecked(&[("Word", "{expression}"), ("Hint", "{hint}"), ("Picture", "{screenshot-region}")]);
    t.set_card_format(&format);
    let requests: Shared<Vec<Value>> = shared();
    let asked = requests.clone();
    let anki = anki_connect(move |request| {
        asked.lock().unwrap().push(request.clone());
        match action(request) {
            "addNote" => json!(42),
            "storeMediaFile" => request["params"]["filename"].clone(),
            _ => Value::Null,
        }
    });
    let cards_format = format.clone();
    t.host.set_creator(move || {
        Box::new(TestCards {
            format: cards_format.clone(),
            anki: anki.clone(),
            renderer: MarkersRenderer(cards_format.fields.clone()),
        })
    });
    let screen: Arc<dyn Screenshot> = Arc::new(|_: &str, _: i32| vec![1u8]);
    *t.host.screenshots.lock().unwrap() = Screenshots::new(Some(screen.clone()), Some(screen), None, None, None);
    *t.host.translations.lock().unwrap() = Some(Arc::new(|s: &str| Ok(format!("I ate it ({s})"))));
    t.session.show(&found(t.look_up_with("猫だ。昨日食べたよ", 5, LookUp::default())));
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    // The dialog translates away from the main thread
    let (tx, rx) = mpsc::channel();
    (card_editing(&t).translate)(
        "昨日食べた".to_string(),
        Box::new(move |translated| {
            let _ = tx.send(translated);
        }),
    );
    assert_eq!(Ok("I ate it (昨日食べた)".to_string()), rx.recv_timeout(WAIT).unwrap());

    *t.host.card_edits.lock().unwrap() = Some(CardEdits {
        hint: "a hint".to_string(),
        tags: vec!["blur".to_string()],
        picture: Picture::None,
        ..Default::default()
    });
    t.handle(r#"{"type": "editCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    let requests = requests.lock().unwrap();
    let note = &requests.iter().rev().find(|r| action(r) == "addNote").unwrap()["params"]["note"];
    assert_eq!(json!({"Word": "食べる", "Hint": "a hint", "Picture": ""}), note["fields"]);
    assert_eq!(json!(["hiroi", "blur"]), note["tags"]);
    // No picture: none stored
    assert!(!requests.iter().any(|r| action(r) == "storeMediaFile"));
}

#[test]
fn a_comment_written_shows_on_the_results_and_the_next_lookups_and_goes_on_the_card() {
    let t = Test::new();
    t.import("");
    t.session.show(&found(t.look_up("食べた")));
    *t.host.edited.lock().unwrap() = Some("  ate it\nyesterday ".to_string());
    t.handle(r#"{"type": "comment", "index": 0}"#);
    assert_eq!(
        Some(("COMMENT_TITLE 食べる".to_string(), String::new())),
        t.host.editing.lock().unwrap().clone()
    );
    assert_eq!(Some("ate it\nyesterday".to_string()), t.comments.get("食べる", "たべる"));
    assert!(t.host.has("setComment(0, \"ate it\\nyesterday\")"), "{:?}", t.host.scripts());
    // The next lookup shows it, and the editor starts from it
    let found = found(t.look_up("食べる"));
    assert!(found.script.contains("ate it\\nyesterday<\\/div>"), "{}", found.script);
    t.session.show(&found);
    *t.host.edited.lock().unwrap() = None;
    t.handle(r#"{"type": "comment", "index": 0}"#);
    assert_eq!(
        Some(("COMMENT_TITLE 食べる".to_string(), "ate it\nyesterday".to_string())),
        t.host.editing.lock().unwrap().clone()
    );
    assert_eq!(
        Some("ate it\nyesterday".to_string()),
        t.comments.get("食べる", "たべる"),
        "cancelled, kept"
    );
    // The card gets it
    let comment: Shared<Option<String>> = shared();
    let seen = comment.clone();
    t.cards(&unchecked(&[("Word", "{expression}")]), adds_42(), move |data| {
        *seen.lock().unwrap() = Some(data.comment.clone());
        word_note(data)
    });
    t.handle(r#"{"type": "addCard", "index": 0}"#);
    t.host.wait_starting("setCard(0, \"ANKI_ADDED\"");
    assert_eq!(Some("ate it\nyesterday".to_string()), comment.lock().unwrap().clone());
}

#[test]
fn a_comment_changed_in_results_from_a_definition_is_shown_on_the_way_back() {
    let t = Test::new();
    t.import("");
    // 猫 looked up from a definition of 猫's results
    t.session.show(&found(t.look_up("猫")));
    t.handle(r#"{"type": "lookUpIn", "text": "猫を見る", "offset": 0}"#);
    t.host.wait_starting("backBar(");
    *t.host.edited.lock().unwrap() = Some("cat".to_string());
    t.handle(r#"{"type": "comment", "index": 0}"#);
    assert_eq!(Some("cat".to_string()), t.comments.get("猫", "ねこ"));
    t.host.clear();
    assert!(t.session.back());
    assert!(t.host.has("setComment(0, \"cat\")"), "{:?}", t.host.scripts());
}

#[test]
fn says_why_there_are_no_results() {
    let t = Test::new();
    assert_eq!("NO_DICTIONARIES", message(t.look_up("猫")));
    t.import("");
    assert_eq!("NO_MATCH", message(t.look_up("犬")));
}

#[test]
fn a_word_in_a_definition_shows_in_place_of_the_results_with_a_bar_back() {
    let t = Test::new();
    t.import("");
    t.session.show(&found(t.look_up("食べた")));
    t.handle(r#"{"type": "lookUpIn", "text": "猫を見る", "offset": 0}"#);
    t.host.wait_starting("backBar(");
    assert!(t.host.has("pushResults()"));
    assert!(t.host.has("backBar(\"食べる\")"));
    assert!(t.session.back());
    assert!(t.host.has("popResults()"));
    assert!(!t.session.back());
}

#[test]
fn the_chosen_tab_is_kept_for_the_next_results() {
    let t = Test::new();
    t.handle(r#"{"type": "selectTab", "tab": "EN"}"#);
    assert_eq!("EN", t.settings().last_tab());
    // What isn't a message is left alone
    t.handle("selectTab");
    t.handle(r#"{"type": "nothing"}"#);
    assert_eq!("EN", t.settings().last_tab());
}

// ---- Of my own --------------------------------------------------------------------------------

#[test]
fn a_definitions_offset_from_the_page_counts_utf16_units() {
    let t = Test::new();
    t.import("");
    t.session.show(&found(t.look_up("食べた")));
    t.host.clear();
    // 𠮟 is two UTF-16 units: the page's offset 3 is 猫
    t.handle(r#"{"type": "lookUpIn", "text": "𠮟る猫", "offset": 3}"#);
    t.host.wait_starting("backBar(");
    assert!(
        t.host.any(|s| s.starts_with("showResults(") && s.contains("ねこ")),
        "{:?}",
        t.host.scripts()
    );
}

#[test]
fn idle_waits_for_the_workers() {
    let t = Test::new();
    t.import("");
    let (tx, rx) = mpsc::channel();
    t.session.parse("猫が食べた", move |words| {
        let _ = tx.send(words);
    });
    t.runtime.handle.block_on(t.session.idle());
    let words = rx.try_recv().expect("parsed by then");
    let texts: Vec<String> = words.iter().map(|w| w.iter().map(|s| s.text.as_str()).collect()).collect();
    assert_eq!(vec!["猫", "が", "食べた"], texts);
}

#[test]
fn answers_wait_and_addresses_split_as_java_does() {
    assert_eq!(Some("127.0.0.1".to_string()), uri_host("http://127.0.0.1:8765"));
    assert_eq!(Some("localhost".to_string()), uri_host("http://user@localhost/x"));
    assert_eq!(Some("[::1]".to_string()), uri_host("http://[::1]:8765"));
    assert_eq!(None, uri_host("127.0.0.1:8765"));
    assert_eq!("/a/b.png", uri_path("https://example.com/a/b.png?x=1#y"));
    let pending = Pending::new();
    assert_eq!(None, pending.get());
    let told: Shared<Vec<i32>> = shared();
    let tell = told.clone();
    pending.then(move |v| tell.lock().unwrap().push(*v));
    pending.complete(3);
    pending.complete(4);
    assert_eq!(Some(3), pending.wait(WAIT));
    assert_eq!(vec![3], *told.lock().unwrap());
}

#[test]
fn a_kanjis_more_words_come_when_its_card_asks() {
    let t = Test::new();
    let words: Vec<String> = (1..=14).map(|i| format!(r#"["{}猫","","","",0,["cat {i:02}"],{i},""]"#, "子".repeat(i))).collect();
    let zip = t.zip(
        "words.zip",
        &[
            ("index.json", r#"{"title":"Cats","revision":"1","format":3}"#),
            ("term_bank_1.json", &format!("[{}]", words.join(","))),
        ],
    );
    t.dictionaries.import(&zip, &mut |_| {}).unwrap();
    // The shortest first without a frequency list, without the one the card has already
    t.handle(r#"{"type":"moreWords","character":"猫","listed":["子猫"],"from":0}"#);
    t.host.wait_starting("setMoreWords(\"猫\", 0, ");
    assert!(t.host.any(|s| s.contains("子子猫") && s.contains("data-from=\\\"12\\\"") && !s.contains(">子猫<")), "{:?}", t.host.scripts());
    t.handle(r#"{"type":"moreWords","character":"猫","listed":["子猫"],"from":12}"#);
    t.host.wait_for(|s| s.starts_with("setMoreWords(\"猫\", 12, ") && s.contains(&"子".repeat(14)) && !s.contains("button"));
    // For its cue in writing practice: a few at a time, each with its reading and what it means in short
    let examples = |kanji: &str, from: usize, limit: usize| {
        let (tx, rx) = mpsc::channel();
        t.session.example_words(kanji, from, limit, move |words, next| {
            let _ = tx.send((words, next));
        });
        rx.recv_timeout(WAIT).unwrap()
    };
    let (words, next) = examples("猫", 0, 3);
    assert_eq!(vec!["子猫", "子子猫", "子子子猫"], words.iter().map(|w| w.word.as_str()).collect::<Vec<_>>());
    assert_eq!("cat 01", words[0].means);
    assert_eq!(Some(3), next);
    let (words, next) = examples("猫", 3, 100);
    assert_eq!((11, "子子子子猫", None), (words.len(), words[0].word.as_str(), next));
    assert_eq!((Vec::new(), None), examples("犬", 0, 3));
    // Where its reading has the kanji's, by the kanji dictionary
    let readings = t.zip(
        "readings.zip",
        &[
            ("index.json", r#"{"title":"Readings","revision":"1","format":3}"#),
            ("term_bank_1.json", r#"[["勉強","べんきょう","","",0,["study"],1,""]]"#),
            ("kanji_bank_1.json", r#"[["勉","ベン","","",["exert"],{}],["強","キョウ","つよ.い","",["strong"],{}]]"#),
        ],
    );
    t.dictionaries.import(&readings, &mut |_| {}).unwrap();
    assert_eq!(vec![(2, 5)], examples("強", 0, 3).0[0].read);
    // None: the page takes the row out
    t.handle(r#"{"type":"moreWords","character":"犬","listed":[],"from":0}"#);
    t.host.wait_for(|s| s == r#"setMoreWords("犬", 0, "")"#);
}

#[test]
fn a_kanjis_strokes_offer_practice_where_its_listened_for_and_its_cue_says_what_it_is() {
    let t = Test::new();
    let zip = t.zip(
        "kanji.zip",
        &[
            ("index.json", r#"{"title":"Kanji","revision":"1","format":3}"#),
            ("kanji_bank_1.json", r#"[["猫","ビョウ","ねこ","",["cat"],{}]]"#),
        ],
    );
    t.dictionaries.import(&zip, &mut |_| {}).unwrap();
    // Without a listener, as on the desktop: no ✎
    t.handle(r#"{"type":"kanjiStrokes","character":"猫"}"#);
    t.host.wait_starting("setStrokes(");
    assert!(t.host.any(|s| s.starts_with("setStrokes(") && s.ends_with(", false)")));
    let told = Arc::new(Mutex::new(Vec::new()));
    let to = told.clone();
    t.session.set_on_practise(Some(move |k: &str| to.lock().unwrap().push(k.to_string())));
    t.host.clear();
    t.handle(r#"{"type":"kanjiStrokes","character":"猫"}"#);
    t.host.wait_for(|s| s.starts_with("setStrokes(") && s.ends_with(", true)"));
    t.handle(r#"{"type":"practise","character":"猫"}"#);
    assert_eq!(vec!["猫".to_string()], *told.lock().unwrap());
    // What the cue says of it, without it
    let (tx, rx) = mpsc::channel();
    t.session.kanji_brief("猫", move |b| {
        let _ = tx.send(b);
    });
    let brief = rx.recv_timeout(WAIT).unwrap();
    assert_eq!(
        KanjiBrief {
            meanings: vec!["cat".into()],
            on: vec!["ビョウ".into()],
            kun: vec!["ねこ".into()]
        },
        brief
    );
    let (tx, rx) = mpsc::channel();
    t.session.kanji_brief("犬", move |b| {
        let _ = tx.send(b);
    });
    assert_eq!(KanjiBrief::default(), rx.recv_timeout(WAIT).unwrap());
}
