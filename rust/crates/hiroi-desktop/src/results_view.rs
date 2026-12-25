//! The results of a [LookupSession] in a web view of their own (core's results page,
//! [ResultsHtml::shell](hiroi_core::results_html::ResultsHtml::shell), served under
//! [Policy::Results]): the session's host and the page's bridge to it, as the Kotlin app's
//! ResultsView.kt (and the phone's DictionaryLookup). The overlay puts the web view beside the
//! block looked up in; later the search page.
//!
//! The host ([Host]) is called from any thread: what touches GTK goes to GTK's main context
//! (`MainContext::invoke`, which runs it at once when called there), finding this view by its
//! number in a registry kept on that thread, so nothing of GTK's crosses threads.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use gtk::glib;
use gtk::prelude::*;
use hiroi_core::anki::anki_backend::AnkiBackend;
use hiroi_core::anki::anki_connect::{AnkiConnect, HttpTransport, TIMEOUT};
use hiroi_core::anki::anki_settings::AnkiSettings;
use hiroi_core::anki::card_creator::{BoxFuture, CardCreator, Screenshots};
use hiroi_core::anki::card_edits::{CardEditing, CardEdits};
use hiroi_core::anki::furigana::Segment;
use hiroi_core::anki::yomitan_renderer::YomitanRenderer;
use hiroi_core::audio::audio_settings::AudioSettings;
use hiroi_core::audio::word_audio::{AudioSource, audio_http};
use hiroi_core::dictionary::dictionary_settings::DictionarySettings;
use hiroi_core::dictionary::translator::DictionaryStore;
use hiroi_core::lookup_session::{
    AnkiAsk, Cards, Found, LookUp, Lookup, LookupHost, LookupSession, LookupText, MainAction, SessionParts, TextArg,
};
use hiroi_core::results_html::WordRule;
use webkit6::prelude::*;

use crate::anki_templates::Templates;
use crate::translations::{self, Purpose};
use crate::web::{Page, Picture, Policy};
use crate::{audio, desktop, dialogs, images, marks, runtime, self_test, texts, theme};

/// What the results page gets before its own script: the `Hiroi` object its `hiroi(message)`
/// posts to (the phone's JavaScript interface), and a message once what's shown is painted
pub const BRIDGE: &str = "window.Hiroi = { post(message) { window.webkit.messageHandlers.hiroi.postMessage(String(message)); } };\n\
    window.hiroiPainted = function (n) { requestAnimationFrame(function () { requestAnimationFrame(function () { \
    Hiroi.post(JSON.stringify({ type: 'hiroiPainted', n: n })); }); }); };";

/// What the main thread side of a view does for its host
struct Ui {
    page: Page,
    window: glib::WeakRef<gtk::Window>,
    toast: Box<dyn Fn(&str)>,
}

thread_local! {
    static VIEWS: RefCell<HashMap<u64, Weak<Ui>>> = RefCell::default();
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// Runs `action` on GTK's thread with view `id`'s side, if it's still there; false if it isn't
fn with_ui(id: u64, action: impl FnOnce(&Ui) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        if let Some(ui) = VIEWS.with_borrow(|it| it.get(&id).and_then(Weak::upgrade)) {
            action(&ui);
        }
    });
}

pub struct ResultsView {
    pub page: Page,
    pub session: LookupSession,
    /// A second session for the word under the mouse in short ([ResultsView::look_up_brief]),
    /// without a page, so it doesn't take the place of the lookup the results show (their Back,
    /// their Anki buttons); made when first needed
    brief: RefCell<Option<LookupSession>>,
    host: Arc<Host>,
    id: u64,
    _ui: Rc<Ui>,
    _shell: Picture,
    painted: Cell<u64>,
}

impl ResultsView {
    /// Results whose dialogs go over `window`; `toast` shows a short notice
    pub fn new(window: &gtk::Window, toast: impl Fn(&str) + 'static) -> Rc<ResultsView> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let host = Arc::new(Host {
            id,
            closed: Arc::new(AtomicBool::new(false)),
            screenshots: Mutex::default(),
            clipboard: Mutex::default(),
            scripts: true,
        });
        let audio_store = desktop::preferences("audio");
        let word_audio = AudioSettings::new(&*audio_store).word_audio(audio_http(), || None);
        let colors = theme::result_colors();
        let background = gtk::gdk::RGBA::parse(colors.background.as_str()).unwrap_or(gtk::gdk::RGBA::WHITE);
        let parts = SessionParts {
            history: Some(desktop::history()),
            comments: Some(desktop::comments()),
            zone: desktop::zone(),
            ..SessionParts::new(
                host.clone(),
                desktop::dictionaries(),
                desktop::preferences("dictionaries"),
                desktop::anki(),
                audio_store,
                Arc::new(word_audio),
                colors,
            )
        };
        let session = LookupSession::new(parts, runtime::runtime().handle().clone());
        let page = Page::with_script(Some(BRIDGE));
        // Not white while the page loads, in the dark
        page.view.set_background_color(&background);
        // One page for all results, which each lookup's script fills
        let shell = Picture::page(session.html().shell(), Policy::Results);
        page.view.load_uri(&shell.url());
        let ui = Rc::new(Ui {
            page: page.clone(),
            window: window.downgrade(),
            toast: Box::new(toast),
        });
        VIEWS.with_borrow_mut(|it| it.insert(id, Rc::downgrade(&ui)));
        let view = Rc::new(ResultsView {
            page,
            session,
            brief: RefCell::default(),
            host,
            id,
            _ui: ui,
            _shell: shell,
            painted: Cell::new(0),
        });
        let weak = Rc::downgrade(&view);
        view.page.on_text(move |message| {
            if let Some(view) = weak.upgrade() {
                view.received(&message);
            }
        });
        view.read_clipboard();
        view
    }

    /// What the page sends ([hiroi_core::results_html]'s hiroi()), handed to the session
    fn received(&self, message: &str) {
        if self.host.closed.load(Ordering::SeqCst) || message.contains("\"swipe\"") {
            return;
        }
        if message.contains("\"hiroiPainted\"") {
            self_test::note(self_test::Event::ResultsPainted);
            return;
        }
        self.session.handle(message);
    }

    /// The clipboard's text for {clipboard-text}, read now (GTK reads it only asynchronously)
    fn read_clipboard(&self) {
        let Some(display) = gtk::gdk::Display::default() else { return };
        let host = self.host.clone();
        glib::spawn_future_local(async move {
            if let Ok(Some(text)) = display.clipboard().read_text_future().await {
                *host.clipboard.lock().unwrap_or_else(|it| it.into_inner()) = Some(text.to_string());
            }
        });
    }

    /// Looks up the word at `offset` (a char index) of `text`; `screen` tells one screen from another
    pub fn look_up(&self, text: &str, offset: usize, screen: Option<u64>, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        self.read_clipboard();
        self.session.look_up(
            text,
            offset,
            LookUp {
                screen,
                ..Default::default()
            },
            on_result,
        );
    }

    /// Looks `text` up from `offset` on, or the words it's the start of if nothing else is found
    /// (the search page's Japanese)
    pub fn look_up_completing(&self, text: &str, offset: usize, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        self.read_clipboard();
        self.session.look_up_completing(text, offset, on_result);
    }

    /// A search in romaji or a meaning; `kana` the romaji as kana
    pub fn look_up_latin(&self, query: &str, kana: Option<&str>, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        self.read_clipboard();
        self.session.look_up_latin(query, kana, true, on_result);
    }

    pub fn look_up_kanji(&self, character: &str, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        self.read_clipboard();
        self.session.look_up_kanji(character, on_result);
    }

    /// Only the word `expression` read `reading` (a tile's)
    pub fn look_up_word(&self, expression: &str, reading: &str, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        self.read_clipboard();
        self.session.look_up_word(expression, reading, on_result);
    }

    pub fn words_with(&self, kanji: &str, limit: usize, on_result: impl FnOnce(Vec<(String, String)>) + Send + 'static) {
        self.session.words_with(kanji, limit, on_result);
    }

    /// Back from a word looked up in a definition; false if there's none to go back from
    pub fn back(&self) -> bool {
        self.session.back()
    }

    /// How far the results are scrolled, in CSS pixels
    pub async fn scroll_y(&self) -> i32 {
        self.page
            .eval("Math.round(window.scrollY)")
            .await
            .ok()
            .and_then(|it| it.trim().parse::<f64>().ok())
            .map_or(0, |it| it as i32)
    }

    pub fn scroll_to(&self, y: i32) {
        self.page.run(&format!("returnTo({y})"));
    }

    /// Shows `found` in the page, and notes once it's painted
    pub fn show(&self, found: &Arc<Found>) {
        self.session.show(found);
        let n = self.painted.get() + 1;
        self.painted.set(n);
        self.page.run(&format!("hiroiPainted({n})"));
    }

    /// `text` in words with their readings, for the furigana and brackets over the screen
    pub fn parse(&self, text: &str, on_result: impl FnOnce(Vec<Vec<Segment>>) + Send + 'static) {
        self.session.parse(text, on_result);
    }

    pub fn cancel(&self) {
        self.session.cancel();
    }

    /// The word at `offset` in `text`, for showing it in short (core's ResultBrief); not counted
    /// as looked up (the brief's session has no history)
    pub fn look_up_brief(&self, text: &str, offset: usize, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        if self.host.closed.load(Ordering::SeqCst) {
            return;
        }
        let mut brief = self.brief.borrow_mut();
        let session = brief.get_or_insert_with(|| {
            let host = Arc::new(Host {
                id: self.id,
                closed: self.host.closed.clone(),
                screenshots: Mutex::default(),
                clipboard: Mutex::default(),
                scripts: false,
            });
            let audio_store = desktop::preferences("audio");
            let word_audio = AudioSettings::new(&*audio_store).word_audio(audio_http(), || None);
            let parts = SessionParts {
                zone: desktop::zone(),
                ..SessionParts::new(
                    host,
                    desktop::dictionaries(),
                    desktop::preferences("dictionaries"),
                    desktop::anki(),
                    audio_store,
                    Arc::new(word_audio),
                    theme::result_colors(),
                )
            };
            LookupSession::new(parts, runtime::runtime().handle().clone())
        });
        session.look_up(text, offset, LookUp::default(), on_result);
    }

    pub fn cancel_brief(&self) {
        if let Some(session) = self.brief.borrow().as_ref() {
            session.cancel();
        }
    }

    /// What a card's {screenshot}… get from now on
    pub fn set_screenshots(&self, screenshots: Screenshots) {
        *self.host.screenshots.lock().unwrap_or_else(|it| it.into_inner()) = screenshots;
    }

    pub fn close(&self) {
        if self.host.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.session.close();
        if let Some(brief) = self.brief.borrow().as_ref() {
            brief.close();
        }
        VIEWS.with_borrow_mut(|it| it.remove(&self.id));
    }
}

impl Drop for ResultsView {
    fn drop(&mut self) {
        self.close();
    }
}

/// The session's host, on any thread
struct Host {
    id: u64,
    closed: Arc<AtomicBool>,
    screenshots: Mutex<Screenshots>,
    clipboard: Mutex<Option<String>>,
    /// Whether its scripts go to the page: not the word in short's session's, which has none
    scripts: bool,
}

impl LookupHost for Host {
    fn on_main(&self, action: MainAction) {
        let closed = self.closed.clone();
        glib::MainContext::default().invoke(move || {
            if !closed.load(Ordering::SeqCst) {
                action();
            }
        });
    }

    fn on_main_or(&self, action: MainAction, gone: MainAction) {
        let closed = self.closed.clone();
        glib::MainContext::default().invoke(move || if closed.load(Ordering::SeqCst) { gone() } else { action() });
    }

    fn run_script(&self, script: &str) {
        if !self.scripts {
            return;
        }
        let script = script.to_owned();
        with_ui(self.id, move |ui| ui.page.run(&script));
    }

    fn text(&self, text: LookupText, args: &[TextArg]) -> String {
        texts::lookup(text, args)
    }

    fn toast(&self, text: &str) {
        let text = text.to_owned();
        with_ui(self.id, move |ui| (ui.toast)(&text));
    }

    fn message(&self, text: &str) {
        let text = text.to_owned();
        with_ui(self.id, move |ui| dialogs::message(ui.window.upgrade().as_ref(), &text));
    }

    /// Over the overlay while it's open; after, only the log has it (as the Kotlin app, whose
    /// toast went with the overlay)
    fn notice(&self, text: &str) {
        log::info!("{text}");
        self.toast(text);
    }

    fn log(&self, message: &str, error: Option<&str>) {
        match error {
            Some(error) => log::warn!("{message}: {error}"),
            None => log::info!("{message}"),
        }
    }

    fn document_title(&self) -> String {
        String::new()
    }

    fn selection(&self) -> String {
        String::new()
    }

    fn page_url(&self) -> String {
        String::new()
    }

    fn playback_time(&self) -> String {
        String::new()
    }

    fn hiroi_version(&self) -> String {
        desktop::version()
    }

    fn screenshots(&self) -> Screenshots {
        self.screenshots.lock().unwrap_or_else(|it| it.into_inner()).clone()
    }

    fn translate(&self, sentence: String) -> BoxFuture<'static, Result<String, String>> {
        Box::pin(async move { translate_sentence(&sentence).await })
    }

    fn card_creator(&self, clipboard: Option<String>) -> io::Result<Box<dyn Cards + '_>> {
        card_creator(clipboard)
    }

    fn anki_client(&self) -> io::Result<Box<dyn AnkiAsk + '_>> {
        let store = desktop::anki();
        Ok(Box::new(AnkiSettings::new(&*store).anki_connect(TIMEOUT)))
    }

    fn clipboard_text(&self) -> Option<String> {
        self.clipboard.lock().unwrap_or_else(|it| it.into_inner()).clone()
    }

    /// Desktop Anki's browser, through AnkiConnect (called in spawn_blocking: it may block)
    fn browse_in_local_anki(&self, query: &str, _note: i64) -> bool {
        let store = desktop::anki();
        let anki = AnkiSettings::new(&*store).anki_connect(TIMEOUT);
        runtime::runtime()
            .handle()
            .block_on(async { AnkiBackend::gui_browse(&anki, query).await.is_ok() })
    }

    fn deck_words(&self, kanji: &str) -> Vec<(String, i32)> {
        let stores = marks::Stores::active();
        let settings = stores.settings();
        let Some(deck) = marks::deck_kanji(&settings) else {
            return Vec::new();
        };
        let colors = settings.mark_colors();
        deck.words(kanji)
            .iter()
            .filter_map(|word| colors.get(&word.rule).map(|color| (word.word.clone(), *color)))
            .collect()
    }

    fn kanji_rule(&self, kanji: &str) -> Option<(String, i32)> {
        let stores = marks::Stores::active();
        let settings = stores.settings();
        let rule = marks::deck_kanji(&settings)?.rule(kanji)?.to_owned();
        settings
            .rules()
            .into_iter()
            .find(|it| it.id == rule && it.enabled)
            .map(|it| (it.name.clone(), it.argb()))
    }

    fn word_rule(&self, word: &str) -> Option<WordRule> {
        let stores = marks::Stores::active();
        let settings = stores.settings();
        if !settings.enabled() {
            return None;
        }
        let found = marks::rule(&settings, word)?;
        Some(WordRule {
            note: Some(found.spelling.clone()).filter(|it| it != word && found.form_of.is_none()),
            memory: found.memory.filter(|_| settings.memory_levels()),
            form_of: found.form_of.clone(),
            ..WordRule::new(found.rule.name.clone(), found.rule.argb(), found.rule.query.clone())
        })
    }

    fn play(&self, audio: Vec<u8>, volume: i32) {
        audio::play(audio, volume);
    }

    fn speak(&self, text: &str, volume: i32, on_failure: MainAction) {
        audio::speak(text, volume, on_failure);
    }

    fn play_fallback(&self, sound: &str, volume: i32) {
        audio::play_fallback(sound, volume);
    }

    fn audio_source_label(&self, source: &AudioSource) -> String {
        audio_source_label(source)
    }

    fn choose(&self, title: &str, items: Vec<String>, on_chosen: Box<dyn FnOnce(usize) + Send>) {
        let title = title.to_owned();
        with_ui(self.id, move |ui| {
            dialogs::choose(ui.window.upgrade().as_ref(), &title, &items, on_chosen)
        });
    }

    fn edit_text(&self, title: &str, text: &str, hint: &str, on_done: Box<dyn FnOnce(String) + Send>) {
        let (title, text, hint) = (title.to_owned(), text.to_owned(), hint.to_owned());
        with_ui(self.id, move |ui| {
            dialogs::edit_text(ui.window.upgrade().as_ref(), &title, &text, &hint, on_done)
        });
    }

    fn edit_card(&self, editing: CardEditing, on_done: Box<dyn FnOnce(CardEdits) + Send>) {
        with_ui(self.id, move |ui| {
            dialogs::edit_card(ui.window.upgrade().as_ref(), editing, on_done)
        });
    }
}

pub fn audio_source_label(source: &AudioSource) -> String {
    let name = texts::get(
        match source.type_.as_str() {
            "jpod101" => "audio_jpod101",
            "language-pod-101" => "audio_language_pod101",
            "jisho" => "audio_jisho",
            "lingua-libre" => "audio_lingua_libre",
            "wiktionary" => "audio_wiktionary",
            "local" => "audio_local",
            "custom" => "audio_custom",
            "custom-json" => "audio_custom_json",
            "text-to-speech" => "audio_tts",
            _ => "audio_tts_reading",
        },
        &[],
    );
    if source.url.is_empty() {
        name
    } else {
        format!("{name}: {}", source.url)
    }
}

/// AnkiConnect at an address with a key, the same one for every card creator, so that they ask
/// it one request at a time as the Kotlin's single client did. One per address the settings have
/// had, a few at most.
fn anki_connect(url: &str, key: &str) -> Arc<AnkiConnect<HttpTransport>> {
    static CLIENTS: LazyLock<Mutex<HashMap<(String, String), Arc<AnkiConnect<HttpTransport>>>>> = LazyLock::new(Mutex::default);
    let mut clients = CLIENTS.lock().unwrap_or_else(|it| it.into_inner());
    clients
        .entry((url.to_owned(), key.to_owned()))
        .or_insert_with(|| Arc::new(AnkiConnect::new(url, (!key.is_empty()).then_some(key), TIMEOUT)))
        .clone()
}

/// The card creator with the user's settings, Yomitan's templates in a hidden web view
/// ([crate::anki_templates]), as the Kotlin's `ResultsView.cardCreator`
pub fn card_creator(clipboard: Option<String>) -> io::Result<Box<dyn Cards>> {
    let anki_store = desktop::anki();
    let settings = AnkiSettings::new(&*anki_store);
    if settings.anki_droid() {
        return Err(io::Error::other(
            "AnkiDroid is only on the phone: choose AnkiConnect in Anki's settings",
        ));
    }
    let client = anki_connect(&settings.url(), &settings.api_key());
    let db = desktop::dictionaries();
    let dictionary_store = desktop::preferences("dictionaries");
    let renderer = YomitanRenderer::new(db.clone(), &DictionarySettings::new(&*dictionary_store), &settings, Templates);
    let audio_store = desktop::preferences("audio");
    let audio = AudioSettings::new(&*audio_store);
    let styles = desktop::note_type_styles();
    let creator = CardCreator::new(settings.card_format(), client, renderer, audio.word_audio(audio_http(), || None))
        .with_word_audio(settings.word_audio())
        .with_clipboard(move || clipboard.clone())
        .with_dictionary_media(move |dictionary, path| db.find_media(dictionary, path))
        .with_audio_sources(audio.sources())
        .with_screenshot_format(
            images::screenshot_format(&settings.screenshot_format()),
            settings.screenshot_quality(),
        )
        .with_styles(settings.dedup_styles().then_some(styles), settings.update_note_type_css());
    Ok(Box::new(creator))
}

/// `sentence` by the translation settings' services, the first that has a translation: the
/// results' and a card's ({sentence-translation}), a block's in the overlay's panel
pub async fn translate_sentence(sentence: &str) -> Result<String, String> {
    translations::translate(sentence, Purpose::Single).await.map(|it| it.text)
}
