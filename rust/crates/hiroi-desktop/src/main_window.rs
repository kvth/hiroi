//! Hiroi's window, as the Kotlin app's MainWindow.kt: Search, Kanji, the Dictionaries, Anki, Marks,
//! the Screen (how it's read, the shortcut, pictures) and Settings (results, Tatoeba's sentences,
//! audio, translation, profiles, a backup to or from the phone). Closing it leaves Hiroi running
//! for the shortcut.
//!
//! The window is one page (main.html, Preact + htm, its modules in assets/) with web views laid
//! over it where its slots are: the search's results ([ResultsView], core's results page), and the
//! kanji page's grid or radicals and their card ([KanjiPane]). The page and Rust talk in the
//! messages of [crate::main_messages]: its questions get answers here ([MainWindow::answer]),
//! which do what the Kotlin's buttons and fields do.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use hiroi_core::anki::anki_backend::AnkiBackend;
use hiroi_core::anki::anki_connect::TIMEOUT;
use hiroi_core::anki::anki_settings::AnkiSettings;
use hiroi_core::audio::audio_settings::AudioSettings;
use hiroi_core::audio::word_audio::{self, AudioSource};
use hiroi_core::dictionary::dictionary_db::{DictionaryProblem, Progress};
use hiroi_core::dictionary::dictionary_info::DictionaryInfo;
use hiroi_core::dictionary::dictionary_settings::DictionarySettings;
use hiroi_core::japanese::{japanese, romaji};
use hiroi_core::lookup_session::{Lookup, TextArg};
use hiroi_core::marks::mark_settings::MarkRule;
use hiroi_core::search_steps::{SearchSteps, Step};
use hiroi_core::settings::key_value_store::{KeyValueStore, StringSet};
use hiroi_core::settings::profiles::{self, Profiles, active_profile};
use hiroi_core::share::share_target;
use hiroi_core::settings::settings_archive;
use hiroi_core::settings::settings_backup;
use hiroi_core::translation::translation_service::{self, TargetLanguage, TranslationService};
use hiroi_core::translation::translation_settings::TranslationSettings;
use serde_json::{Value as Json, json};
use webkit6::WebView;
use webkit6::prelude::*;

use crate::kanji_pane::KanjiPane;
use crate::main_messages::{Ask, Files, Message, Push, Rect, Rule, Source};
use crate::results_view::ResultsView;
use crate::self_test::{self, Event};
use crate::web::{Page, Reply};
use crate::paths::HostCommand;
use crate::{
    active_app, desktop, dictionary_import, marks, offline_examples, offline_translation, overlay, paths, runtime, screen_grabber, settings_import,
    settings_pages, share_targets, texts,
};

/// What the window asks the app for
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Capture,
    /// Pictures or saved screens, each in an overlay
    Open(Vec<PathBuf>),
    Quit,
    /// The profile in use changed: the window opens again with its settings
    ReopenWindow,
}

/// A new note type's fields, by name, as Yomitan fills them by default
const DEFAULT_FIELDS: [(&str, &str); 10] = [
    ("Expression", "{expression}"),
    ("Word", "{expression}"),
    ("Front", "{expression}"),
    ("Reading", "{furigana-plain}"),
    ("Meaning", "{glossary}"),
    ("Glossary", "{glossary}"),
    ("Back", "{glossary}"),
    ("Sentence", "{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}"),
    ("Audio", "{audio}"),
    ("Picture", "{screenshot}"),
];

/// The translation services offered here: Firefox's models and LFM2 where this build has them
/// (LFM2 where the processor runs it), and the online ones; the phone's "app" (a translation app)
/// stays in the settings, for a backup going back to the phone
fn translation_types() -> Vec<&'static str> {
    let mut types = Vec::new();
    if offline_translation::firefox_built() {
        types.push("firefox");
    }
    if offline_translation::lfm2_unavailable().is_none() {
        types.push("lfm2");
    }
    types.extend(["deepl", "libretranslate", "custom"]);
    types
}

const PHONE_ONLY: &str = "app";

/// The languages the translation settings translate into, the first one first
fn translation_targets() -> Vec<String> {
    TranslationSettings::new(&*desktop::preferences("translation")).targets()
}

/// The toast's look, GTK's (it's over the web views)
const TOAST_CSS: &str = "label.hiroi-toast { background-color: rgba(30, 30, 34, 0.88); color: white; \
    font-size: 15px; padding: 8px 16px; border-radius: 18px; }";

thread_local! {
    static WINDOWS: RefCell<HashMap<u64, Weak<MainWindow>>> = RefCell::default();
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// Runs `action` on GTK's thread with window `id`, if it's still there
fn with_window(id: u64, action: impl FnOnce(&Rc<MainWindow>) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        if let Some(window) = WINDOWS.with_borrow(|it| it.get(&id).and_then(Weak::upgrade)) {
            action(&window);
        }
    });
}

fn text_of(name: &str, arg: String) -> String {
    texts::get(name, &[TextArg::Text(arg)])
}

pub struct MainWindow {
    id: u64,
    window: gtk::Window,
    pub page: Page,
    stack: gtk::Overlay,
    toast: gtk::Label,
    toast_timer: RefCell<Option<glib::SourceId>>,
    pub results: Rc<ResultsView>,
    steps: RefCell<SearchSteps>,
    kanji: RefCell<Option<Rc<KanjiPane>>>,
    /// The tab the page shows
    tab: RefCell<String>,
    slots: RefCell<HashMap<String, Rect>>,
    /// Where each web view over the page goes now, by its widget name ([place])
    placed: Rc<RefCell<HashMap<String, Rect>>>,
    actions: Rc<dyn Fn(Action)>,
    told_still_running: Cell<bool>,
    working: Cell<bool>,
    examples_listener: Cell<u64>,
    models_listener: Cell<u64>,
    /// The window's settings are the profile in use's (the default one), also while an overlay for another app's is open
    profile_use: active_profile::Use,
    closed: Cell<bool>,
}

impl MainWindow {
    pub fn new(app: &gtk::Application, actions: impl Fn(Action) + 'static) -> Rc<MainWindow> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let profile_use = active_profile::use_profile(Profiles::new(&*desktop::profiles_store()).default());
        let page = Page::new();
        let colors = crate::theme::result_colors();
        if let Ok(background) = gdk::RGBA::parse(colors.background.as_str()) {
            page.view.set_background_color(&background);
        }
        let stack = gtk::Overlay::new();
        stack.set_child(Some(&page.view));
        let window = gtk::Window::builder()
            .application(app)
            .title("Hiroi")
            .icon_name(crate::hiroi_app::APP_ID)
            .default_width(1000)
            .default_height(760)
            .hide_on_close(true)
            .child(&stack)
            .build();
        let results = ResultsView::new(&window, move |text| {
            let text = text.to_owned();
            with_window(id, move |window| window.show_toast(&text));
        });
        overlaid(&stack, &results.page.view, "search");
        let toast = gtk::Label::new(None);
        toast.add_css_class("hiroi-toast");
        toast.set_halign(gtk::Align::Center);
        toast.set_valign(gtk::Align::End);
        toast.set_margin_bottom(32);
        toast.set_wrap(true);
        toast.set_visible(false);
        toast.set_can_target(false);
        stack.add_overlay(&toast);
        style_toast();
        // The web views get exactly their slots (their natural size may be wider: the radicals')
        let placed: Rc<RefCell<HashMap<String, Rect>>> = Rc::default();
        let rects = placed.clone();
        stack.connect_get_child_position(move |_, widget| {
            let rect = *rects.borrow().get(widget.widget_name().as_str())?;
            Some(gdk::Rectangle::new(rect.left.max(0), rect.top.max(0), rect.width, rect.height))
        });
        let main_window = Rc::new(MainWindow {
            id,
            window,
            page,
            stack,
            toast,
            toast_timer: RefCell::default(),
            results,
            steps: RefCell::new(SearchSteps::new(100)),
            kanji: RefCell::default(),
            tab: RefCell::new("search".into()),
            slots: RefCell::default(),
            placed,
            actions: Rc::new(actions),
            told_still_running: Cell::new(false),
            working: Cell::new(false),
            examples_listener: Cell::new(0),
            models_listener: Cell::new(0),
            profile_use,
            closed: Cell::new(false),
        });
        WINDOWS.with_borrow_mut(|it| it.insert(id, Rc::downgrade(&main_window)));
        main_window.connect();
        main_window.page.load("main.html");
        main_window
    }

    /// The page's messages and questions, the window's keys, drops and closing
    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            if window.is_active()
                && let Some(main) = weak.upgrade()
                && !main.closed.get()
            {
                main.profile_use.resume();
            }
        });
        let weak = Rc::downgrade(self);
        self.page.on_message(move |message| {
            if let Some(window) = weak.upgrade() {
                window.received(message);
            }
        });
        let weak = Rc::downgrade(self);
        self.page.on_ask(move |ask, reply| {
            if let Some(window) = weak.upgrade() {
                window.answer(ask, reply);
            }
        });
        // A tile's tap searches its word, only it, as on the phone
        let id = self.id;
        self.results.session.set_on_tile_search(Some(move |expression: &str, reading: &str| {
            let (expression, reading) = (expression.to_owned(), reading.to_owned());
            with_window(id, move |window| window.search_word(&expression, &reading));
        }));
        // Alt+← and the mouse's back button go back, whichever view has the focus
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(window) = weak.upgrade() else { return glib::Propagation::Proceed };
            if key == gdk::Key::Left && state.contains(gdk::ModifierType::ALT_MASK) && *window.tab.borrow() == "search" {
                window.back();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(keys);
        let back = gtk::GestureClick::new();
        back.set_button(8);
        back.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        back.connect_pressed(move |gesture, _, _, _| {
            if let Some(window) = weak.upgrade()
                && *window.tab.borrow() == "search"
            {
                window.back();
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        self.window.add_controller(back);
        // Pictures and dictionaries dropped on the window
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let weak = Rc::downgrade(self);
        drop.connect_drop(move |_, value, _, _| {
            let (Some(window), Ok(files)) = (weak.upgrade(), value.get::<gdk::FileList>()) else { return false };
            let paths: Vec<PathBuf> = files.files().iter().filter_map(|it| it.path()).collect();
            let (zips, pictures): (Vec<PathBuf>, Vec<PathBuf>) = paths
                .into_iter()
                .partition(|it| it.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")));
            if !zips.is_empty() {
                window.page.send(&Push::Tab { name: "dictionaries" });
                window.import_dictionaries(zips);
            }
            if !pictures.is_empty() {
                (window.actions)(Action::Open(pictures));
            }
            true
        });
        self.window.add_controller(drop);
        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            if let Some(window) = weak.upgrade()
                && !window.told_still_running.replace(true)
            {
                notify(
                    "Hiroi keeps running for the shortcut: open it again from the tray or with hiroi; Quit is on its Settings page, or hiroi --quit",
                );
            }
            glib::Propagation::Proceed
        });
        let weak = Rc::downgrade(self);
        self.examples_listener.set(offline_examples::add_listener(move |status| {
            if let Some(window) = weak.upgrade() {
                window.page.send(&Push::Examples {
                    text: offline_examples::describe(status),
                });
            }
        }));
        let weak = Rc::downgrade(self);
        self.models_listener.set(offline_translation::add_listener(move || {
            if let Some(window) = weak.upgrade() {
                window.send_translation_models();
            }
        }));
    }

    pub fn show(&self) {
        self.window.present();
    }

    pub fn gtk_window(&self) -> &gtk::Window {
        &self.window
    }

    /// Shows tab `name` (self-test, drops)
    pub fn select_tab(&self, name: &'static str) {
        self.page.send(&Push::Tab { name });
    }

    /// The kanji page, if it's been shown
    pub fn kanji(&self) -> Option<Rc<KanjiPane>> {
        self.kanji.borrow().clone()
    }

    /// Looks `text` up, as `hiroi --search` asks: in the search box, searched as typed
    pub fn search(&self, text: &str) {
        self.page.send(&Push::Tab { name: "search" });
        self.page.send(&Push::Search { text: text.to_owned() });
    }

    pub fn error(&self, text: &str) {
        self.show();
        crate::dialogs::message(Some(&self.window), text);
    }

    /// The translation models' state to the Settings page (a download's progress, the language changed)
    fn send_translation_models(&self) {
        self.page.send(&Push::TranslationModels {
            models: offline_translation::models(&translation_targets()),
        });
    }

    pub fn show_toast(&self, text: &str) {
        self.toast.set_text(text);
        self.toast.set_visible(true);
        if let Some(timer) = self.toast_timer.take() {
            timer.remove();
        }
        let id = self.id;
        self.toast_timer.replace(Some(glib::timeout_add_local_once(Duration::from_secs(3), move || {
            if let Some(window) = WINDOWS.with_borrow(|it| it.get(&id).and_then(Weak::upgrade)) {
                window.toast_timer.take();
                window.toast.set_visible(false);
            }
        })));
    }

    /// Gone for good: its views, its session and the window
    pub fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        offline_examples::remove_listener(self.examples_listener.get());
        offline_translation::remove_listener(self.models_listener.get());
        self.profile_use.release();
        if let Some(timer) = self.toast_timer.take() {
            timer.remove();
        }
        self.results.close();
        if let Some(kanji) = self.kanji.take() {
            kanji.close();
        }
        WINDOWS.with_borrow_mut(|it| it.remove(&self.id));
        self.window.destroy();
    }

    fn received(self: &Rc<Self>, message: Message) {
        match message {
            Message::Ready => self_test::note(Event::MainLoaded),
            Message::Painted => self_test::note(Event::MainPainted),
            Message::Tab { name } => {
                self.tab.replace(name.clone());
                if name == "kanji" {
                    self.kanji_pane();
                }
                if name == "dictionaries" && dictionary_import::weekly_due() {
                    self.check_updates(true, None);
                }
                self_test::note(Event::TabShown(name));
            }
            Message::Slots { slots } => {
                self.slots.replace(slots);
                self.place();
            }
            Message::Search { text } => self.run_search(text),
            Message::Back => self.back(),
            Message::KanjiTab { tab } => {
                if let Some(kanji) = self.kanji() {
                    kanji.set_tab(&tab);
                    self.place();
                }
            }
            Message::SelfTest { text } => self_test::note(Event::Page(text)),
            Message::Toast { text } => self.show_toast(&text),
        }
    }

    /// The kanji page's views, made when it's first shown (its grid takes a moment)
    fn kanji_pane(self: &Rc<Self>) -> Rc<KanjiPane> {
        if let Some(kanji) = self.kanji() {
            return kanji;
        }
        let id = self.id;
        let kanji = KanjiPane::new(&self.window, move |text| {
            let text = text.to_owned();
            with_window(id, move |window| window.show_toast(&text));
        });
        // Under the toast
        self.stack.remove_overlay(&self.toast);
        for (view, name) in [
            (&kanji.grid.view, "kanjiGrid"),
            (&kanji.radicals.view, "kanjiRadicals"),
            (&kanji.results.page.view, "kanjiResults"),
        ] {
            view.set_widget_name(name);
            self.stack.add_overlay(view);
        }
        self.stack.add_overlay(&self.toast);
        self.kanji.replace(Some(kanji.clone()));
        self.place();
        kanji
    }

    /// Each web view over its slot, or hidden if its slot isn't shown
    fn place(&self) {
        let slots = self.slots.borrow();
        let mut placed = self.placed.borrow_mut();
        placed.clear();
        let mut put = |view: &WebView, rect: Option<&Rect>| match rect {
            Some(rect) if rect.width > 0 && rect.height > 0 => {
                placed.insert(view.widget_name().to_string(), *rect);
                view.set_visible(true);
            }
            _ => view.set_visible(false),
        };
        put(&self.results.page.view, slots.get("search"));
        if let Some(kanji) = self.kanji() {
            let shown = kanji.page_view().view.clone();
            for view in [&kanji.grid.view, &kanji.radicals.view] {
                put(view, if *view == shown { slots.get("kanjiPage") } else { None });
            }
            put(&kanji.results.page.view, slots.get("kanjiResults"));
        }
        drop(placed);
        self.stack.queue_allocate();
    }

    // ---- Search ----------------------------------------------------------------------------------

    fn show_outcome(&self, outcome: Lookup) {
        match outcome {
            Lookup::Found(found) => {
                self.show_search_message(None);
                self.results.show(&found);
            }
            Lookup::Message(text) => self.show_search_message(Some(text)),
        }
    }

    fn show_search_message(&self, text: Option<String>) {
        self.page.send(&Push::SearchMessage { text });
    }

    fn set_search_text(&self, text: &str) {
        self.page.send(&Push::SearchText { text: text.to_owned() });
    }

    fn outcome_handler(&self) -> impl Fn(Lookup) + Send + Sync + 'static {
        let id = self.id;
        move |outcome| with_window(id, move |window| window.show_outcome(outcome))
    }

    fn search_word(self: &Rc<Self>, expression: &str, reading: &str) {
        let window = self.clone();
        let (expression, reading) = (expression.to_owned(), reading.to_owned());
        glib::spawn_future_local(async move {
            let scroll = window.results.scroll_y().await;
            window
                .steps
                .borrow_mut()
                .show(Step::of_word(expression.clone(), expression.clone(), reading.clone()), scroll);
            window.set_search_text(&expression);
            window.results.look_up_word(&expression, &reading, window.outcome_handler());
        });
    }

    /// Back from a word looked up in a definition, else to the search before, scrolled as it was left
    fn back(self: &Rc<Self>) {
        if self.results.back() {
            return;
        }
        let Some(step) = self.steps.borrow_mut().back() else { return };
        self.set_search_text(&step.query);
        let id = self.id;
        let scroll = step.scroll;
        let scrolled = move |outcome: Lookup| {
            with_window(id, move |window| {
                window.show_outcome(outcome);
                window.results.scroll_to(scroll);
            })
        };
        if step.word.is_empty() {
            self.look_up_query(&step.query, scrolled);
        } else {
            self.results.look_up_word(&step.word, &step.reading, scrolled);
        }
    }

    fn run_search(self: &Rc<Self>, text: String) {
        let window = self.clone();
        glib::spawn_future_local(async move {
            let scroll = window.results.scroll_y().await;
            let text = text.trim();
            if text.is_empty() {
                // The empty page is no step to go back to, but the search left for it is kept for Back
                window.steps.borrow_mut().show(Step::new(""), scroll);
                window.results.cancel();
                window.show_search_message(None);
                return;
            }
            window.steps.borrow_mut().show(Step::new(text), scroll);
            window.look_up_query(text, window.outcome_handler());
        });
    }

    fn look_up_query(&self, text: &str, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        if text.chars().any(japanese::is_japanese) {
            self.results.look_up_completing(text, 0, on_result);
        } else {
            let kana = romaji::to_kana(&text.to_lowercase());
            let kana = (romaji::has_romaji(text) && !kana.chars().any(|c| c.is_ascii_lowercase())).then_some(kana);
            self.results.look_up_latin(text, kana.as_deref(), on_result);
        }
    }

    // ---- The page's questions ----------------------------------------------------------------------

    fn answer(self: &Rc<Self>, ask: Ask, reply: Reply) {
        match ask {
            Ask::Start => {
                let has = desktop::dictionaries().has_dictionaries();
                reply.ok(json!({
                    "tab": if has { "search" } else { "dictionaries" },
                    "version": desktop::version(),
                }));
            }
            Ask::Form { section } => match settings_pages::form(&section) {
                Some(form) => reply.ok(form),
                None => reply.error(format!("No settings {section}")),
            },
            Ask::Set { section, key, value } => match settings_pages::set(&section, &key, &value) {
                Ok(changed) => {
                    if let Some(toast) = &changed.toast {
                        self.show_toast(toast);
                    }
                    reply.ok(changed);
                    // The models the languages translated into need
                    if section == "translation" && (key == "target" || key == "more_targets") {
                        self.send_translation_models();
                    }
                }
                Err(error) => reply.error(error),
            },
            Ask::ChooseFiles { files } => self.choose_files(files, reply),
            Ask::Kanji => {
                let store = desktop::preferences("kanji");
                let tab = hiroi_core::settings::kanji_page_settings::KanjiPageSettings::new(&*store).tab();
                reply.ok(if tab == "radicals" { "radicals" } else { "jlpt" });
            }

            Ask::Dictionaries => reply.ok(self.dictionaries()),
            Ask::SetEnabled { id, enabled } => {
                reply.send(desktop::dictionaries().set_enabled(id, enabled).map(|_| Json::Null).map_err(|it| it.to_string()))
            }
            Ask::MoveDictionary { id, by } => {
                reply.send(desktop::dictionaries().move_by(id, by).map(|_| Json::Null).map_err(|it| it.to_string()))
            }
            Ask::DeleteDictionary { id } => {
                let Some(info) = desktop::dictionaries().dictionaries().into_iter().find(|it| it.id == id) else {
                    return reply.error("No such dictionary");
                };
                let title = info.title.clone();
                self.dictionary_work(format!("Deleting {title}…"), move |_| {
                    desktop::dictionaries().delete(id).map_err(|it| it.to_string())?;
                    Ok(format!("Deleted {title}"))
                });
                reply.ok(Json::Null);
            }
            Ask::ImportFiles { paths } => {
                self.import_dictionaries(paths.into_iter().map(PathBuf::from).collect());
                reply.ok(Json::Null);
            }
            Ask::ExportCollection { path } => {
                let file = PathBuf::from(path);
                self.dictionary_work("Exporting…".into(), move |progress| {
                    let count = dictionary_import::export(&file, &mut |p| progress(p))?;
                    Ok(format!("Exported {count} dictionaries to {}", file.display()))
                });
                reply.ok(Json::Null);
            }
            Ask::CheckUpdates { quiet } => self.check_updates(quiet, Some(reply)),
            Ask::InstallUpdates { ids } => {
                self.install_updates(ids);
                reply.ok(Json::Null);
            }
            Ask::SetWeeklyCheck { on } => {
                let store = desktop::preferences("dictionaries");
                DictionarySettings::new(&*store).set_weekly_update_check(on);
                reply.ok(Json::Null);
            }

            Ask::Anki => reply.ok(anki_state()),
            Ask::AnkiConnect { url, key } => {
                let store = desktop::anki();
                let settings = AnkiSettings::new(&*store);
                settings.set_url(url.trim());
                settings.set_api_key(key.trim());
                let client = settings.anki_connect(TIMEOUT);
                glib::spawn_future_local(async move {
                    let answer = runtime::run(async move {
                        let decks = client.deck_names().await?;
                        let models = client.model_names().await?;
                        Ok::<_, std::io::Error>((decks, models))
                    })
                    .await;
                    match answer {
                        Ok((decks, models)) => reply.ok(json!({
                            "state": format!("Connected: {} decks, {} note types", decks.len(), models.len()),
                            "decks": decks,
                            "models": models,
                        })),
                        Err(error) => reply.error(format!(
                            "Can't reach Anki: {error}. Is Anki open, with AnkiConnect (add-on 2055492159)?"
                        )),
                    }
                });
            }
            Ask::AnkiFields { model, current } => {
                let store = desktop::anki();
                let client = AnkiSettings::new(&*store).anki_connect(TIMEOUT);
                glib::spawn_future_local(async move {
                    let names = runtime::run(async move { client.model_field_names(&model).await })
                        .await
                        .unwrap_or_default();
                    let fields: Vec<(String, String)> = names
                        .into_iter()
                        .map(|name| {
                            let value = current.get(&name).cloned().unwrap_or_else(|| {
                                DEFAULT_FIELDS
                                    .iter()
                                    .find(|(k, _)| k.eq_ignore_ascii_case(&name))
                                    .map(|(_, v)| (*v).to_owned())
                                    .unwrap_or_default()
                            });
                            (name, value)
                        })
                        .collect();
                    reply.ok(fields);
                });
            }
            Ask::AnkiSave {
                url,
                key,
                deck,
                model,
                fields,
                tags,
            } => {
                let store = desktop::anki();
                let settings = AnkiSettings::new(&*store);
                settings.set_url(url.trim());
                settings.set_api_key(key.trim());
                settings.set_backend("ankiconnect");
                let mut format = settings.card_format();
                format.deck = deck.trim().to_owned();
                format.model = model;
                format.fields = fields;
                format.tags = tags
                    .split([' ', ','])
                    .map(str::trim)
                    .filter(|it| !it.is_empty())
                    .map(str::to_owned)
                    .collect();
                settings.set_card_format(&format);
                self.show_toast("Saved");
                reply.ok(Json::Null);
            }

            Ask::MarksState => reply.ok(marks_state()),
            Ask::MarksSync => marks::sync(move |result| match result {
                Ok(_) => reply.ok(marks_state()),
                Err(error) => reply.error(format!("Can't sync: {error}")),
            }),
            Ask::MarkRules => reply.ok(mark_rules()),
            Ask::SetMarkRules { rules } => {
                let stores = marks::Stores::active();
                let settings = stores.settings();
                let rules: Vec<MarkRule> = rules
                    .into_iter()
                    .map(|it| MarkRule {
                        id: if it.id.is_empty() { MarkRule::new_id() } else { it.id },
                        name: it.name,
                        query: it.query,
                        color: if MarkRule::is_color(&it.color) { it.color } else { "#888888".into() },
                        enabled: it.enabled,
                    })
                    .collect();
                settings.set_rules(&rules);
                reply.ok(mark_rules());
            }

            Ask::Screen => {
                let automatic = screen_grabber::automatic();
                let methods: Vec<(&str, String)> = screen_grabber::Method::ALL
                    .iter()
                    .map(|it| {
                        let label = if *it == screen_grabber::Method::Auto {
                            format!("Automatic: {}", automatic.label())
                        } else {
                            it.label().to_owned()
                        };
                        (it.name(), label)
                    })
                    .collect();
                reply.ok(json!({
                    "methods": methods,
                    "method": screen_grabber::method().name(),
                    "command": format!("{} --capture", launcher()),
                    "brief": desktop::desktop().get_boolean(overlay::KEY_BRIEF, true),
                }));
            }
            Ask::SetBrief { on } => {
                desktop::desktop().edit().put_boolean(overlay::KEY_BRIEF, on).apply();
                reply.ok(Json::Null);
            }
            Ask::SetScreenMethod { name } => match screen_grabber::Method::ALL.into_iter().find(|it| it.name() == name) {
                Some(method) => {
                    screen_grabber::set_method(method);
                    reply.ok(Json::Null);
                }
                None => reply.error(format!("No way {name}")),
            },
            Ask::Copy { text } => {
                self.window.clipboard().set_text(&text);
                self.show_toast("Copied");
                reply.ok(Json::Null);
            }
            Ask::CaptureSoon => {
                self.window.minimize();
                let actions = self.actions.clone();
                glib::timeout_add_local_once(Duration::from_secs(3), move || actions(Action::Capture));
                reply.ok(Json::Null);
            }
            Ask::Open { paths } => {
                (self.actions)(Action::Open(paths.into_iter().map(PathBuf::from).collect()));
                reply.ok(Json::Null);
            }

            Ask::AudioSources => {
                let store = desktop::preferences("audio");
                let sources: Vec<Source> = AudioSettings::new(&*store)
                    .sources()
                    .into_iter()
                    .map(|it| Source {
                        type_: it.type_,
                        url: it.url,
                        key: String::new(),
                    })
                    .collect();
                let types: Vec<&str> = word_audio::TYPES.iter().copied().filter(|it| *it != "local").collect();
                reply.ok(json!({ "sources": sources, "types": types }));
            }
            Ask::SetAudioSources { sources } => {
                let store = desktop::preferences("audio");
                let sources: Vec<AudioSource> = sources
                    .into_iter()
                    .map(|it| AudioSource::with_url(&it.type_, it.url.trim()))
                    .collect();
                AudioSettings::new(&*store).set_sources(&sources);
                reply.ok(Json::Null);
            }
            Ask::ShareTargets => reply.ok(share_targets()),
            Ask::SetShareTargets { targets } => {
                let targets: Vec<share_target::ShareTarget> = targets
                    .into_iter()
                    .map(|it| share_target::ShareTarget {
                        type_: it.type_,
                        name: it.name.trim().to_owned(),
                        url: it.url.trim().to_owned(),
                        template: if it.template.trim().is_empty() { share_target::TEXT.into() } else { it.template },
                        action: it.action,
                    })
                    .collect();
                share_targets::save(&targets, &*desktop::preferences(share_targets::PREFS));
                reply.ok(share_targets());
            }
            Ask::ProfileApps { id } => {
                let store = desktop::profiles_store();
                let list = Profiles::new(&*store).list();
                let Some(profile) = list.iter().find(|it| it.id == id) else {
                    return reply.error("No such profile");
                };
                let own: Vec<String> = profile.apps.iter().cloned().collect();
                let apps: Vec<Json> = active_app::choices(&own)
                    .into_iter()
                    .map(|app| {
                        let elsewhere = list.iter().find(|it| it.id != id && it.apps.contains(&app)).map(|it| it.name.clone());
                        json!({ "app": app, "ticked": profile.apps.contains(&app), "elsewhere": elsewhere })
                    })
                    .collect();
                reply.ok(json!({ "name": profile.name, "apps": apps }));
            }
            Ask::SetProfileApps { id, apps } => {
                let apps: StringSet = apps.iter().map(|it| active_app::clean(it)).filter(|it| !it.is_empty()).collect();
                Profiles::new(&*desktop::profiles_store()).set_apps(id, &apps);
                reply.ok(profile_list());
            }
            Ask::TranslationServices => {
                let store = desktop::preferences("translation");
                let services: Vec<Source> = TranslationSettings::new(&*store)
                    .services()
                    .into_iter()
                    .filter(|it| it.type_ != PHONE_ONLY)
                    .map(|it| Source {
                        type_: it.type_,
                        url: it.url,
                        key: it.key,
                    })
                    .collect();
                reply.ok(json!({ "services": services, "types": translation_types() }));
            }
            Ask::SetTranslationServices { services } => {
                let store = desktop::preferences("translation");
                let settings = TranslationSettings::new(&*store);
                // The phone's "app" stays in the settings, for a backup going back to the phone; so do
                // Firefox's models and LFM2 in a build without them
                let known = translation_types();
                let mut all: Vec<TranslationService> = services
                    .into_iter()
                    .filter(|it| known.contains(&it.type_.as_str()))
                    .map(|it| TranslationService::new(&it.type_).with_url(it.url.trim()).with_key(it.key.trim()))
                    .collect();
                all.extend(
                    settings
                        .services()
                        .into_iter()
                        .filter(|it| !known.contains(&it.type_.as_str()) && translation_service::TYPES.contains(&it.type_.as_str())),
                );
                settings.set_services(&all);
                reply.ok(Json::Null);
            }
            Ask::TranslationModels => reply.ok(offline_translation::models(&translation_targets())),
            Ask::DownloadModel { engine } => {
                let Some(engine) = offline_translation::Engine::of(&engine) else {
                    return reply.error(format!("No model {engine}"));
                };
                let targets = translation_targets();
                runtime::runtime().spawn(async move {
                    // How it went is in the models' state
                    match engine {
                        offline_translation::Engine::Firefox => {
                            for target in &targets {
                                if offline_translation::download_firefox(TargetLanguage::JAPANESE, target)
                                    .await
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }
                        offline_translation::Engine::Lfm2 => {
                            let _ = offline_translation::download_lfm2().await;
                        }
                    }
                });
                reply.ok(Json::Null);
            }
            Ask::DeleteModel { engine } => {
                let Some(engine) = offline_translation::Engine::of(&engine) else {
                    return reply.error(format!("No model {engine}"));
                };
                glib::spawn_future_local(async move {
                    let done = runtime::run(offline_translation::delete(engine)).await;
                    reply.send(done.map(|_| Json::Null));
                });
            }
            Ask::Examples => reply.ok(offline_examples::describe(&offline_examples::status())),
            Ask::Profiles => reply.ok(profile_list()),
            Ask::UseProfile { id } => {
                Profiles::new(&*desktop::store(profiles::PREFS)).set_default(id);
                reply.ok(profile_list());
                self.profile_changed();
            }
            Ask::AddProfile { name } => {
                let name = name.trim();
                if name.is_empty() {
                    return reply.error("A profile needs a name");
                }
                let store = desktop::store(profiles::PREFS);
                let profiles = Profiles::new(&*store);
                let from = profiles.default();
                let added = profiles.add(name);
                for file in settings_backup::FILES {
                    desktop::preferences_of(file, added.id).put_all(&settings_import::pref_file(file, from), true);
                }
                if let Err(error) = desktop::dictionaries().copy_profile(from, added.id) {
                    log::warn!("Can't copy the dictionaries' order: {error}");
                }
                reply.ok(profile_list());
            }
            Ask::RenameProfile { id, name } => {
                let name = name.trim();
                if !name.is_empty() {
                    Profiles::new(&*desktop::store(profiles::PREFS)).rename(id, name);
                }
                reply.ok(profile_list());
            }
            Ask::RemoveProfile { id } => {
                let store = desktop::store(profiles::PREFS);
                if !Profiles::new(&*store).remove(id) {
                    self.show_toast("The only profile stays");
                    return reply.ok(profile_list());
                }
                for file in settings_backup::FILES {
                    desktop::preferences_of(file, id).clear();
                }
                if let Err(error) = desktop::dictionaries().remove_profile(id) {
                    log::warn!("Can't remove the profile's dictionaries' order: {error}");
                }
                reply.ok(profile_list());
                self.profile_changed();
            }
            Ask::ImportBackup { path } => {
                let id = self.id;
                glib::spawn_future_local(async move {
                    let file = PathBuf::from(&path);
                    let name = file.file_name().map(|it| it.to_string_lossy().into_owned()).unwrap_or_default();
                    let done = runtime::run(async move {
                        tokio::task::spawn_blocking(move || settings_import::import(&file))
                            .await
                            .map_err(|it| it.to_string())?
                    })
                    .await;
                    reply.ok(match done {
                        Ok(imported) => imported.describe(),
                        Err(error) => format!("Can't import {name}: {error}"),
                    });
                    with_window(id, |window| window.page.send(&Push::Dictionaries));
                });
            }
            Ask::ExportBackup { path, keys } => {
                glib::spawn_future_local(async move {
                    let file = PathBuf::from(&path);
                    let done = runtime::run(async move {
                        tokio::task::spawn_blocking(move || settings_import::export(&file, keys))
                            .await
                            .map_err(|it| it.to_string())?
                    })
                    .await;
                    reply.ok(match done {
                        Ok(()) => format!("Exported to {path}"),
                        Err(error) => format!("Can't export: {error}"),
                    });
                });
            }
            Ask::About => reply.ok(format!(
                "Hiroi {} for Linux\nSettings in {}, dictionaries, lookups and comments in {}.\n\
                 OCR: PaddleOCR's PP-OCRv5 models (Apache-2.0) with ONNX Runtime (MIT). Card templates: Yomitan's (GPL-3.0).",
                desktop::version(),
                paths::config().display(),
                paths::data().display()
            )),
            Ask::Quit => {
                reply.ok(Json::Null);
                (self.actions)(Action::Quit);
            }
        }
    }

    /// Another profile is in use: the window opens again with its settings
    fn profile_changed(&self) {
        self.profile_use.release();
        let actions = self.actions.clone();
        // After the answer has gone to the page
        glib::idle_add_local_once(move || actions(Action::ReopenWindow));
    }

    /// A file dialog of GTK's (the portal's where there's one) for `files`; the paths chosen
    fn choose_files(&self, files: Files, reply: Reply) {
        let today = glib::DateTime::now_local()
            .and_then(|it| it.format("%Y-%m-%d"))
            .map(|it| it.to_string())
            .unwrap_or_default();
        let (title, save, multiple, filter, patterns, name): (&str, bool, bool, &str, &[&str], Option<String>) = match files {
            Files::Dictionaries => (
                "Yomitan dictionaries or a Hiroi collection",
                false,
                true,
                "Dictionaries (zip)",
                &["*.zip"],
                None,
            ),
            Files::Collection => (
                "All dictionaries, for Hiroi on the phone or another computer",
                true,
                false,
                "Hiroi collection",
                &["*.zip"],
                Some(format!("hiroi-dictionaries-{today}.zip")),
            ),
            Files::BackupIn => ("Hiroi's settings (hiroi-settings-….zip)", false, false, "Hiroi settings", &["*.zip"], None),
            Files::BackupOut => (
                "Hiroi's settings",
                true,
                false,
                "Hiroi settings",
                &["*.zip"],
                Some(settings_archive::file_name(&today)),
            ),
            Files::Pictures => (
                "A picture or a saved screen",
                false,
                true,
                "Pictures",
                &["*.png", "*.jpg", "*.jpeg", "*.webp", "*.bmp", "*.gif"],
                None,
            ),
        };
        let chooser = gtk::FileChooserNative::new(
            Some(title),
            Some(&self.window),
            if save { gtk::FileChooserAction::Save } else { gtk::FileChooserAction::Open },
            Some(if save { "Save" } else { "Open" }),
            Some("Cancel"),
        );
        chooser.set_select_multiple(multiple);
        let file_filter = gtk::FileFilter::new();
        file_filter.set_name(Some(filter));
        for pattern in patterns {
            file_filter.add_pattern(pattern);
        }
        chooser.add_filter(&file_filter);
        if let Some(name) = name {
            chooser.set_current_name(&name);
        }
        let reply = Cell::new(Some(reply));
        chooser.connect_response(move |chooser, response| {
            let mut paths: Vec<String> = Vec::new();
            if response == gtk::ResponseType::Accept {
                let list = chooser.files();
                for i in 0..list.n_items() {
                    if let Some(path) = list.item(i).and_downcast::<gio::File>().and_then(|it| it.path()) {
                        paths.push(path.to_string_lossy().into_owned());
                    }
                }
            }
            if let Some(reply) = reply.take() {
                reply.ok(paths);
            }
            chooser.destroy();
        });
        chooser.show();
    }

    // ---- Dictionaries ------------------------------------------------------------------------------

    fn dictionaries(&self) -> Json {
        let db = desktop::dictionaries();
        let all = db.dictionaries();
        // Those that can't be used (each file opened if it wasn't yet, as the first lookup would)
        let problems: HashMap<i64, DictionaryProblem> = db.problems().into_iter().collect();
        let pending = dictionary_import::pending(&all);
        let store = desktop::preferences("dictionaries");
        let settings = DictionarySettings::new(&*store);
        let list: Vec<Json> = all
            .iter()
            .map(|info| dictionary_row(info, pending.get(&info.id).map(|it| it.revision.as_str()), problems.get(&info.id)))
            .collect();
        let with_updates: Vec<String> = all
            .iter()
            .filter(|it| pending.contains_key(&it.id))
            .map(|it| settings.name(&it.title))
            .collect();
        json!({
            "list": list,
            "working": self.working.get(),
            "weekly": settings.weekly_update_check(),
            "banner": (!with_updates.is_empty()).then(|| text_of("updates_banner", with_updates.join(", "))),
            "updates": pending.keys().collect::<Vec<_>>(),
        })
    }

    /// Imports `files`, each a Yomitan dictionary or a collection, in the background
    pub fn import_dictionaries(&self, files: Vec<PathBuf>) {
        self.dictionary_work("Importing…".into(), move |progress| {
            let mut done = Vec::new();
            for file in &files {
                done.push(desktop::import_dictionary(file, &mut |p| progress(p))?);
            }
            Ok(done.join("\n"))
        });
    }

    /// Runs `work` off GTK's thread with its progress under the buttons, which wait until it's done
    fn dictionary_work(
        &self,
        start: String,
        work: impl FnOnce(&(dyn Fn(Progress) + Send + Sync)) -> Result<String, String> + Send + 'static,
    ) {
        if self.working.replace(true) {
            return;
        }
        self.page.send(&Push::DictionaryWork {
            working: true,
            progress: None,
            text: start,
        });
        let id = self.id;
        let progress = progress_to(id);
        runtime::runtime().spawn_blocking(move || {
            let started = Instant::now();
            let message = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&progress))) {
                Ok(Ok(message)) => message,
                Ok(Err(error)) => {
                    log::warn!("Dictionary work failed: {error}");
                    format!("Failed: {error}")
                }
                Err(_) => "Failed: it broke off".into(),
            };
            log::info!("{message} ({} ms)", started.elapsed().as_millis());
            with_window(id, move |window| window.work_done(message));
        });
    }

    fn work_done(&self, message: String) {
        self.working.set(false);
        self.page.send(&Push::DictionaryWork {
            working: false,
            progress: None,
            text: message.clone(),
        });
        self.page.send(&Push::Dictionaries);
        self.page.send(&Push::Form { section: "results" });
        self_test::note(Event::DictionaryWorkDone(message));
    }

    /// Asks each dictionary's update link for its latest revision, then offers the newer ones;
    /// `quiet` (the weekly check) shows only what it found
    fn check_updates(self: &Rc<Self>, quiet: bool, reply: Option<Reply>) {
        let id = self.id;
        glib::spawn_future_local(async move {
            let checked = runtime::run(dictionary_import::check(quiet)).await;
            let found: Vec<i64> = checked.found.iter().map(|it| it.id).collect();
            with_window(id, |window| window.page.send(&Push::Dictionaries));
            if let Some(reply) = reply {
                reply.ok(json!({ "text": checked.text, "found": found }));
            }
        });
    }

    fn install_updates(&self, ids: Vec<i64>) {
        if self.working.replace(true) {
            return;
        }
        self.page.send(&Push::DictionaryWork {
            working: true,
            progress: None,
            text: texts::get("updates_updating", &[]),
        });
        let id = self.id;
        let progress = progress_to(id);
        glib::spawn_future_local(async move {
            let message = runtime::run(dictionary_import::install(ids, progress))
                .await
                .unwrap_or_else(|error| format!("Failed: {error}"));
            with_window(id, move |window| window.work_done(message));
        });
    }
}

impl Drop for MainWindow {
    fn drop(&mut self) {
        self.close();
    }
}

/// Progress sent to window `id`'s page, at most every 100 ms
fn progress_to(id: u64) -> impl Fn(Progress) + Send + Sync + Clone + 'static {
    let shown = std::sync::Arc::new(std::sync::Mutex::new(None::<Instant>));
    move |p: Progress| {
        {
            let mut shown = shown.lock().unwrap_or_else(|it| it.into_inner());
            if shown.is_some_and(|it| it.elapsed() < Duration::from_millis(100)) {
                return;
            }
            *shown = Some(Instant::now());
        }
        let (progress, text) = if p.total > 0 {
            (Some(p.done as f64 / p.total as f64), format!("{} {}%", p.text, p.done * 100 / p.total))
        } else {
            (None, p.text.clone())
        };
        with_window(id, move |window| {
            window.page.send(&Push::DictionaryWork {
                working: true,
                progress,
                text,
            })
        });
    }
}

/// A dictionary's row: its title, revision and counts, its switch and its update if there's one
/// A dictionary's row on the Dictionaries page: its title, details, update, and `problem`, why it
/// can't be used (the phone's strings dictionary_unopenable and dictionary_damaged)
fn dictionary_row(info: &DictionaryInfo, update: Option<&str>, problem: Option<&DictionaryProblem>) -> Json {
    let mut counts = Vec::new();
    if info.terms > 0 {
        counts.push(format!("{} terms", info.terms));
    }
    if info.kanji > 0 {
        counts.push(format!("{} kanji", info.kanji));
    }
    if info.meta > 0 {
        counts.push(format!("{} frequencies or pitches", info.meta));
    }
    let detail: Vec<String> = [info.revision.clone(), counts.join(", ")]
        .into_iter()
        .filter(|it| !it.trim().is_empty())
        .collect();
    json!({
        "id": info.id,
        "title": info.title,
        "detail": detail.join(" · "),
        "revision": info.revision,
        "latest": update,
        "enabled": info.enabled,
        "update": update.map(|revision| text_of("dictionary_update_to", revision.to_owned())),
        "problem": problem.map(|p| text_of(if matches!(p, DictionaryProblem::Damaged(_)) { "dictionary_damaged" } else { "dictionary_unopenable" }, p.reason().to_owned())),
    })
}

fn anki_state() -> Json {
    let store = desktop::anki();
    let settings = AnkiSettings::new(&*store);
    let format = settings.card_format();
    json!({
        "url": settings.url(),
        "key": settings.api_key(),
        "deck": format.deck,
        "model": format.model,
        "tags": format.tags.join(" "),
        "fields": format.fields.iter().collect::<Vec<_>>(),
    })
}

fn marks_state() -> String {
    match marks::sync_info() {
        None => "Not synced yet".into(),
        Some(info) => {
            let time = glib::DateTime::from_unix_local(info.time / 1000)
                .ok()
                .and_then(|it| it.format("%x %X").ok())
                .map(|it| it.to_string())
                .unwrap_or_default();
            format!("{} words from {} notes, synced {time}", info.words, info.notes)
        }
    }
}

fn mark_rules() -> Vec<Rule> {
    let stores = marks::Stores::active();
    stores
        .settings()
        .rules()
        .into_iter()
        .map(|it| Rule {
            id: it.id,
            name: it.name,
            query: it.query,
            color: it.color,
            enabled: it.enabled,
        })
        .collect()
}

/// The share targets and the presets to add from
fn share_targets() -> Json {
    let targets = share_targets::load(&*desktop::preferences(share_targets::PREFS));
    let json = |it: &share_target::ShareTarget| it.to_json();
    json!({
        "targets": targets.iter().map(json).collect::<Vec<_>>(),
        "presets": share_target::PRESETS.iter().map(json).collect::<Vec<_>>(),
        "text": share_target::TEXT,
    })
}

fn profile_list() -> Json {
    let store = desktop::store(profiles::PREFS);
    let profiles = Profiles::new(&*store);
    let default = profiles.default();
    let list: Vec<Json> = profiles
        .list()
        .into_iter()
        .map(|it| {
            let mut apps: Vec<&String> = it.apps.iter().collect();
            apps.sort();
            json!({ "id": it.id, "name": it.name, "inUse": it.id == default, "apps": apps })
        })
        .collect();
    Json::from(list)
}

/// How Hiroi is started: the AppImage, `hiroi` if that's the program on the PATH, else its path
fn launcher() -> String {
    if let Some(appimage) = std::env::var_os("APPIMAGE").filter(|it| !it.is_empty()) {
        return appimage.to_string_lossy().into_owned();
    }
    let Ok(exe) = std::env::current_exe() else { return "hiroi".into() };
    let on_path = std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("hiroi") == exe));
    if on_path { "hiroi".into() } else { exe.to_string_lossy().into_owned() }
}

/// A web view laid over the window's page, named for [MainWindow::place]
fn overlaid(stack: &gtk::Overlay, view: &WebView, name: &str) {
    view.set_widget_name(name);
    view.set_visible(false);
    stack.add_overlay(view);
}

fn style_toast() {
    thread_local! {
        static DONE: Cell<bool> = const { Cell::new(false) };
    }
    if DONE.replace(true) {
        return;
    }
    let Some(display) = gdk::Display::default() else { return };
    let provider = gtk::CssProvider::new();
    provider.load_from_data(TOAST_CSS);
    gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

/// A desktop notification (notify-send): for after the window is closed
fn notify(text: &str) {
    if !paths::on_path("notify-send") {
        return;
    }
    if let Err(error) = std::process::Command::new("notify-send")
        .host_environment()
        .args(["-a", "Hiroi", "-i", crate::hiroi_app::APP_ID, "Hiroi", text])
        .spawn()
    {
        log::warn!("Can't run notify-send: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dictionarys_row_says_what_it_has() {
        let info = DictionaryInfo::new(3, "Jitendex", "2026.08.11", 300_000, 0, 0);
        let row = dictionary_row(&info, None, None);
        assert_eq!(row["detail"], "2026.08.11 · 300000 terms");
        assert_eq!(row["update"], Json::Null);
        assert_eq!(row["problem"], Json::Null);
        let row = dictionary_row(&DictionaryInfo::new(4, "JPDB", "", 0, 5, 2), Some("2027"), None);
        assert_eq!(row["detail"], "2 kanji, 5 frequencies or pitches");
        assert!(row["update"].as_str().unwrap().contains("2027"));
    }

    #[test]
    fn a_dictionarys_row_says_why_it_cant_be_used() {
        let info = DictionaryInfo::new(3, "Jitendex", "2026.08.11", 300_000, 0, 0);
        let row = dictionary_row(&info, None, Some(&DictionaryProblem::Unopenable("3.hd is cut short".into())));
        assert_eq!(row["problem"], "⚠ Can't be opened (3.hd is cut short), so lookups leave it out. Delete it and import it again.");
        let row = dictionary_row(&info, None, Some(&DictionaryProblem::Damaged("3.hd is damaged".into())));
        assert!(row["problem"].as_str().unwrap().starts_with("⚠ Damaged (3.hd is damaged): "), "{row}");
    }

    #[test]
    fn messages_are_read() {
        let ask: Ask = serde_json::from_str(r#"{"type":"set","section":"anki","key":"compactTags","value":true}"#).unwrap();
        assert!(matches!(ask, Ask::Set { .. }));
        let ask: Ask = serde_json::from_str(r#"{"type":"chooseFiles","files":"backupOut"}"#).unwrap();
        assert!(matches!(ask, Ask::ChooseFiles { files: Files::BackupOut }));
        let message: Message =
            serde_json::from_str(r#"{"type":"slots","slots":{"search":{"left":1,"top":2,"width":3,"height":4}}}"#).unwrap();
        assert!(matches!(message, Message::Slots { .. }));
        assert_eq!(
            serde_json::to_string(&Push::SearchMessage { text: None }).unwrap(),
            r#"{"type":"searchMessage","text":null}"#
        );
    }
}
