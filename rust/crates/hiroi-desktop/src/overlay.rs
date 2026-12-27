//! A screenshot (or a picture opened) with the text OCR reads in it, as the Kotlin app's
//! Overlay.kt: each block outlined, a click on a character looks up the word there and shows its
//! results beside it ([ResultsView], a web view of its own laid over the overlay's page where the
//! page leaves room for it), a drag marks an area to read again from it alone. A screenshot is
//! shown full screen on its monitor, frozen as it was; a picture in a window of its own. Esc
//! closes the results, then the overlay; ← and → step through the words, on into the next block
//! in reading order (core's reading_order); 文A (T) translates the block, the toolbar's 文A
//! (Shift+T) every block, drawn over it ([TranslatedText]), and a right click on a block just
//! that one. Join (J) joins the blocks clicked next onto the block in the results
//! ([block_join]). The wheel zooms in on the picture, a drag outside the blocks then moves it.
//! Resting the mouse on a word shows it in short (core's ResultBrief). Share sends the word, its
//! sentence, the block or its translation to Copy or a share target ([share_targets]). The
//! overlay uses the profile of the app whose window was in front ([crate::active_app]), whose
//! menu is on the toolbar. As on the phone, Furigana, Brackets and Marks (the toolbar, or F, B
//! and M) draw the readings over the words' kanji, a bracket under each word and the words you
//! have in Anki in their rules' colours ([screen_decor]).
//!
//! The page (overlay.html) draws: Rust keeps the blocks and what's looked up, and sends the page
//! what to draw ([Frame]); the page sends clicks, drags and the mouse's moves in the picture's
//! pixels. Zooming and moving the picture are the page's; it tells Rust how far it's zoomed in.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use hiroi_core::anki::card_creator::{ScreenshotBox, Screenshots};
use hiroi_core::anki::furigana::Segment;
use hiroi_core::anki::yomitan_note_data;
use hiroi_core::character_hit;
use hiroi_core::dictionary::dictionary_settings::DictionarySettings;
use hiroi_core::japanese::japanese;
use hiroi_core::lookup_session::{Found, Lookup};
use hiroi_core::marks::mark_settings;
use hiroi_core::ocr::paddle_ocr::Picture;
use hiroi_core::reading_order::{self, Item};
use hiroi_core::result_brief::{self, ResultBrief};
use hiroi_core::screen_source::{Box as PixelBox, BoxF};
use hiroi_core::screen_text::ScreenBlock;
use hiroi_core::sentence_parsing::SentenceParsing;
use hiroi_core::settings::key_value_store::{KeyValueStore, StringSet};
use hiroi_core::settings::profiles::{Profiles, active_profile};
use hiroi_core::settings::settings_backup;
use hiroi_core::share::share_target::ShareTarget;
use hiroi_core::translation::screen_translation;
use hiroi_core::translation::translated_boxes::TranslatedBoxes;
use hiroi_core::translation::translation_service::TargetLanguage;
use hiroi_core::translation::translation_settings::TranslationSettings;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use webkit6::prelude::*;

use crate::results_view::{self, ResultsView};
use crate::screen_decor::{self, ScreenDecor};
use crate::self_test::{self, Event};
use crate::translated_text::{self, TranslatedText};
use crate::translations::{self, Purpose};
use crate::web::{Page, Picture as Served};
use crate::{active_app, block_join, block_words, desktop, images, marks, ocr, offline_translation, runtime, settings_import, share_targets};

/// Where an overlay shows its picture
#[derive(Clone)]
pub enum Placement {
    /// A screenshot, full screen on the monitor it was taken of
    FullScreen(gdk::Monitor),
    /// A picture opened, in a window of its own
    Window,
}

/// The desktop setting for the word under the mouse in short, on unless turned off
pub const KEY_BRIEF: &str = "brief_under_mouse";

/// What the page posts
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Message {
    Ready,
    Painted,
    /// The picture and its boxes are on screen
    Shown,
    /// A click at (x, y) in the picture's pixels, which are `scale` the window's
    Click {
        x: f32,
        y: f32,
        scale: f32,
    },
    /// A drag over this area, in the picture's pixels
    Area {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    },
    /// A right click at (x, y) in the picture's pixels
    RightClick {
        x: f32,
        y: f32,
    },
    /// The mouse resting at (x, y) of the picture, no button pressed
    Hover {
        x: f32,
        y: f32,
    },
    /// The mouse left, was pressed, or the wheel turned: no word in short
    HoverOut,
    /// How far the page is zoomed in on the picture now (1: as it fits)
    Zoomed {
        zoom: f64,
    },
    /// Where the results go (the window's pixels), or that they're hidden
    Slot {
        left: i32,
        top: i32,
        width: i32,
        height: i32,
        visible: bool,
    },
    Button {
        name: String,
    },
    /// Share's menu: section `section`'s text copied (`target` None) or sent to a share target
    Share {
        section: usize,
        target: Option<usize>,
    },
    /// The profile menu: profile `id` for the app
    Profile {
        id: i32,
    },
    /// The profile menu: a new profile for the app, a copy of this one, called `name`
    NewProfile {
        name: String,
    },
    /// A menu of the page's opened or closed (Esc closes it first)
    Menu {
        open: bool,
    },
    Close,
}

/// What Rust tells the page
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Call<'a> {
    Show {
        picture: String,
        width: i32,
        height: i32,
    },
    Draw {
        frame: &'a Frame,
    },
    Status {
        text: Option<&'a str>,
    },
    Toast {
        text: &'a str,
    },
    Panel {
        panel: &'a PanelState,
    },
    #[serde(rename_all = "camelCase")]
    Toolbar {
        furigana: bool,
        brackets: bool,
        marks: bool,
        marks_enabled: bool,
        translate_all: bool,
        /// LFM2's background translations: "", ✧ coming in, ✦ all there
        lfm2: &'a str,
        lfm2_tip: &'a str,
        profile: &'a str,
        profile_tip: &'a str,
    },
    /// The word under the mouse in short, beside `area` (the picture's pixels); None: hidden
    Brief {
        brief: Option<&'a BriefView>,
    },
    /// Zoomed in, the picture moved so that `area` (the picture's pixels) shows
    Reveal {
        area: [f32; 4],
    },
    /// Zoomed in `factor` times more around the window's middle; None: as it fits
    Zoom {
        factor: Option<f64>,
    },
    ShareMenu {
        sections: &'a [ShareSection],
    },
    ProfileMenu {
        menu: &'a ProfileMenu,
    },
    CloseMenu,
}

/// The results panel: shown, beside `block`, with the block's `text`, a `message` instead of
/// results, and the `translation` into the first language, the `target` (None: hidden), with a
/// button for each of the `more` languages and their translations under it; while `joining`, the
/// hint and no results
#[derive(Debug, Clone, Default, Serialize)]
struct PanelState {
    visible: bool,
    block: [i32; 4],
    text: String,
    message: Option<String>,
    translation: Option<String>,
    target: String,
    more: Vec<MoreTranslation>,
    joining: bool,
}

/// A further language's button in the panel ([TranslationSettings::more_targets]), and the block's
/// translation into it (None: hidden)
#[derive(Debug, Clone, Default, Serialize)]
struct MoreTranslation {
    code: String,
    name: String,
    translation: Option<String>,
}

/// What the page draws, in the picture's pixels
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    blocks: Vec<BlockShape>,
    /// The word found's characters, and the word in short's
    highlight: Vec<[f32; 4]>,
    hover: Vec<[f32; 4]>,
    decor: Vec<BlockDecor>,
    /// Translations drawn over their blocks, and the blocks whose translation is on its way
    translations: Vec<TranslationView>,
    waiting: Vec<Waiting>,
    /// While joining: a + at these blocks' top right corners
    plus: Vec<[i32; 2]>,
    mark_style: String,
    mark_opacity: i32,
}

/// A block's outlines: each part's (a block joined is its parts), and dashed lines between parts apart
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockShape {
    parts: Vec<[i32; 4]>,
    joins: Vec<[f64; 4]>,
    selected: bool,
    /// Its translation is drawn over it, outlined itself
    translated: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockDecor {
    #[serde(flatten)]
    decor: ScreenDecor,
    /// Whether its marks show (all blocks', or only the block looked up in's)
    show_marks: bool,
    ink: String,
    halo: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslationView {
    area: [f32; 4],
    lines: Vec<String>,
    size: f64,
    line_height: f64,
    centred: bool,
    ink: String,
    background: String,
    selected: bool,
}

#[derive(Debug, Serialize)]
struct Waiting {
    parts: Vec<[i32; 4]>,
    ink: String,
    background: String,
}

/// The word in short: `head`'s pieces (headword, reading, mark, rule, rank) and its `lines`
#[derive(Debug, Clone, Serialize)]
pub struct BriefView {
    head: Vec<BriefPiece>,
    lines: Vec<String>,
    area: [f32; 4],
}

#[derive(Debug, Clone, Serialize)]
struct BriefPiece {
    text: String,
    kind: &'static str,
    color: Option<String>,
}

/// A section of Share's menu: its `label` and what it's sent to (Copy first)
#[derive(Debug, Clone, Serialize)]
pub struct ShareSection {
    pub label: String,
    pub items: Vec<String>,
}

/// What a section of Share's menu shares
#[derive(Debug, Clone)]
enum ShareText {
    Text(String),
    /// The block's translation, translated first if it isn't yet
    Translation(Box<ScreenBlock>),
}

#[derive(Debug, Clone, Serialize)]
struct ProfileMenu {
    /// Why there's nothing to choose, instead of the profiles
    note: Option<String>,
    app: Option<String>,
    profiles: Vec<ProfileItem>,
    /// What a new profile is called unless renamed, and what it's a copy of
    new_name: String,
    copy_of: String,
}

#[derive(Debug, Clone, Serialize)]
struct ProfileItem {
    id: i32,
    label: String,
    checked: bool,
}

/// What [crate::hiroi_app] needs to show a screen again in an overlay of its own
pub struct Reopen {
    pub picture: Arc<Picture>,
    pub display: (glib::Bytes, &'static str),
    pub placement: Placement,
    pub title: String,
    pub blocks: Option<Vec<ScreenBlock>>,
    pub app: Option<String>,
}

const NEAR: f32 = 12.0;
const CROP_MARGIN: i32 = 12;
const BRIEF_DELAY: Duration = Duration::from_millis(140);
const WHEEL_ZOOM: f64 = 1.25;
/// How many words the arrows pass over that the dictionaries don't have
const MAX_HOPS: usize = 12;
/// How many blocks are translated at once
const TRANSLATING_AT_ONCE: usize = 3;
/// How many blocks LFM2 translates in the background at once (as many as it takes together)
const LFM2_AT_ONCE: usize = 4;
/// A further language's button in the panel: this and the language's code
const TRANSLATE_INTO: &str = "translateInto:";
/// A block's text is translated by LFM2 in the background if it's this long, or has one of these
const LFM2_MIN_LENGTH: usize = 12;
const SENTENCE_MARKS: &str = "。、！？!?…";

thread_local! {
    static OVERLAYS: RefCell<HashMap<u64, Weak<Overlay>>> = RefCell::default();
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// Runs `action` on GTK's thread with overlay `id`, if it's still open
fn with_overlay(id: u64, action: impl FnOnce(&Rc<Overlay>) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        if let Some(overlay) = OVERLAYS.with_borrow(|it| it.get(&id).and_then(Weak::upgrade))
            && !overlay.closed.get()
        {
            action(&overlay);
        }
    });
}

type Toggles = (bool, bool, bool);
type Range = (usize, usize);

pub struct Overlay {
    id: u64,
    window: gtk::Window,
    pub page: Page,
    pub results: Rc<ResultsView>,
    picture: Arc<Picture>,
    display: (glib::Bytes, &'static str),
    placement: Placement,
    title: String,
    shown: Served,
    /// The app whose window was in front, whose profile this overlay uses while it's in front
    app: Option<String>,
    profile: i32,
    profile_use: active_profile::Use,
    /// The text read, in the picture's pixels; None while it's read
    blocks: RefCell<Option<Vec<ScreenBlock>>>,
    /// The blocks joined by hand, each with the blocks it was joined from, in their order
    parts: RefCell<Vec<(ScreenBlock, Vec<ScreenBlock>)>>,
    joining: Cell<bool>,
    /// The block looked up in, and the word found there (start and end in its text)
    current: RefCell<Option<ScreenBlock>>,
    word: Cell<Option<Range>>,
    /// Where the arrows step on from: the word found, or where the lookup was if it found none
    at: Cell<Option<Range>>,
    last_message: Cell<bool>,
    panel: RefCell<PanelState>,
    status: RefCell<Option<String>>,
    /// The blocks' translations, by their text, as the services gave them, and why they didn't
    translations: RefCell<HashMap<String, String>>,
    /// The service each translation is by ("firefox", "lfm2", "deepl"…)
    translated_by: RefCell<HashMap<String, String>>,
    translation_errors: RefCell<HashMap<String, String>>,
    translating: RefCell<HashSet<String>>,
    /// The blocks right clicked, translated on their own (with LFM2 first where it's set up), and
    /// those of them on their way
    held: RefCell<HashSet<String>>,
    translating_held: RefCell<HashSet<String>>,
    /// LFM2's translations in the background, a few blocks at once (as ScreenTranslation's
    /// source): those waiting (the block clicked first, the others in reading order), all asked
    /// for, those it couldn't, and how many are on their way
    lfm2_queue: RefCell<VecDeque<String>>,
    lfm2_asked: RefCell<HashSet<String>>,
    lfm2_failed: RefCell<HashSet<String>>,
    lfm2_running: Cell<usize>,
    /// 文A right clicked: LFM2's translations in place of every service's, not only Firefox's models'
    lfm2_forced: Cell<bool>,
    models_listener: Cell<u64>,
    translator: Arc<tokio::sync::Semaphore>,
    /// Which blocks show their translation over them: every one with Translate on, else those right clicked
    translated_boxes: RefCell<TranslatedBoxes>,
    translation_error_shown: Cell<bool>,
    /// The blocks' translations laid out over them, by block and translation
    layouts: RefCell<HashMap<String, Rc<Vec<TranslatedText>>>>,
    measure: Box<dyn Fn(&str, f64) -> f64>,
    decor: RefCell<Vec<(usize, ScreenDecor)>>,
    parsed: RefCell<HashMap<String, Vec<Vec<Segment>>>>,
    decor_generation: Cell<u64>,
    /// The marks' style, opacity, and whether they show only on the block looked up in
    mark_style: RefCell<(String, i32, bool)>,
    marks_listener: Cell<u64>,
    /// The word the brief is for, or waits to look up: its block and where in its text it is
    brief_for: RefCell<Option<ScreenBlock>>,
    brief_offset: Cell<Option<usize>>,
    brief_word: Cell<Option<Range>>,
    brief_timer: RefCell<Option<glib::SourceId>>,
    brief_shown: RefCell<Option<String>>,
    occurrence_based: OnceCell<HashSet<String>>,
    languages: OnceCell<IndexMap<String, String>>,
    share: RefCell<(Vec<ShareText>, Vec<ShareTarget>, Vec<ShareSection>)>,
    menu_open: Cell<bool>,
    zoom: Cell<f64>,
    /// How many lookups were shown (for the self-test)
    shown_count: Cell<u64>,
    closed: Cell<bool>,
    on_closed: RefCell<Option<Box<dyn FnOnce(&Overlay)>>>,
    on_reopen: RefCell<Option<Box<dyn FnOnce(Reopen)>>>,
}

impl Overlay {
    /// `picture` shown as `display` (its file's bytes and type, or a BMP of a screenshot);
    /// `blocks`: what a saved screen says it has, None to read the picture with OCR; `app`: the
    /// app whose window was in front, whose profile it uses; `on_reopen`: shows the screen again
    /// in a new overlay (another profile chosen for the app)
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        app: &gtk::Application,
        picture: Arc<Picture>,
        display: (glib::Bytes, &'static str),
        placement: Placement,
        title: &str,
        blocks: Option<Vec<ScreenBlock>>,
        in_front: Option<String>,
        on_closed: impl FnOnce(&Overlay) + 'static,
        on_reopen: impl FnOnce(Reopen) + 'static,
    ) -> Rc<Overlay> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        // The profile of the app, in use while this overlay is the one in front; before the results, which read its settings
        let profile = Profiles::new(&*desktop::profiles_store()).for_app(in_front.as_deref());
        let profile_use = active_profile::use_profile(profile);
        let page = Page::new();
        // Not white while the page loads over a dark screen
        page.view.set_background_color(&gdk::RGBA::BLACK);
        let stack = gtk::Overlay::new();
        stack.set_child(Some(&page.view));
        let window = gtk::Window::builder()
            .application(app)
            .title(title)
            .default_width(1280)
            .default_height(800)
            .child(&stack)
            .build();
        let results = ResultsView::new(&window, move |text| {
            let text = text.to_owned();
            with_overlay(id, move |overlay| overlay.toast(&text));
        });
        results.page.view.set_halign(gtk::Align::Start);
        results.page.view.set_valign(gtk::Align::Start);
        results.page.view.set_visible(false);
        stack.add_overlay(&results.page.view);
        let measure = Box::new(translated_text::measure(window.upcast_ref()));
        let overlay = Rc::new(Overlay {
            id,
            window,
            page,
            results,
            picture,
            shown: Served::new(display.0.clone(), display.1),
            display,
            placement: placement.clone(),
            title: title.to_owned(),
            app: in_front,
            profile,
            profile_use,
            blocks: RefCell::new(blocks),
            parts: RefCell::default(),
            joining: Cell::new(false),
            current: RefCell::default(),
            word: Cell::new(None),
            at: Cell::new(None),
            last_message: Cell::new(false),
            panel: RefCell::default(),
            status: RefCell::default(),
            translations: RefCell::default(),
            translated_by: RefCell::default(),
            translation_errors: RefCell::default(),
            translating: RefCell::default(),
            held: RefCell::default(),
            translating_held: RefCell::default(),
            lfm2_queue: RefCell::default(),
            lfm2_asked: RefCell::default(),
            lfm2_failed: RefCell::default(),
            lfm2_running: Cell::new(0),
            lfm2_forced: Cell::new(false),
            models_listener: Cell::new(0),
            translator: Arc::new(tokio::sync::Semaphore::new(TRANSLATING_AT_ONCE)),
            translated_boxes: RefCell::default(),
            translation_error_shown: Cell::new(false),
            layouts: RefCell::default(),
            measure,
            decor: RefCell::default(),
            parsed: RefCell::default(),
            decor_generation: Cell::new(0),
            mark_style: RefCell::new(("background".into(), 35, false)),
            marks_listener: Cell::new(0),
            brief_for: RefCell::default(),
            brief_offset: Cell::new(None),
            brief_word: Cell::new(None),
            brief_timer: RefCell::default(),
            brief_shown: RefCell::default(),
            occurrence_based: OnceCell::new(),
            languages: OnceCell::new(),
            share: RefCell::default(),
            menu_open: Cell::new(false),
            zoom: Cell::new(1.0),
            shown_count: Cell::new(0),
            closed: Cell::new(false),
            on_closed: RefCell::new(Some(Box::new(on_closed))),
            on_reopen: RefCell::new(Some(Box::new(on_reopen))),
        });
        OVERLAYS.with_borrow_mut(|it| it.insert(id, Rc::downgrade(&overlay)));
        let weak = Rc::downgrade(&overlay);
        overlay.page.on_message(move |message| {
            if let Some(overlay) = weak.upgrade() {
                overlay.received(message);
            }
        });
        let weak = Rc::downgrade(&overlay);
        overlay.window.connect_close_request(move |_| {
            if let Some(overlay) = weak.upgrade() {
                overlay.close();
            }
            glib::Propagation::Proceed
        });
        let weak = Rc::downgrade(&overlay);
        overlay.window.connect_is_active_notify(move |window| {
            if window.is_active()
                && let Some(overlay) = weak.upgrade()
                && !overlay.closed.get()
            {
                overlay.profile_use.resume();
            }
        });
        overlay.keys();
        overlay
            .marks_listener
            .set(marks::add_listener(move || with_overlay(id, |overlay| overlay.refresh_decor())));
        // A translation model downloading: how far, while blocks wait for it
        overlay.models_listener.set(offline_translation::add_listener(move || {
            with_overlay(id, |overlay| overlay.update_translating_status())
        }));
        overlay.page.load("overlay.html");
        match placement {
            Placement::FullScreen(monitor) => {
                // GTK 4 has no "always on top": a full-screen window is in front on its monitor
                overlay.window.set_decorated(false);
                overlay.window.fullscreen_on_monitor(&monitor);
                overlay.window.present();
            }
            Placement::Window => {
                // Maximized once shown: asked before, Weston 10 configures it 0×0 and then drops
                // GTK 4.8's connection for not taking that size
                overlay.window.present();
                overlay.window.maximize();
            }
        }
        overlay.page.view.grab_focus();
        overlay
    }

    pub fn window(&self) -> &gtk::Window {
        &self.window
    }

    /// The blocks read (None while they're read)
    pub fn blocks(&self) -> Option<Vec<ScreenBlock>> {
        self.blocks.borrow().clone()
    }

    /// The keys, as the Kotlin's scene's: on the window, before the web views get them
    fn keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(overlay) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            let name = key.to_lower().name().map(|it| it.to_string()).unwrap_or_default();
            if overlay.key_with(&name, control, shift) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.add_controller(keys);
    }

    /// A key pressed (GDK's name: Escape, Right, c…); whether it did something
    pub fn key(self: &Rc<Self>, name: &str, control: bool) -> bool {
        self.key_with(name, control, false)
    }

    /// A key pressed, with Shift or not
    pub fn key_with(self: &Rc<Self>, name: &str, control: bool, shift: bool) -> bool {
        self.hide_brief(false);
        // In the results, the arrows scroll them and Ctrl+C copies what's selected there
        let in_results = self.results.page.view.has_focus();
        let panel = self.panel.borrow().visible;
        match name {
            "Escape" if self.menu_open.get() => {
                self.menu_open.set(false);
                self.page.send(&Call::CloseMenu);
            }
            "Escape" if self.joining.get() => self.set_joining(false),
            "Escape" if panel => self.hide_panel(),
            "Escape" => self.close(),
            "Right" if !in_results => self.step(true),
            "Left" if !in_results => self.step(false),
            "c" if control && !in_results => self.copy_block(),
            "r" if !control => self.read_all(),
            "t" if shift && !control => self.toggle_screen_translation(),
            "t" if !control && panel => self.toggle_translation(),
            "j" if !control && panel => self.set_joining(!self.joining.get()),
            "f" if !control => self.toggle("furigana"),
            "b" if !control => self.toggle("brackets"),
            "m" if !control => self.toggle("marks"),
            "plus" | "equal" | "kp_add" | "KP_Add" if !in_results => self.page.send(&Call::Zoom { factor: Some(WHEEL_ZOOM) }),
            "minus" | "kp_subtract" | "KP_Subtract" if !in_results => self.page.send(&Call::Zoom { factor: Some(1.0 / WHEEL_ZOOM) }),
            "0" | "kp_0" | "KP_0" if !in_results => self.page.send(&Call::Zoom { factor: None }),
            _ => return false,
        }
        true
    }

    fn received(self: &Rc<Self>, message: Message) {
        match message {
            Message::Ready => {
                self_test::note(Event::OverlayLoaded);
                self.page.send(&Call::Show {
                    picture: self.shown.url(),
                    width: self.picture.width,
                    height: self.picture.height,
                });
                self.send_toolbar();
                if self.blocks.borrow().is_none() {
                    self.read_all();
                } else {
                    self.draw();
                    self.refresh_decor();
                }
            }
            Message::Painted => {}
            Message::Shown => self_test::note(Event::OverlayShown),
            Message::Click { x, y, scale } => {
                self.hide_brief(false);
                self.click_at(x, y, scale);
            }
            Message::Area { left, top, right, bottom } => {
                self.hide_brief(false);
                self.read_area(left, top, right, bottom);
            }
            Message::RightClick { x, y } => self.right_click(x, y),
            Message::Hover { x, y } => self.hover(x, y),
            Message::HoverOut => self.hide_brief(false),
            Message::Zoomed { zoom } => self.zoom.set(zoom),
            Message::Slot {
                left,
                top,
                width,
                height,
                visible,
            } => {
                let view = &self.results.page.view;
                view.set_margin_start(left.max(0));
                view.set_margin_top(top.max(0));
                view.set_size_request(width.max(1), height.max(1));
                view.set_visible(visible && self.panel.borrow().visible);
            }
            Message::Button { name } => match name.as_str() {
                "translate" => self.toggle_translation(),
                "translateAll" => self.toggle_screen_translation(),
                "translateAllLfm2" => self.translate_screen_with_lfm2(),
                "share" => self.show_share_menu(),
                "join" => self.set_joining(!self.joining.get()),
                "copy" => self.copy_block(),
                "closePanel" => self.hide_panel(),
                "close" => self.close(),
                "profile" => self.show_profile_menu(),
                other if other.starts_with(TRANSLATE_INTO) => self.toggle_translation_into(&other[TRANSLATE_INTO.len()..]),
                other => self.toggle(other),
            },
            Message::Share { section, target } => self.share(section, target),
            Message::Profile { id } => self.choose_profile(id),
            Message::NewProfile { name } => self.new_profile(&name),
            Message::Menu { open } => self.menu_open.set(open),
            Message::Close => self.close(),
        }
    }

    pub fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        marks::remove_listener(self.marks_listener.get());
        offline_translation::remove_listener(self.models_listener.get());
        self.lfm2_queue.borrow_mut().clear();
        if let Some(timer) = self.brief_timer.take() {
            timer.remove();
        }
        self.translator.close();
        self.results.close();
        OVERLAYS.with_borrow_mut(|it| it.remove(&self.id));
        self.window.close();
        self.profile_use.release();
        if let Some(on_closed) = self.on_closed.take() {
            on_closed(self);
        }
        self_test::note(Event::OverlayClosed);
    }

    fn status(&self, text: Option<&str>) {
        self.status.replace(text.map(str::to_owned));
        self.page.send(&Call::Status { text });
    }

    pub fn toast(&self, text: &str) {
        self.page.send(&Call::Toast { text });
    }

    // ---- Reading ---------------------------------------------------------------------------------

    fn read_all(self: &Rc<Self>) {
        self.blocks.replace(None);
        self.decor.borrow_mut().clear();
        self.parts.borrow_mut().clear();
        self.current.replace(None);
        self.word.set(None);
        self.set_joining(false);
        self.hide_panel();
        self.status(Some("Reading…"));
        self.draw();
        let picture = self.picture.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let started = std::time::Instant::now();
            let read = runtime::run(async move { tokio::task::spawn_blocking(move || ocr::read(&picture)).await }).await;
            let read = read.unwrap_or_else(|it| Err(format!("OCR stopped: {it}")));
            let Some(overlay) = weak.upgrade().filter(|it| !it.closed.get()) else {
                return;
            };
            match read {
                Ok(blocks) => {
                    let empty = blocks.is_empty();
                    overlay.blocks.replace(Some(blocks));
                    overlay.refresh_decor();
                    if empty {
                        overlay.status(Some("No Japanese text found"));
                        let weak = Rc::downgrade(&overlay);
                        glib::timeout_add_local_once(Duration::from_millis(2500), move || {
                            if let Some(overlay) = weak.upgrade()
                                && overlay.blocks.borrow().as_ref().is_some_and(Vec::is_empty)
                            {
                                overlay.status(None);
                            }
                        });
                    } else {
                        overlay.status(None);
                    }
                    overlay.request_translations();
                }
                Err(error) => {
                    log::error!("OCR failed: {error}");
                    overlay.blocks.replace(Some(Vec::new()));
                    overlay.status(Some(&format!("OCR failed: {error}")));
                }
            }
            overlay.draw();
            self_test::note(Event::Read(started.elapsed()));
        });
    }

    /// Reads the area dragged over from it alone; what it reads takes the place of the blocks in it
    fn read_area(self: &Rc<Self>, left: f32, top: f32, right: f32, bottom: f32) {
        let area = PixelBox::new(
            (left.min(right) as i32).max(0),
            (top.min(bottom) as i32).max(0),
            (left.max(right) as i32).min(self.picture.width),
            (top.max(bottom) as i32).min(self.picture.height),
        );
        if area.width() < 4 || area.height() < 4 {
            return self.draw();
        }
        self.status(Some("Reading the area…"));
        self.draw();
        let picture = self.picture.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let read = runtime::run(async move { tokio::task::spawn_blocking(move || ocr::read_area(&picture, area)).await }).await;
            let read = read.unwrap_or_else(|it| Err(format!("OCR stopped: {it}")));
            let Some(overlay) = weak.upgrade().filter(|it| !it.closed.get()) else {
                return;
            };
            overlay.status(None);
            match read {
                Ok(found) => {
                    let mut blocks: Vec<ScreenBlock> = overlay
                        .blocks
                        .borrow()
                        .iter()
                        .flatten()
                        .filter(|b| !area.contains_point((b.bounds.left + b.bounds.right) / 2, (b.bounds.top + b.bounds.bottom) / 2))
                        .cloned()
                        .collect();
                    let single = (found.len() == 1).then(|| found[0].clone());
                    blocks.extend(found.iter().cloned());
                    overlay.blocks.replace(Some(blocks));
                    overlay.refresh_decor();
                    overlay.request_translations();
                    if found.is_empty() {
                        overlay.toast("No Japanese text found there");
                    } else if let Some(block) = single {
                        overlay.look_up(block, 0);
                    }
                }
                Err(error) => {
                    log::error!("OCR failed: {error}");
                    overlay.toast(&format!("OCR failed: {error}"));
                }
            }
            overlay.draw();
        });
    }

    // ---- Looking up ------------------------------------------------------------------------------

    /// The blocks a block was joined from, or itself
    fn parts_of(&self, block: &ScreenBlock) -> Vec<ScreenBlock> {
        self.parts
            .borrow()
            .iter()
            .find(|(joined, _)| joined == block)
            .map(|(_, parts)| parts.clone())
            .unwrap_or_else(|| vec![block.clone()])
    }

    /// The smallest block with a part at picture point (`x`, `y`)
    fn block_in(&self, x: f32, y: f32) -> Option<ScreenBlock> {
        let (px, py) = (x as i32, y as i32);
        let blocks = self.blocks.borrow();
        blocks
            .iter()
            .flatten()
            .filter(|b| self.parts_of(b).iter().any(|it| it.bounds.contains_point(px, py)))
            .min_by_key(|it| i64::from(it.bounds.width()) * i64::from(it.bounds.height()))
            .cloned()
    }

    /// A click at (`x`, `y`) of the picture: the translation drawn over a block there, else the
    /// smallest block it's in, else the nearest within a few of the window's pixels; while
    /// joining, the block is joined on
    pub fn click_at(self: &Rc<Self>, x: f32, y: f32, scale: f32) {
        if self.blocks.borrow().is_none() {
            return;
        }
        let translated = self.translated_at(x, y);
        let block = translated.clone().or_else(|| self.block_in(x, y)).or_else(|| {
            let blocks = self.blocks.borrow();
            blocks
                .iter()
                .flatten()
                .map(|it| (it, distance(&it.bounds, x, y)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, d)| *d < NEAR / scale.max(0.01))
                .map(|(it, _)| it.clone())
        });
        let Some(block) = block else {
            return if self.joining.get() { self.set_joining(false) } else { self.hide_panel() };
        };
        if self.joining.get() {
            return self.join_block(&block);
        }
        let offset = if translated.is_some() { 0 } else { character_at(&block, x, y).unwrap_or(0) };
        self.look_up(block, offset);
    }

    /// A right click: on a block, its translation drawn over it, or its text again; elsewhere it closes the overlay
    fn right_click(self: &Rc<Self>, x: f32, y: f32) {
        self.hide_brief(false);
        let Some(block) = self.translated_at(x, y).or_else(|| self.block_in(x, y)) else {
            return self.close();
        };
        self.translated_boxes.borrow_mut().hold(&block.text);
        self.translation_error_shown.set(false);
        self.translation_errors.borrow_mut().remove(&block.text);
        // As a box long-pressed on the phone: with LFM2 where it's set up, even below Firefox's models
        if self.translated_boxes.borrow().shows(&block.text) && block.has_japanese() {
            self.translate_held(&block.text);
        }
        self.request_translations();
        let current = self.current.borrow().as_ref() == Some(&block);
        if current && self.panel.borrow().visible && self.translated_boxes.borrow().shows(&block.text) {
            self.show_translation(&block);
        }
        self.draw();
    }

    /// Looks up the word at `offset` of `block`'s text
    pub fn look_up(self: &Rc<Self>, block: ScreenBlock, offset: usize) {
        self.at.set(Some((offset, offset + 1)));
        self.look_up_then(block, offset, move |overlay, block, outcome| overlay.show(&block, outcome));
    }

    /// Looks up the word at `offset` of `block`'s text, then `then`
    fn look_up_then(self: &Rc<Self>, block: ScreenBlock, offset: usize, then: impl Fn(&Rc<Overlay>, ScreenBlock, Lookup) + Send + Sync + Clone + 'static) {
        self.results.set_screenshots(self.screenshots(&block));
        self.current.replace(Some(block.clone()));
        let id = self.id;
        let text = block.text.clone();
        self.results.look_up(&text, offset, Some(self.id), move |outcome| {
            let (block, then) = (block.clone(), then.clone());
            with_overlay(id, move |overlay| then(overlay, block, outcome));
        });
    }

    fn show(self: &Rc<Self>, block: &ScreenBlock, outcome: Lookup) {
        self.shown_count.set(self.shown_count.get() + 1);
        let message = match outcome {
            Lookup::Message(text) => {
                self.word.set(None);
                self.last_message.set(true);
                Some(text)
            }
            Lookup::Found(found) => {
                let word = (found.result.start, found.result.end);
                self.word.set(Some(word));
                self.at.set(Some(word));
                self.last_message.set(false);
                self.results.show(&found);
                self.reveal(block, word.0, word.1);
                None
            }
        };
        let shown_before = {
            let panel = self.panel.borrow();
            panel.visible && panel.translation.is_some()
        };
        let store = desktop::preferences("translation");
        let settings = TranslationSettings::new(&*store);
        let auto = settings.auto();
        // Clicked: LFM2 translates it next, if it's waiting
        self.lfm2_first(&block.text);
        {
            let mut panel = self.panel.borrow_mut();
            let more = settings.more_targets();
            if panel.text != block.text || panel.more.iter().map(|it| &it.code).ne(more.iter()) {
                panel.more = more
                    .into_iter()
                    .map(|code| MoreTranslation {
                        name: TargetLanguage::of(&code).name.into(),
                        code,
                        translation: None,
                    })
                    .collect();
            }
            panel.target = settings.target();
            panel.visible = true;
            panel.block = bounds(block);
            panel.text = block.text.clone();
            panel.message = message;
            panel.joining = self.joining.get();
        }
        if shown_before || auto || self.translated_boxes.borrow().shows(&block.text) {
            self.show_translation(block);
        } else {
            self.panel.borrow_mut().translation = None;
            self.send_panel();
        }
        self.draw();
    }

    fn send_panel(&self) {
        self.panel.borrow_mut().joining = self.joining.get();
        self.page.send(&Call::Panel {
            panel: &self.panel.borrow(),
        });
    }

    /// Zoomed in, the picture moved just so far that `block`'s characters `start` to `end` show
    fn reveal(&self, block: &ScreenBlock, start: usize, end: usize) {
        let a = area_of(block, start, end);
        self.page.send(&Call::Reveal {
            area: [a.left, a.top, a.right, a.bottom],
        });
    }

    // ---- Moving through the words -----------------------------------------------------------------

    /// The next word, or the one before: the words as the dictionaries split the text, as for its
    /// furigana, punctuation skipped. Past a block's last word on to the next block's first, in
    /// reading order, and before its first back to the last of the one before, so a page or a
    /// manga's speech bubbles read through with the arrows. At the screen's first or last word
    /// the word stays.
    pub fn step(self: &Rc<Self>, next: bool) {
        let Some(block) = self.current.borrow().clone() else { return };
        let from = self.at.get().unwrap_or((0, 0));
        let origin = (block.clone(), from.0);
        self.step_from(block, from, next, 0, origin);
    }

    /// The word after `from` in `block`, or before it, looked up; one the dictionaries don't
    /// have (a particle a small dictionary lacks) is passed over, so the arrows go from word to word
    fn step_from(self: &Rc<Self>, block: ScreenBlock, (start, end): Range, next: bool, hops: usize, origin: (ScreenBlock, usize)) {
        let of = block.clone();
        self.words_of(&of, move |overlay, words| {
            if overlay.current.borrow().as_ref() != Some(&block) {
                return;
            }
            let Some(words) = words else {
                // Without the words (no dictionaries): by the lookup's own ends
                let offset = if next { end as i64 } else { start as i64 - 1 };
                if offset >= 0 && (offset as usize) < block.text.chars().count() {
                    overlay.look_up(block, offset as usize);
                }
                return;
            };
            let in_block = if next {
                words.iter().copied().find(|w| w.0 >= end && w.0 > start)
            } else {
                words.iter().copied().rfind(|w| w.0 < start)
            };
            match in_block {
                Some(word) => overlay.step_to(block, word, next, hops, origin),
                None => overlay.step_block(block, next, hops, origin),
            }
        });
    }

    /// On to the first word of the block after `from` in reading order, or the last of the one
    /// before; `origin`: the word the arrow was pressed on
    fn step_block(self: &Rc<Self>, from: ScreenBlock, next: bool, hops: usize, origin: (ScreenBlock, usize)) {
        let list: Vec<ScreenBlock> = self.blocks.borrow().iter().flatten().filter(|it| it.has_japanese()).cloned().collect();
        let Some(index) = list.iter().position(|it| *it == from) else { return };
        let items: Vec<Item> = list.iter().map(|it| Item::new(it.bounds, screen_decor::is_vertical(it))).collect();
        let Some(other) = reading_order::step(&items, index, next).map(|i| list[i].clone()) else {
            self.toast(if next { "The screen's last word" } else { "The screen's first word" });
            // Passed over words to the end: back to the word it was on
            if hops > 0 {
                self.look_up(origin.0, origin.1);
            }
            return;
        };
        let of = other.clone();
        self.words_of(&of, move |overlay, words| {
            if overlay.current.borrow().as_ref() != Some(&from) {
                return;
            }
            let target = words.and_then(|it| if next { it.first().copied() } else { it.last().copied() });
            match target {
                None => {
                    let offset = if next { 0 } else { other.text.chars().count().saturating_sub(1) };
                    overlay.look_up(other, offset);
                }
                Some(word) => overlay.step_to(other, word, next, hops, origin),
            }
        });
    }

    /// `word` of `block` looked up, stepped to; if the dictionaries don't have it, on past it
    fn step_to(self: &Rc<Self>, block: ScreenBlock, word: Range, next: bool, hops: usize, origin: (ScreenBlock, usize)) {
        self.look_up_then(block, word.0, move |overlay, block, outcome| {
            if matches!(outcome, Lookup::Message(_)) && hops < MAX_HOPS {
                return overlay.step_from(block, word, next, hops + 1, origin.clone());
            }
            overlay.at.set(Some((word.0, word.0 + 1)));
            overlay.show(&block, outcome);
        });
    }

    /// `block`'s words with Japanese in them (start and end in its text), as the dictionaries
    /// split it; None if it can't be split
    fn words_of(self: &Rc<Self>, block: &ScreenBlock, then: impl FnOnce(&Rc<Overlay>, Option<Vec<Range>>) + Send + 'static) {
        let known = self.parsed.borrow().get(&block.text).map(|it| block_words::of(&block.text, it));
        if let Some(words) = known {
            return then(self, words);
        }
        let id = self.id;
        let text = block.text.clone();
        self.results.parse(&block.text, move |segments| {
            with_overlay(id, move |overlay| {
                let words = block_words::of(&text, &segments);
                overlay.parsed.borrow_mut().insert(text, segments);
                then(overlay, words);
            });
        });
    }

    /// The word the results are of (start and end in the block's text)
    pub fn word(&self) -> Option<Range> {
        self.word.get()
    }

    /// The word the results are of, and the block's text, while the results show
    pub fn shown_word(&self) -> Option<String> {
        let (start, end) = self.word.get()?;
        let current = self.current.borrow();
        Some(current.as_ref()?.text.chars().skip(start).take(end - start).collect())
    }

    pub fn shown_text(&self) -> Option<String> {
        self.current.borrow().as_ref().map(|it| it.text.clone()).filter(|_| self.panel.borrow().visible)
    }

    /// How many lookups were shown
    pub fn shown_count(&self) -> u64 {
        self.shown_count.get()
    }

    // ---- Joining blocks ----------------------------------------------------------------------------

    /// Join, in the panel: a click on another block joins it onto the end of the panel's
    /// ([Overlay::join_block]), and the next onto that, until Join (a ✓ meanwhile) is clicked
    /// again, Esc, or a click outside the blocks. The other blocks have a + at their corner, and
    /// the panel has only the text and the translation meanwhile, not the results, to cover fewer
    /// of them.
    fn set_joining(&self, on: bool) {
        if self.joining.get() == on || (on && (self.current.borrow().is_none() || !self.panel.borrow().visible)) {
            return;
        }
        self.joining.set(on);
        self.send_panel();
        self.draw();
    }

    pub fn joining(&self) -> bool {
        self.joining.get()
    }

    /// A block clicked while joining: joined onto the end of the panel's, as one block
    /// ([block_join::join]), which the panel then shows, with the word looked up in it again, so
    /// its sentence goes on into the block joined; translated if either was. Blocks stay joined
    /// until the screen is read again.
    fn join_block(self: &Rc<Self>, block: &ScreenBlock) {
        let Some(shown) = self.current.borrow().clone() else { return };
        if *block == shown {
            return;
        }
        let joined = block_join::join(&shown, block);
        let parts: Vec<ScreenBlock> = self.parts_of(&shown).into_iter().chain(self.parts_of(block)).collect();
        {
            let mut all = self.parts.borrow_mut();
            all.retain(|(it, _)| *it != shown && it != block);
            all.push((joined.clone(), parts));
        }
        let blocks: Vec<ScreenBlock> = self
            .blocks
            .borrow()
            .iter()
            .flatten()
            .filter(|it| *it != block)
            .map(|it| if *it == shown { joined.clone() } else { it.clone() })
            .collect();
        self.blocks.replace(Some(blocks));
        self.translated_boxes.borrow_mut().made_from(&joined.text, &[&shown.text, &block.text]);
        self.refresh_decor();
        self.request_translations();
        let offset = self.word.get().map_or(0, |it| it.0);
        self.look_up(joined, offset);
    }

    // ---- Translating -----------------------------------------------------------------------------

    fn toggle_translation(self: &Rc<Self>) {
        let Some(block) = self.current.borrow().clone() else { return };
        if self.panel.borrow().translation.is_some() {
            self.panel.borrow_mut().translation = None;
            self.send_panel();
        } else {
            self.show_translation(&block);
        }
    }

    /// A further language's button: the block's translation into `code` under the first
    /// language's, by the translation services, or hidden again
    fn toggle_translation_into(self: &Rc<Self>, code: &str) {
        let Some(block) = self.current.borrow().clone() else { return };
        let shown = {
            let mut panel = self.panel.borrow_mut();
            let Some(more) = panel.more.iter_mut().find(|it| it.code == code) else {
                return;
            };
            let shown = more.translation.is_some();
            more.translation = if shown { None } else { Some("Translating…".into()) };
            shown
        };
        self.send_panel();
        if shown {
            return;
        }
        let (text, code) = (block.text.clone(), code.to_owned());
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (source, target) = (screen_translation::source(&text), code.clone());
            let done = runtime::run(async move { translations::translate_into(&source, &target, Purpose::Single).await }).await;
            let Some(overlay) = weak.upgrade().filter(|it| !it.closed.get()) else {
                return;
            };
            if overlay.current.borrow().as_ref().is_none_or(|it| it.text != text) {
                return;
            }
            if let Some(more) = overlay
                .panel
                .borrow_mut()
                .more
                .iter_mut()
                .find(|it| it.code == code && it.translation.is_some())
            {
                more.translation = Some(match done {
                    Ok(translated) => translated.text,
                    Err(error) => format!("Can't translate: {error}"),
                });
            }
            overlay.send_panel();
        });
    }

    /// `block`'s translation above its results, by the translation services
    fn show_translation(self: &Rc<Self>, block: &ScreenBlock) {
        let known = self.translations.borrow().get(&block.text).cloned();
        if let Some(text) = known {
            self.panel.borrow_mut().translation = Some(text);
            return self.send_panel();
        }
        // Tried again: a service may answer now
        self.translation_errors.borrow_mut().remove(&block.text);
        self.panel.borrow_mut().translation = Some("Translating…".into());
        self.send_panel();
        self.translate(&block.text, Purpose::Single);
    }

    /// `text` translated as one piece (core's ScreenTranslation.source), three at a time, then
    /// shown where it's wanted: for the screen (文A) without LFM2, for the panel by the services in
    /// their order
    fn translate(self: &Rc<Self>, text: &str, purpose: Purpose) {
        if self.translations.borrow().contains_key(text)
            || self.translation_errors.borrow().contains_key(text)
            || !self.translating.borrow_mut().insert(text.to_owned())
        {
            return;
        }
        let text = text.to_owned();
        let semaphore = self.translator.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let source = screen_translation::source(&text);
            let done = runtime::run(async move {
                let Ok(_permit) = semaphore.acquire_owned().await else { return Err("closed".to_string()) };
                translations::translate(&source, purpose).await
            })
            .await;
            let Some(overlay) = weak.upgrade() else { return };
            overlay.translating.borrow_mut().remove(&text);
            if overlay.closed.get() {
                return;
            }
            overlay.translated(&text, done);
        });
        self.update_translating_status();
    }

    /// A translation of `text` back, or why there's none: kept unless the block has LFM2's
    /// already, or is held and its own translation is coming, and shown where it's wanted
    fn translated(self: &Rc<Self>, text: &str, done: Result<translations::Translated, String>) {
        let failed = done.is_err();
        let held = self.translating_held.borrow().contains(text);
        let kept = self.translations.borrow().contains_key(text) && (held || self.translated_by.borrow().get(text).is_some_and(|it| it == "lfm2"));
        match done {
            Ok(translated) if !kept => {
                self.translations.borrow_mut().insert(text.to_owned(), translated.text);
                self.translated_by.borrow_mut().insert(text.to_owned(), translated.service.type_);
                self.translation_errors.borrow_mut().remove(text);
            }
            Ok(_) => {}
            Err(error) => {
                if !self.translations.borrow().contains_key(text) {
                    self.translation_errors.borrow_mut().insert(text.to_owned(), format!("Can't translate: {error}"));
                }
            }
        }
        let current = self.current.borrow().as_ref().is_some_and(|it| it.text == text);
        if current && self.panel.borrow().translation.is_some() {
            let shown = self
                .translations
                .borrow()
                .get(text)
                .or(self.translation_errors.borrow().get(text))
                .cloned();
            self.panel.borrow_mut().translation = shown;
            self.send_panel();
        }
        if failed && self.translated_boxes.borrow().shows(text) && !self.translation_error_shown.replace(true) {
            let error = self.translation_errors.borrow().get(text).cloned().unwrap_or_default();
            if !error.is_empty() {
                self.toast(error.lines().next().unwrap_or_default());
            }
        }
        self.update_translating_status();
        self.draw();
    }

    /// A block right clicked: translated on its own, with LFM2 first where it's set up (as a box
    /// long-pressed on the phone), in place of the screen's translation once it's back
    fn translate_held(self: &Rc<Self>, text: &str) {
        if !self.held.borrow_mut().insert(text.to_owned()) || !self.translating_held.borrow_mut().insert(text.to_owned()) {
            return;
        }
        let text = text.to_owned();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let source = screen_translation::source(&text);
            let done = runtime::run(async move { translations::translate(&source, Purpose::Held).await }).await;
            let Some(overlay) = weak.upgrade() else { return };
            overlay.translating_held.borrow_mut().remove(&text);
            if overlay.closed.get() {
                return;
            }
            if done.is_ok() {
                // In place of what the screen had
                overlay.translations.borrow_mut().remove(&text);
            }
            overlay.translated(&text, done);
        });
        self.update_translating_status();
    }

    /// Translate on the toolbar: every block's translation drawn over it, or none
    fn toggle_screen_translation(self: &Rc<Self>) {
        self.translated_boxes.borrow_mut().toggle_all();
        self.translation_error_shown.set(false);
        self.translation_errors.borrow_mut().clear();
        if self.translated_boxes.borrow().all {
            let (services, _, _) = translations::settings();
            let screen = services.iter().any(|it| it.in_place() && it.type_ != "lfm2");
            if !screen && services.iter().any(|it| it.type_ == "lfm2") {
                self.toast("LFM2 translates the whole screen only with a right click on 文A. Add Firefox's models or another service to translate it with a click.");
            }
        }
        self.request_translations();
        let current = self.current.borrow().clone();
        if let Some(block) = current
            && self.panel.borrow().visible
            && self.translated_boxes.borrow().shows(&block.text)
        {
            self.show_translation(&block);
        }
        self.send_toolbar();
        self.draw();
    }

    /// A right click on the toolbar's 文A (文A held on the phone): every block translated over it
    /// by LFM2, one after another, Firefox's models' translations meanwhile
    fn translate_screen_with_lfm2(self: &Rc<Self>) {
        if let Some(why) = offline_translation::lfm2_unavailable() {
            return self.toast(why);
        }
        if !offline_translation::lfm2_ready() {
            return self.toast("LFM2's model isn't downloaded: Hiroi's Settings → Translation");
        }
        if !self.translated_boxes.borrow().all {
            self.translated_boxes.borrow_mut().toggle_all();
        }
        self.translation_error_shown.set(false);
        self.lfm2_forced.set(true);
        // Those it has made already, in place of the services' now
        let made: Vec<(String, String)> = self
            .blocks
            .borrow()
            .iter()
            .flatten()
            .filter_map(|it| {
                let (_, target, _) = translations::settings();
                translations::cached_lfm2(&it.text, &target, hiroi_core::translation::translation_service::TargetLanguage::JAPANESE)
                    .map(|done| (screen_translation::source(&it.text), done))
            })
            .collect();
        for (source, done) in made {
            self.lfm2_translated(&source, done);
        }
        self.request_translations();
        self.start_lfm2_pass(true);
        self.send_toolbar();
        self.draw();
    }

    /// The blocks to show translated whose translation isn't there yet, sent off; and the blocks'
    /// sentences to LFM2 in the background, where it's on
    fn request_translations(self: &Rc<Self>) {
        let texts: Vec<String> = self
            .blocks
            .borrow()
            .iter()
            .flatten()
            .filter(|it| it.has_japanese() && self.translated_boxes.borrow().shows(&it.text) && !self.translating_held.borrow().contains(&it.text))
            .map(|it| it.text.clone())
            .collect();
        for text in texts {
            self.translate(&text, Purpose::Screen);
        }
        self.update_translating_status();
        self.start_lfm2_pass(false);
    }

    /// Every block's text that's a sentence (not a label, which LFM2 translates worse than
    /// Firefox's models: 保存, "Preservation") translated by LFM2 in the background into the first
    /// language, up to four at once, as the overlay opens and as OCR adds blocks, unless that's off
    /// (TranslationSettings.background) or LFM2 isn't here; `all` (文A right clicked): every block.
    /// In reading order, the block clicked first ([Overlay::lfm2_first]). Firefox's models then give
    /// way to its translations (translations::cached_lfm2), and those drawn are replaced as they
    /// come, as on the phone.
    fn start_lfm2_pass(self: &Rc<Self>, all: bool) {
        let background = TranslationSettings::new(&*desktop::preferences("translation")).background();
        if !(background || all) || !offline_translation::lfm2_usable() {
            return;
        }
        let texts: Vec<String> = {
            let blocks = self.blocks.borrow();
            let list: Vec<&ScreenBlock> = blocks.iter().flatten().collect();
            let items: Vec<Item> = list.iter().map(|it| Item::new(it.bounds, screen_decor::is_vertical(it))).collect();
            let mut texts: Vec<String> = Vec::new();
            for i in reading_order::of(&items) {
                let text = screen_translation::source(&list[i].text);
                let sentence = text.chars().count() >= LFM2_MIN_LENGTH || text.chars().any(|c| SENTENCE_MARKS.contains(c));
                if text.chars().any(japanese::is_japanese) && (all || sentence) && !texts.contains(&text) {
                    texts.push(text);
                }
            }
            texts
        };
        {
            let mut asked = self.lfm2_asked.borrow_mut();
            let mut queue = self.lfm2_queue.borrow_mut();
            for text in &texts {
                if asked.insert(text.clone()) {
                    queue.push_back(text.clone());
                }
            }
            // In reading order, those not on the screen any more last
            queue
                .make_contiguous()
                .sort_by_key(|it| texts.iter().position(|text| text == it).unwrap_or(usize::MAX));
        }
        self.lfm2_more();
    }

    /// `text`'s block (clicked) translated by LFM2 before the others waiting, if it's waiting
    fn lfm2_first(&self, text: &str) {
        let source = screen_translation::source(text);
        let mut queue = self.lfm2_queue.borrow_mut();
        if let Some(i) = queue.iter().position(|it| *it == source) {
            let first = queue.remove(i).expect("found");
            queue.push_front(first);
        }
    }

    /// The next blocks waiting sent to LFM2, as long as fewer than [LFM2_AT_ONCE] are on their way
    fn lfm2_more(self: &Rc<Self>) {
        let mut started = false;
        while self.lfm2_running.get() < LFM2_AT_ONCE {
            let Some(text) = self.lfm2_queue.borrow_mut().pop_front() else {
                break;
            };
            self.lfm2_running.set(self.lfm2_running.get() + 1);
            started = true;
            let weak = Rc::downgrade(self);
            glib::spawn_future_local(async move {
                let source = text.clone();
                let done = runtime::run(async move { translations::translate_lfm2(&source, None).await }).await;
                let Some(overlay) = weak.upgrade().filter(|it| !it.closed.get()) else {
                    return;
                };
                overlay.lfm2_running.set(overlay.lfm2_running.get() - 1);
                match done {
                    Ok(translation) => overlay.lfm2_translated(&text, translation),
                    Err(error) => {
                        log::warn!("LFM2 couldn't translate a block in the background: {error}");
                        overlay.lfm2_failed.borrow_mut().insert(text);
                    }
                }
                overlay.lfm2_more();
                overlay.send_toolbar();
            });
        }
        if started {
            self.send_toolbar();
        }
    }

    /// LFM2's translation of a block's `source` back from the background: drawn over the blocks
    /// with that text instead of Firefox's (not instead of a service's, such as DeepL's), and in
    /// the panel if it shows that block's
    fn lfm2_translated(self: &Rc<Self>, source: &str, translation: String) {
        let texts: Vec<String> = self
            .blocks
            .borrow()
            .iter()
            .flatten()
            .filter(|it| screen_translation::source(&it.text) == source)
            .map(|it| it.text.clone())
            .collect();
        let mut changed = false;
        for text in texts {
            let by = self.translated_by.borrow().get(&text).cloned();
            let instead = by.as_deref() == Some("firefox") || (self.lfm2_forced.get() && by.as_deref() != Some("lfm2"));
            if instead && !self.held.borrow().contains(&text) {
                self.translations.borrow_mut().insert(text.clone(), translation.clone());
                self.translated_by.borrow_mut().insert(text.clone(), "lfm2".into());
                changed = true;
                let current = self.current.borrow().as_ref().is_some_and(|it| it.text == text);
                if current && self.panel.borrow().translation.is_some() {
                    self.panel.borrow_mut().translation = Some(translation.clone());
                    self.send_panel();
                }
            }
        }
        if changed {
            self.draw();
        }
    }

    /// The blocks' translations by LFM2 (the self-test's), and how many it has still to make
    pub fn lfm2_translations(&self) -> (Vec<(String, String)>, usize) {
        let by = self.translated_by.borrow();
        let translations = self.translations.borrow();
        let made = by
            .iter()
            .filter(|(_, service)| *service == "lfm2")
            .filter_map(|(text, _)| Some((text.clone(), translations.get(text)?.clone())))
            .collect();
        (made, self.lfm2_queue.borrow().len() + self.lfm2_running.get())
    }

    /// The toolbar's 文A's mark of LFM2's background translations: none (none asked, or a
    /// service's translations), ✧ while they're coming in, ✦ once they're all there; and its tip
    fn lfm2_badge(&self) -> (&'static str, String) {
        let asked = self.lfm2_asked.borrow().len();
        if asked == 0 {
            return ("", String::new());
        }
        let failed = self.lfm2_failed.borrow().len();
        let waiting = self.lfm2_queue.borrow().len() + self.lfm2_running.get();
        let done = asked.saturating_sub(waiting + failed);
        if waiting > 0 {
            ("✧", format!("LFM2 is translating the blocks' sentences in the background: {done} of {asked}"))
        } else if done > 0 {
            ("✦", format!("The blocks' sentences are translated by LFM2 ({done})"))
        } else {
            ("", String::new())
        }
    }

    fn update_translating_status(&self) {
        let waiting = {
            let translating = self.translating.borrow();
            let held = self.translating_held.borrow();
            let boxes = self.translated_boxes.borrow();
            self.blocks
                .borrow()
                .iter()
                .flatten()
                .filter(|it| (translating.contains(&it.text) || held.contains(&it.text)) && boxes.shows(&it.text))
                .count()
        };
        if waiting > 0 {
            let downloading = offline_translation::downloading();
            self.status(Some(&downloading.unwrap_or_else(|| format!("Translating… {waiting}"))));
        } else if self
            .status
            .borrow()
            .as_deref()
            .is_some_and(|it| it.starts_with("Translating") || it.starts_with("Downloading Firefox"))
        {
            self.status(None);
        }
    }

    /// `block`'s translation laid out over it: over all of it, or where its parts are apart
    /// (speech bubbles joined), each its share
    fn translated_layout(&self, block: &ScreenBlock) -> Option<Rc<Vec<TranslatedText>>> {
        let translation = self.translations.borrow().get(&block.text).cloned()?;
        let all = self.parts_of(block);
        let key = format!("{translation}\u{0}{}\u{0}{:?}", block.text, all.iter().map(|it| it.bounds).collect::<Vec<_>>());
        if let Some(laid) = self.layouts.borrow().get(&key) {
            return Some(laid.clone());
        }
        let room = BoxF::new(0.0, 0.0, self.picture.width as f32, self.picture.height as f32);
        let areas: Vec<BoxF> = all.iter().map(translated_text::text_area).collect();
        let groups: Vec<Vec<ScreenBlock>> = block_join::groups(&areas).into_iter().map(|g| g.into_iter().map(|i| all[i].clone()).collect()).collect();
        let laid: Vec<TranslatedText> = if groups.len() == 1 {
            vec![TranslatedText::of(&all, &translation, room, &*self.measure)]
        } else {
            let weights: Vec<i32> = groups.iter().map(|g| g.iter().map(|it| it.text.chars().count() as i32).sum()).collect();
            screen_translation::split(&translation, &weights)
                .into_iter()
                .zip(&groups)
                .filter(|(piece, _)| !piece.trim().is_empty())
                .map(|(piece, group)| TranslatedText::of(group, &piece, room, &*self.measure))
                .collect()
        };
        let laid = Rc::new(laid);
        self.layouts.borrow_mut().insert(key, laid.clone());
        Some(laid)
    }

    /// The block whose translation drawn over it has picture point (`x`, `y`)
    fn translated_at(&self, x: f32, y: f32) -> Option<ScreenBlock> {
        let blocks = self.blocks.borrow().clone()?;
        blocks.into_iter().find(|b| {
            self.translated_boxes.borrow().shows(&b.text)
                && self
                    .translated_layout(b)
                    .is_some_and(|laid| laid.iter().any(|it| x >= it.area.left && x < it.area.right && y >= it.area.top && y < it.area.bottom))
        })
    }

    /// The translation of the block the results are of, once it's there
    pub fn shown_translation(&self) -> Option<String> {
        let current = self.current.borrow();
        self.translations.borrow().get(&current.as_ref()?.text).cloned()
    }

    // ---- Sharing ---------------------------------------------------------------------------------

    /// Share, as the phone's: which text (the word, its sentence, the block, all blocks or the
    /// block's translation), each to copy or to send to a share target ([share_targets]: DeepL,
    /// ChatGPT…, links opened in the browser)
    fn show_share_menu(&self) {
        let Some(block) = self.current.borrow().clone() else { return };
        let targets = share_targets::usable(&*desktop::preferences(share_targets::PREFS));
        let short = |text: &str| {
            let text = text.replace('\n', " ");
            if text.chars().count() > 18 { format!("{}…", text.chars().take(17).collect::<String>()) } else { text }
        };
        let mut texts = Vec::new();
        let mut labels = Vec::new();
        let chars: Vec<char> = block.text.chars().collect();
        if let Some((start, end)) = self.word.get() {
            let word: String = chars[start.min(chars.len())..end.min(chars.len())].iter().collect();
            let (from, to) = yomitan_note_data::sentence(&block.text, start, end, &SentenceParsing::default());
            let sentence: String = chars[from.min(chars.len())..to.min(chars.len())].iter().collect();
            labels.push(format!("Word: {}", short(&word)));
            texts.push(ShareText::Text(word.clone()));
            if sentence != word {
                labels.push(format!("Sentence: {}", short(&sentence)));
                texts.push(ShareText::Text(sentence));
            }
        }
        labels.push(format!("Block: {}", short(&block.text)));
        texts.push(ShareText::Text(block.text.clone()));
        let all = self.all_text();
        if all != block.text {
            labels.push("All blocks".into());
            texts.push(ShareText::Text(all));
        }
        labels.push(match self.translations.borrow().get(&block.text) {
            Some(it) => format!("Translation: {}", short(it)),
            None => "Translation".into(),
        });
        texts.push(ShareText::Translation(Box::new(block)));
        let items: Vec<String> = std::iter::once("Copy".to_string()).chain(targets.iter().map(|it| it.name.clone())).collect();
        let sections: Vec<ShareSection> = labels
            .into_iter()
            .map(|label| ShareSection {
                label,
                items: items.clone(),
            })
            .collect();
        self.page.send(&Call::ShareMenu { sections: &sections });
        self.menu_open.set(true);
        self.share.replace((texts, targets, sections));
    }

    /// Share's menu as last shown: each section's label and what it goes to
    pub fn share_sections(&self) -> Vec<ShareSection> {
        self.share.borrow().2.clone()
    }

    /// Share's section `section` copied, or sent to `target`
    pub fn share(self: &Rc<Self>, section: usize, target: Option<usize>) {
        self.menu_open.set(false);
        let (text, target) = {
            let share = self.share.borrow();
            let Some(text) = share.0.get(section).cloned() else { return };
            (text, target.and_then(|i| share.1.get(i).cloned()))
        };
        let send = move |overlay: &Overlay, text: &str| match &target {
            Some(target) => share_targets::send(target, text),
            None => overlay.copy(text),
        };
        match text {
            ShareText::Text(text) => send(self, &text),
            ShareText::Translation(block) => self.with_translation(&block, send),
        }
    }

    /// Every block's text, in reading order, each once
    fn all_text(&self) -> String {
        let list: Vec<ScreenBlock> = self.blocks.borrow().iter().flatten().filter(|it| it.has_japanese()).cloned().collect();
        let items: Vec<Item> = list.iter().map(|it| Item::new(it.bounds, screen_decor::is_vertical(it))).collect();
        let mut texts: Vec<&str> = Vec::new();
        for i in reading_order::of(&items) {
            if !texts.contains(&list[i].text.as_str()) {
                texts.push(&list[i].text);
            }
        }
        texts.join("\n")
    }

    /// `block`'s translation for `then`, translated first if it isn't yet
    fn with_translation(self: &Rc<Self>, block: &ScreenBlock, then: impl FnOnce(&Overlay, &str) + 'static) {
        let known = self.translations.borrow().get(&block.text).cloned();
        if let Some(text) = known {
            return then(self, &text);
        }
        self.toast("Translating…");
        let text = block.text.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let source = screen_translation::source(&text);
            let done = runtime::run(async move { results_view::translate_sentence(&source).await }).await;
            let Some(overlay) = weak.upgrade().filter(|it| !it.closed.get()) else { return };
            match done {
                Ok(translated) => {
                    overlay.translations.borrow_mut().insert(text, translated.clone());
                    then(&overlay, &translated);
                }
                Err(error) => overlay.toast(&format!("Can't translate: {error}")),
            }
        });
    }

    fn copy(&self, text: &str) {
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_text(text);
        }
        self.toast("Copied");
    }

    fn copy_block(&self) {
        let Some(text) = self.current.borrow().as_ref().map(|it| it.text.clone()) else {
            return;
        };
        self.copy(&text);
    }

    // ---- Profiles --------------------------------------------------------------------------------

    /// The profile in use while this overlay is in front
    pub fn profile(&self) -> i32 {
        self.profile
    }

    /// The toolbar's profile menu, as the phone's Profile: which profile the app in front uses,
    /// or a new one for it (a copy of this one, named after the app); the overlay then opens
    /// again with that profile's settings
    fn show_profile_menu(&self) {
        let store = desktop::profiles_store();
        let profiles = Profiles::new(&*store);
        let default = profiles.default();
        let note = match self.app.as_deref() {
            None => Some("Hiroi can't tell which app is in front here, so every screen uses the profile in use".to_string()),
            Some(active_app::HIROI) => Some("Hiroi's own window uses the profile in use".to_string()),
            Some(_) => None,
        };
        let app = self.app.clone().unwrap_or_default();
        let after_dot = app.rsplit('.').next().unwrap_or(&app);
        let mut new_name: String = after_dot.chars().take(1).flat_map(char::to_uppercase).collect();
        new_name.extend(after_dot.chars().skip(1));
        let menu = ProfileMenu {
            note,
            app: self.app.clone(),
            profiles: profiles
                .list()
                .into_iter()
                .map(|p| ProfileItem {
                    label: format!("{}{}", p.name, if p.id == default { "  (in use)" } else { "" }),
                    checked: p.id == self.profile,
                    id: p.id,
                })
                .collect(),
            new_name,
            copy_of: profiles.get(self.profile).map(|it| it.name).unwrap_or_default(),
        };
        self.menu_open.set(true);
        self.page.send(&Call::ProfileMenu { menu: &menu });
    }

    /// Profile `id` for the app in front, then the screen again with its settings
    fn choose_profile(&self, id: i32) {
        self.menu_open.set(false);
        let Some(app) = self.app.clone().filter(|it| it != active_app::HIROI) else { return };
        if id == self.profile {
            return;
        }
        let store = desktop::profiles_store();
        let profiles = Profiles::new(&*store);
        if id == profiles.default() {
            // The default profile: no other one lists the app
            for p in profiles.list().into_iter().filter(|it| it.apps.contains(&app)) {
                let apps: StringSet = p.apps.iter().filter(|it| **it != app).cloned().collect();
                profiles.set_apps(p.id, &apps);
            }
        } else if let Some(p) = profiles.get(id) {
            let mut apps = p.apps.clone();
            apps.insert(app);
            profiles.set_apps(id, &apps);
        }
        self.reopen();
    }

    /// A new profile for the app in front called `name`, a copy of this one's settings and dictionaries' order
    fn new_profile(&self, name: &str) {
        self.menu_open.set(false);
        let name = name.trim();
        let Some(app) = self.app.clone().filter(|it| it != active_app::HIROI) else { return };
        if name.is_empty() {
            return;
        }
        let store = desktop::profiles_store();
        let profiles = Profiles::new(&*store);
        let added = profiles.add(name);
        for file in settings_backup::FILES {
            desktop::preferences_of(file, added.id).put_all(&settings_import::pref_file(file, self.profile), true);
        }
        if let Err(error) = desktop::dictionaries().copy_profile(self.profile, added.id) {
            log::warn!("Can't copy the dictionaries' order: {error}");
        }
        profiles.set_apps(added.id, &StringSet::from_iter([app]));
        self.reopen();
    }

    /// This screen again in an overlay of its own, with the profile its app has now
    fn reopen(&self) {
        let blocks = self.blocks.borrow().clone();
        let reopen = self.on_reopen.take();
        self.close();
        if let Some(reopen) = reopen {
            reopen(Reopen {
                picture: self.picture.clone(),
                display: self.display.clone(),
                placement: self.placement.clone(),
                title: self.title.clone(),
                blocks,
                app: self.app.clone(),
            });
        }
    }

    // ---- The word under the mouse in short ---------------------------------------------------------

    /// The mouse resting on a word: it's looked up after a moment, not counted as looked up, and
    /// shown in short beside it (core's ResultBrief), as the phone's panel shows the word under a
    /// finger sliding over the text. Not over the word the results show, nor while joining.
    pub fn hover(self: &Rc<Self>, x: f32, y: f32) {
        if self.joining.get() || !desktop::desktop().get_boolean(KEY_BRIEF, true) {
            return self.hide_brief(false);
        }
        let block = self.block_in(x, y);
        let offset = block.as_ref().and_then(|it| character_at(it, x, y));
        let (Some(block), Some(offset)) = (block, offset) else { return self.hide_brief(false) };
        let japanese_there = block.text.chars().nth(offset).is_some_and(japanese::is_japanese);
        if self.translated_boxes.borrow().shows(&block.text) || !japanese_there {
            return self.hide_brief(false);
        }
        if let Some((start, end)) = self.word.get()
            && self.panel.borrow().visible
            && self.current.borrow().as_ref() == Some(&block)
            && (start..end).contains(&offset)
        {
            return self.hide_brief(false);
        }
        let same = self.brief_for.borrow().as_ref() == Some(&block);
        if same && self.brief_word.get().is_some_and(|(start, end)| (start..end).contains(&offset)) {
            return;
        }
        if same && self.brief_offset.get() == Some(offset) {
            return;
        }
        self.brief_for.replace(Some(block.clone()));
        self.brief_offset.set(Some(offset));
        if let Some(timer) = self.brief_timer.take() {
            timer.remove();
        }
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(BRIEF_DELAY, move || {
            let Some(overlay) = weak.upgrade() else { return };
            overlay.brief_timer.take();
            let id = overlay.id;
            let text = block.text.clone();
            overlay.results.look_up_brief(&text, offset, move |outcome| {
                let block = block.clone();
                with_overlay(id, move |overlay| {
                    if overlay.brief_for.borrow().as_ref() != Some(&block) || overlay.brief_offset.get() != Some(offset) {
                        return;
                    }
                    match outcome {
                        Lookup::Found(found) => overlay.show_brief(&block, &found),
                        Lookup::Message(_) => overlay.hide_brief(true),
                    }
                });
            });
        });
        self.brief_timer.replace(Some(timer));
    }

    fn hide_brief(&self, keep_target: bool) {
        if let Some(timer) = self.brief_timer.take() {
            timer.remove();
        }
        if !keep_target {
            self.results.cancel_brief();
            self.brief_for.replace(None);
            self.brief_offset.set(None);
        }
        if self.brief_shown.borrow().is_some() || self.brief_word.get().is_some() {
            self.brief_shown.replace(None);
            self.brief_word.set(None);
            self.page.send(&Call::Brief { brief: None });
            self.draw();
        }
    }

    /// The colour and name of the word's mark: its own rule's, as its Anki tag in the results has
    /// it ([Found::rule]), else the looked-up mark on just its characters in `block`. Not any
    /// mark there: that may be on a part of the word (大 in 大麦) or a longer one.
    fn mark_of(&self, block: &ScreenBlock, found: &Found) -> Option<(i32, Option<String>)> {
        if let Some(rule) = &found.rule {
            return Some((rule.color, rule.short_name()));
        }
        let (start, end) = (found.result.start, found.result.end);
        self.decor
            .borrow()
            .iter()
            .filter(|(i, _)| self.blocks.borrow().as_ref().and_then(|it| it.get(*i)) == Some(block))
            .flat_map(|(_, decor)| decor.marks.iter())
            .find(|it| it.rule == mark_settings::LOOKED_UP && it.start == start && it.end == end)
            .map(|it| (it.color, Some("Looked up".to_string())))
    }

    /// The word in short: its headword, its reading, a dot in its mark's colour and its rule's
    /// name if it has one ([Self::mark_of]), its frequency rank in short (▮480, ▮4.8k · 740㋕), how it's conjugated, and
    /// its first meanings, a line for each language (the others than English with their code,
    /// DE, as the Kotlin app's, whose JavaFX draws no flags); under the word's line, or over it
    /// where there's no room
    fn show_brief(&self, block: &ScreenBlock, found: &Found) {
        let occurrence_based = self.occurrence_based.get_or_init(|| {
            desktop::dictionaries()
                .enabled_dictionaries()
                .into_iter()
                .filter(|it| it.frequency_mode.as_deref() == Some("occurrence-based"))
                .map(|it| it.title)
                .collect()
        });
        let languages = self.languages.get_or_init(|| {
            let store = desktop::preferences("dictionaries");
            result_brief::languages(&desktop::dictionaries(), &DictionarySettings::new(&*store))
        });
        let Some(brief) = ResultBrief::of(&found.result, occurrence_based, languages) else {
            return self.hide_brief(true);
        };
        let (start, end) = (found.result.start, found.result.end);
        self.brief_word.set(Some((start, end)));
        let mark = self.mark_of(block, found);
        let piece = |text: String, kind: &'static str, color: Option<String>| BriefPiece { text, kind, color };
        let mut head = vec![piece(brief.headword.clone(), "headword", None)];
        if !brief.reading.is_empty() {
            head.push(piece(format!("  {}", brief.reading), "reading", None));
        }
        if let Some((color, name)) = mark {
            head.push(piece("  ●".into(), "mark", Some(css(color, 1.0))));
            if let Some(name) = name {
                head.push(piece(format!(" {name}"), "rule", None));
            }
        }
        if brief.rank.is_some() || brief.kana_rank.is_some() {
            head.push(piece(format!("  {}", short_ranks(brief.rank, brief.kana_rank)), "rank", None));
        }
        let mut lines = Vec::new();
        if let Some(term) = found.result.terms.first()
            && !term.inflections.is_empty()
        {
            lines.push(format!("{} « {}", term.source, term.inflections.join(" « ")));
        }
        lines.extend(brief.meanings.iter().map(|m| m.label(false).into_iter().chain([m.text.clone()]).collect::<Vec<_>>().join(" ")));
        let a = area_of(block, start, end);
        let view = BriefView {
            head,
            lines,
            area: [a.left, a.top, a.right, a.bottom],
        };
        let text = format!("{}\n{}", view.head.iter().map(|it| it.text.as_str()).collect::<String>(), view.lines.join("\n"));
        self.brief_shown.replace(Some(text));
        self.page.send(&Call::Brief { brief: Some(&view) });
        self.draw();
    }

    /// The word in short shown now, as its text: its head line, then its lines
    pub fn brief_shown(&self) -> Option<String> {
        self.brief_shown.borrow().clone()
    }

    /// How far the page is zoomed in on the picture
    pub fn zoomed_in(&self) -> f64 {
        self.zoom.get()
    }

    fn hide_panel(&self) {
        self.set_joining(false);
        if !self.panel.borrow().visible && self.word.get().is_none() {
            return;
        }
        self.results.cancel();
        self.panel.borrow_mut().visible = false;
        self.word.set(None);
        self.send_panel();
        self.results.page.view.set_visible(false);
        self.draw();
    }

    /// The screenshot for a card: all of it, and the block looked up in with a margin around it
    fn screenshots(&self, block: &ScreenBlock) -> Screenshots {
        let picture = &self.picture;
        let full = images::screenshot(picture.clone());
        let b = block.bounds;
        let region = PixelBox::new(
            b.left - CROP_MARGIN,
            b.top - CROP_MARGIN,
            b.right + CROP_MARGIN,
            b.bottom + CROP_MARGIN,
        );
        let cropped = Arc::new(images::crop(picture, region));
        let box_ = ScreenshotBox::new(
            b.left.max(0),
            b.top.max(0),
            b.right.min(picture.width),
            b.bottom.min(picture.height),
            picture.width,
            picture.height,
        );
        Screenshots::new(Some(full), Some(images::screenshot(cropped)), None, Some(box_), None)
    }

    // ---- Furigana, brackets and marks -------------------------------------------------------------

    fn send_toolbar(&self) {
        let stores = marks::Stores::active();
        let settings = stores.settings();
        let store = desktop::profiles_store();
        let name = Profiles::new(&*store).get(self.profile).map(|it| it.name).unwrap_or_else(|| "Profile".into());
        let tip = format!(
            "The profile for {}: its settings, dictionaries and words from Anki",
            self.app.as_deref().unwrap_or("this screen")
        );
        let (badge, badge_tip) = self.lfm2_badge();
        self.page.send(&Call::Toolbar {
            furigana: settings.furigana_on_screen(),
            brackets: settings.words_on_screen(),
            marks: settings.on_screen() != mark_settings::ON_SCREEN_NONE,
            marks_enabled: settings.enabled(),
            translate_all: self.translated_boxes.borrow().all,
            lfm2: badge,
            lfm2_tip: &badge_tip,
            profile: &name,
            profile_tip: &tip,
        });
    }

    /// The toolbar's あ, [ ] or ● (F, B, M) pressed
    pub fn toggle(self: &Rc<Self>, name: &str) {
        {
            let stores = marks::Stores::active();
            let settings = stores.settings();
            match name {
                "furigana" => settings.set_furigana_on_screen(!settings.furigana_on_screen()),
                "brackets" => settings.set_words_on_screen(!settings.words_on_screen()),
                "marks" if settings.enabled() => {
                    if settings.on_screen() == mark_settings::ON_SCREEN_NONE {
                        settings.set_on_screen(&settings.on_screen_when_on());
                    } else {
                        settings.set_on_screen_when_on(&settings.on_screen());
                        settings.set_on_screen(mark_settings::ON_SCREEN_NONE);
                    }
                }
                _ => return,
            }
        }
        self.send_toolbar();
        self.refresh_decor();
    }

    /// The blocks' furigana, brackets and marks as the toolbar says, as the app's refreshReadings:
    /// each block's text split into words one after the other (the lookups' worker), then what's
    /// drawn over them made off GTK's thread (the marks' words are read from a file)
    pub fn refresh_decor(self: &Rc<Self>) {
        let generation = self.decor_generation.get() + 1;
        self.decor_generation.set(generation);
        let (furigana, brackets, marks_on) = {
            let stores = marks::Stores::active();
            let settings = stores.settings();
            let marks_on = settings.enabled() && settings.on_screen() != mark_settings::ON_SCREEN_NONE;
            self.mark_style.replace((
                settings.style(),
                settings.opacity(),
                settings.on_screen() == mark_settings::ON_SCREEN_TAPPED,
            ));
            (settings.furigana_on_screen(), settings.words_on_screen(), marks_on)
        };
        let list: Vec<(usize, ScreenBlock)> = self
            .blocks
            .borrow()
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, it)| it.characters.is_some() && it.has_japanese())
            .map(|(i, it)| (i, it.clone()))
            .collect();
        if !furigana && !brackets && !marks_on || list.is_empty() {
            self.decor.borrow_mut().clear();
            return self.draw();
        }
        let mut texts: Vec<String> = Vec::new();
        for (_, block) in &list {
            if !self.parsed.borrow().contains_key(&block.text) && !texts.contains(&block.text) {
                texts.push(block.text.clone());
            }
        }
        self.parse_from(texts, 0, generation, list, (furigana, brackets, marks_on));
    }

    fn parse_from(self: &Rc<Self>, texts: Vec<String>, i: usize, generation: u64, list: Vec<(usize, ScreenBlock)>, on: Toggles) {
        if generation != self.decor_generation.get() || self.closed.get() {
            return;
        }
        let Some(text) = texts.get(i).cloned() else {
            return self.make_decor(generation, list, on);
        };
        let id = self.id;
        self.results.parse(&text.clone(), move |words| {
            with_overlay(id, move |overlay| {
                overlay.parsed.borrow_mut().insert(text, words);
                overlay.parse_from(texts, i + 1, generation, list, on);
            });
        });
    }

    fn make_decor(self: &Rc<Self>, generation: u64, list: Vec<(usize, ScreenBlock)>, (furigana, brackets, marks_on): Toggles) {
        let parsed: Vec<Vec<Vec<Segment>>> = list
            .iter()
            .map(|(_, block)| self.parsed.borrow().get(&block.text).cloned().unwrap_or_default())
            .collect();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let made = runtime::run(async move {
                tokio::task::spawn_blocking(move || {
                    let stores = marks::Stores::active();
                    let settings = stores.settings();
                    let matcher = if marks_on || furigana { marks::matcher(&settings) } else { None };
                    let colors = settings.mark_colors();
                    list.iter()
                        .zip(&parsed)
                        .map(|((i, block), segments)| {
                            (
                                *i,
                                screen_decor::of(
                                    block,
                                    segments,
                                    &settings,
                                    matcher.as_deref(),
                                    &colors,
                                    furigana,
                                    brackets,
                                    marks_on,
                                ),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .await
                .unwrap_or_default()
            })
            .await;
            let Some(overlay) = weak.upgrade() else { return };
            if generation != overlay.decor_generation.get() || overlay.closed.get() {
                return;
            }
            overlay.decor.replace(made);
            overlay.draw();
            self_test::note(Event::DecorDrawn);
        });
    }

    /// How many blocks have furigana over them now
    pub fn readings_drawn(&self) -> usize {
        self.decor.borrow().iter().map(|(_, it)| it.readings.len()).sum()
    }

    // ---- Drawing ---------------------------------------------------------------------------------

    fn draw(&self) {
        let list = self.blocks.borrow().clone().unwrap_or_default();
        let panel = self.panel.borrow().visible;
        let current = self.current.borrow().clone();
        let boxes = self.translated_boxes.borrow().clone();
        let translations = self.translations.borrow().clone();
        let translating = self.translating.borrow().clone();
        let joining = self.joining.get();
        let mut frame = Frame {
            mark_style: self.mark_style.borrow().0.clone(),
            mark_opacity: self.mark_style.borrow().1,
            ..Frame::default()
        };
        let tapped_only = self.mark_style.borrow().2;
        for block in &list {
            let selected = panel && current.as_ref() == Some(block);
            let shows = boxes.shows(&block.text);
            let parts = self.parts_of(block);
            frame.blocks.push(BlockShape {
                parts: parts.iter().map(bounds).collect(),
                joins: if parts.len() > 1 { joins(&parts) } else { Vec::new() },
                selected,
                translated: shows && translations.contains_key(&block.text),
            });
            if shows {
                match self.translated_layout(block) {
                    Some(laid) => frame.translations.extend(laid.iter().map(|it| TranslationView {
                        area: [it.area.left, it.area.top, it.area.right, it.area.bottom],
                        lines: it.lines.clone(),
                        size: it.size,
                        line_height: it.line_height,
                        centred: it.centred,
                        ink: css(it.ink, 1.0),
                        background: css(it.background, 1.0),
                        selected,
                    })),
                    None if translating.contains(&block.text) => {
                        let look = block.look.as_ref();
                        frame.waiting.push(Waiting {
                            parts: parts.iter().map(bounds).collect(),
                            background: look.map_or_else(|| "rgb(255, 255, 255)".into(), |it| css(it.background, 1.0)),
                            ink: look.map_or_else(|| "rgb(26, 26, 26)".into(), |it| css(translated_text::readable(it.ink, it.background), 1.0)),
                        });
                    }
                    None => {}
                }
            }
            if joining && current.as_ref() != Some(block) {
                frame.plus.push([block.bounds.right, block.bounds.top]);
            }
        }
        if let (Some(block), Some(word), true) = (current.as_ref(), self.word.get(), panel)
            && !boxes.shows(&block.text)
        {
            frame.highlight = character_boxes(block, word);
        }
        if let (Some(block), Some(word), true) = (self.brief_for.borrow().as_ref(), self.brief_word.get(), self.brief_shown.borrow().is_some()) {
            frame.hover = character_boxes(block, word);
        }
        frame.decor = self
            .decor
            .borrow()
            .iter()
            .filter_map(|(i, decor)| {
                let block = list.get(*i)?;
                if boxes.shows(&block.text) {
                    return None;
                }
                let look = block.look.as_ref();
                Some(BlockDecor {
                    decor: decor.clone(),
                    show_marks: !tapped_only || current.as_ref() == Some(block),
                    ink: look.map(|it| css(it.ink, 1.0)).unwrap_or_else(|| "rgb(28, 27, 31)".into()),
                    halo: look
                        .map(|it| css(it.background, 0.9))
                        .unwrap_or_else(|| "rgba(255, 255, 255, 0.9)".into()),
                })
            })
            .collect();
        self.page.send(&Call::Draw { frame: &frame });
    }
}

/// `block`'s characters `range`'s boxes
fn character_boxes(block: &ScreenBlock, (start, end): Range) -> Vec<[f32; 4]> {
    (start..end)
        .filter_map(|i| block.characters.as_ref().and_then(|it| it.get(block.text_offset + i).copied().flatten()))
        .map(|c| [c.left, c.top, c.right, c.bottom])
        .collect()
}

/// A short line from each part of a joined block to the next, where they're apart (speech
/// bubbles), from edge to edge (the picture's pixels)
fn joins(parts: &[ScreenBlock]) -> Vec<[f64; 4]> {
    let groups = block_join::groups(&parts.iter().map(|it| it.bounds.to_box_f()).collect::<Vec<_>>());
    if groups.len() < 2 {
        return Vec::new();
    }
    let mut group_of = vec![0; parts.len()];
    for (g, members) in groups.iter().enumerate() {
        for &m in members {
            group_of[m] = g;
        }
    }
    let middle = |b: &PixelBox| ((b.left + b.right) as f64 / 2.0, (b.top + b.bottom) as f64 / 2.0);
    (0..parts.len() - 1)
        .filter(|&i| group_of[i] != group_of[i + 1])
        .map(|i| {
            let (a, b) = (&parts[i].bounds, &parts[i + 1].bounds);
            let (bx, by) = middle(b);
            let (ax, ay) = middle(a);
            let (x1, y1) = edge_toward(a, bx, by);
            let (x2, y2) = edge_toward(b, ax, ay);
            [x1, y1, x2, y2]
        })
        .collect()
}

/// Where the line from `b`'s middle toward (`x`, `y`) leaves it
fn edge_toward(b: &PixelBox, x: f64, y: f64) -> (f64, f64) {
    let cx = (b.left + b.right) as f64 / 2.0;
    let cy = (b.top + b.bottom) as f64 / 2.0;
    let (dx, dy) = (x - cx, y - cy);
    if dx == 0.0 && dy == 0.0 {
        return (cx, cy);
    }
    let tx = if dx != 0.0 { b.width() as f64 / 2.0 / dx.abs() } else { f64::MAX };
    let ty = if dy != 0.0 { b.height() as f64 / 2.0 / dy.abs() } else { f64::MAX };
    let t = tx.min(ty).min(1.0);
    (cx + dx * t, cy + dy * t)
}

/// Around `block`'s characters `start` to `end`, in the picture's pixels; its box if it doesn't know where they are
fn area_of(block: &ScreenBlock, start: usize, end: usize) -> BoxF {
    let boxes: Vec<BoxF> = (start..end)
        .filter_map(|i| block.characters.as_ref().and_then(|it| it.get(block.text_offset + i).copied().flatten()))
        .collect();
    if boxes.is_empty() {
        return block.bounds.to_box_f();
    }
    let fold = |f: fn(&BoxF) -> f32, pick: fn(f32, f32) -> f32| boxes.iter().map(f).reduce(pick).unwrap_or_default();
    BoxF::new(fold(|it| it.left, f32::min), fold(|it| it.top, f32::min), fold(|it| it.right, f32::max), fold(|it| it.bottom, f32::max))
}

/// Where in `block`'s text the character at picture point (`x`, `y`) is, if it knows where its characters are
fn character_at(block: &ScreenBlock, x: f32, y: f32) -> Option<usize> {
    let hit = character_hit::at(block.characters.as_ref()?, x, y)?;
    let offset = hit.checked_sub(block.text_offset)?;
    (offset < block.text.chars().count()).then_some(offset)
}

/// A word's frequency rank in short and that in kana, as the phone's: ▮480, ▮4.8k · 740㋕, ▮740㋕
pub fn short_ranks(rank: Option<i32>, kana_rank: Option<i32>) -> String {
    let ranks: Vec<String> = rank.map(short_rank).into_iter().chain(kana_rank.map(|it| short_rank(it) + "㋕")).collect();
    format!("▮{}", ranks.join(" · "))
}

/// A frequency rank in short: 480, 4.8k, 12k
fn short_rank(rank: i32) -> String {
    if rank < 1000 {
        rank.to_string()
    } else if rank < 10_000 {
        // Java's "%.1f" of rank / 1000.0: half up
        let tenths = (rank + 50) / 100;
        format!("{}.{}k", tenths / 10, tenths % 10).replace(".0k", "k")
    } else {
        format!("{}k", rank / 1000)
    }
}

fn bounds(block: &ScreenBlock) -> [i32; 4] {
    let b = block.bounds;
    [b.left, b.top, b.right, b.bottom]
}

/// An ARGB colour as CSS, with `alpha`
fn css(color: i32, alpha: f64) -> String {
    format!("rgba({}, {}, {}, {alpha})", (color >> 16) & 0xff, (color >> 8) & 0xff, color & 0xff)
}

fn distance(b: &PixelBox, x: f32, y: f32) -> f32 {
    let dx = (b.left as f32 - x).max(0.0).max(x - b.right as f32);
    let dy = (b.top as f32 - y).max(0.0).max(y - b.bottom as f32);
    dx.hypot(dy)
}

/// A picture's media type, by its first bytes
pub fn media_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        "image/jpeg"
    } else if images::is_webp(bytes) {
        "image/webp"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_told_by_their_bytes() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/ocr/p1.png");
        assert_eq!(media_type(&std::fs::read(path).unwrap()), "image/png");
        assert_eq!(media_type(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(media_type(b"GIF89a"), "image/gif");
    }

    #[test]
    fn a_click_near_a_box_is_on_it() {
        let b = PixelBox::new(10, 10, 20, 20);
        assert_eq!(distance(&b, 15.0, 15.0), 0.0);
        assert_eq!(distance(&b, 23.0, 24.0), 5.0);
    }

    #[test]
    fn colours_are_css() {
        assert_eq!(css(0xff3a5f9e_u32 as i32, 0.5), "rgba(58, 95, 158, 0.5)");
    }

    #[test]
    fn ranks_in_short() {
        assert_eq!("480", short_rank(480));
        assert_eq!("4.8k", short_rank(4800));
        assert_eq!("4.9k", short_rank(4850));
        assert_eq!("5k", short_rank(4990));
        assert_eq!("12k", short_rank(12_345));
        assert_eq!("▮480", short_ranks(Some(480), None));
        assert_eq!("▮4.8k · 740㋕", short_ranks(Some(4800), Some(740)));
        assert_eq!("▮740㋕", short_ranks(None, Some(740)));
    }

    #[test]
    fn a_line_between_parts_apart_goes_from_edge_to_edge() {
        let block = |l, t, r, b| ScreenBlock::new("x", PixelBox::new(l, t, r, b));
        let lines = joins(&[block(0, 0, 100, 40), block(0, 50, 80, 90), block(500, 0, 540, 200)]);
        // The two lines are one group; the bubble far off is joined by a line from the second
        assert_eq!(1, lines.len());
        let [x1, _, x2, _] = lines[0];
        assert_eq!(80.0, x1);
        assert_eq!(500.0, x2);
    }
}
