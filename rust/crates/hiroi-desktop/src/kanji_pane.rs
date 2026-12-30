//! The kanji page, as the phone's (its KanjiActivity) without handwriting, and the Kotlin app's
//! KanjiPane.kt: the JLPT's or Kanken's levels' kanji in a grid (or a list with common words), coloured by your
//! words in Anki as the marks synced them, and the search by radicals (core's [KanjiPage], each in
//! a web view of its own under [Policy::Results], as it has inline scripts); a kanji's card in a
//! [ResultsView] beside them. The window lays the three views over its page's slots.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gtk::glib;
use gtk::prelude::*;
use hiroi_core::kanji_page::{KanjiPage, Rules};
use hiroi_core::japanese::kanji_lists::{kanji_levels, radicals};
use hiroi_core::lookup_session::Lookup;
use hiroi_core::marks::deck_kanji::DeckKanji;
use hiroi_core::settings::kanji_page_settings::{self, KanjiPageSettings};
use indexmap::{IndexMap, IndexSet};
use serde::Deserialize;
use webkit6::prelude::*;

use crate::results_view::{BRIDGE, ResultsView};
use crate::web::{Page, Picture, Policy};
use crate::{desktop, dialogs, marks, runtime, theme};

/// How many common words a row of the list shows
const COMMON_WORDS: usize = 8;

/// What a kanji page sends with hiroi() ([KanjiPage])
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Message {
    Kanji { kanji: String },
    Word { word: String },
    Levels {
        #[serde(default)]
        kanken: bool,
    },
    Mode {
        #[serde(default)]
        list: bool,
    },
    Common { kanji: String },
    Radical { glyph: String },
    RadicalQuery {
        #[serde(default)]
        q: String,
    },
    ClearRadicals,
    Nickname { glyph: String },
    /// The bridge's note that what's shown was painted
    HiroiPainted {},
}

/// Which of the two pages it came from
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Grid,
    Radicals,
}

#[derive(Default)]
struct State {
    deck: Option<Arc<DeckKanji>>,
    rules: Option<Rules>,
    chosen: IndexSet<String>,
    query: String,
}

thread_local! {
    static PANES: RefCell<HashMap<u64, Weak<KanjiPane>>> = RefCell::default();
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn with_pane(id: u64, action: impl FnOnce(&Rc<KanjiPane>) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        if let Some(pane) = PANES.with_borrow(|it| it.get(&id).and_then(Weak::upgrade)) {
            action(&pane);
        }
    });
}

pub struct KanjiPane {
    id: u64,
    pub grid: Page,
    pub radicals: Page,
    pub results: Rc<ResultsView>,
    page: KanjiPage,
    window: glib::WeakRef<gtk::Window>,
    state: RefCell<State>,
    /// The pages served while they're shown
    served: RefCell<(Option<Picture>, Option<Picture>)>,
    radicals_loaded: Cell<bool>,
    listener: Cell<u64>,
}

fn settings_store() -> Arc<crate::json_store::JsonStore> {
    desktop::preferences("kanji")
}

impl KanjiPane {
    pub fn new(window: &gtk::Window, toast: impl Fn(&str) + 'static) -> Rc<KanjiPane> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let colors = theme::result_colors();
        let background = gtk::gdk::RGBA::parse(colors.background.as_str()).unwrap_or(gtk::gdk::RGBA::WHITE);
        let page_view = || {
            let page = Page::with_script(Some(BRIDGE));
            page.view.set_background_color(&background);
            page.view.set_visible(false);
            page
        };
        let pane = Rc::new(KanjiPane {
            id,
            grid: page_view(),
            radicals: page_view(),
            results: ResultsView::new(window, toast),
            page: KanjiPage::new(colors),
            window: window.downgrade(),
            state: RefCell::default(),
            served: RefCell::default(),
            radicals_loaded: Cell::new(false),
            listener: Cell::new(0),
        });
        pane.results.page.view.set_visible(false);
        PANES.with_borrow_mut(|it| it.insert(id, Rc::downgrade(&pane)));
        for (page, which) in [(&pane.grid, Which::Grid), (&pane.radicals, Which::Radicals)] {
            let weak = Rc::downgrade(&pane);
            page.on_text(move |text| {
                let Some(pane) = weak.upgrade() else { return };
                match serde_json::from_str::<Message>(&text) {
                    Ok(message) => pane.handle(which, message),
                    Err(error) => log::warn!("The kanji page's message isn't one: {error}: {text}"),
                }
            });
        }
        let weak = Rc::downgrade(&pane);
        pane.radicals.view.connect_load_changed(move |_, event| {
            if event == webkit6::LoadEvent::Finished
                && let Some(pane) = weak.upgrade()
            {
                pane.radicals_loaded.set(true);
                pane.update_radicals();
            }
        });
        pane.listener.set(marks::add_listener(move || with_pane(id, |pane| pane.load())));
        pane.load();
        pane
    }

    /// The tab it was left on: [kanji_page_settings::JLPT] or [kanji_page_settings::RADICALS]
    pub fn tab(&self) -> String {
        let store = settings_store();
        let tab = KanjiPageSettings::new(&*store).tab();
        if tab == kanji_page_settings::RADICALS { tab } else { kanji_page_settings::JLPT.to_owned() }
    }

    pub fn set_tab(&self, tab: &str) {
        let store = settings_store();
        KanjiPageSettings::new(&*store).set_tab(if tab == kanji_page_settings::RADICALS {
            kanji_page_settings::RADICALS
        } else {
            kanji_page_settings::JLPT
        });
    }

    /// The page of the tab chosen
    pub fn page_view(&self) -> &Page {
        if self.tab() == kanji_page_settings::RADICALS { &self.radicals } else { &self.grid }
    }

    pub fn close(&self) {
        marks::remove_listener(self.listener.get());
        self.results.close();
        PANES.with_borrow_mut(|it| it.remove(&self.id));
    }

    /// Reads the lists and your words in Anki off GTK's thread, then shows the grid and the radicals
    fn load(&self) {
        let id = self.id;
        let colors = theme::result_colors();
        runtime::runtime().spawn_blocking(move || {
            let stores = marks::Stores::active();
            let settings = stores.settings();
            let deck = marks::deck_kanji(&settings);
            let enabled: Vec<_> = settings.rules().into_iter().filter(|it| it.enabled).collect();
            let names: IndexMap<String, String> = enabled.iter().map(|it| (it.id.clone(), it.name.clone())).collect();
            let colors_by_rule: HashMap<String, i32> = settings
                .mark_colors()
                .into_iter()
                .filter(|(id, _)| enabled.iter().any(|it| it.id == *id))
                .collect();
            let rules = Rules {
                opacity: settings.opacity(),
                ..Rules::new(names, colors_by_rule)
            };
            let kanji_store = settings_store();
            let page_settings = KanjiPageSettings::new(&*kanji_store);
            let deck_list: Vec<String> = deck.as_ref().map(|it| it.kanji().map(str::to_owned).collect()).unwrap_or_default();
            let page = KanjiPage::new(colors);
            let kanken = page_settings.kanken();
            let sections = if kanken { kanji_levels::kanken_sections(&deck_list) } else { kanji_levels::sections(&deck_list) };
            let grid = page.grid(&sections, deck.as_deref(), &rules, page_settings.list(), kanken);
            let nicknames: HashMap<String, Vec<String>> = page_settings.nicknames().into_iter().collect();
            let radicals_html = page.radicals(radicals::all(), &nicknames);
            with_pane(id, move |pane| {
                {
                    let mut state = pane.state.borrow_mut();
                    state.deck = deck;
                    state.rules = Some(rules);
                }
                let grid = Picture::page(grid, Policy::Results);
                let radicals = Picture::page(radicals_html, Policy::Results);
                pane.grid.view.load_uri(&grid.url());
                pane.radicals_loaded.set(false);
                pane.radicals.view.load_uri(&radicals.url());
                pane.served.replace((Some(grid), Some(radicals)));
            });
        });
    }

    fn handle(self: &Rc<Self>, which: Which, message: Message) {
        let id = self.id;
        let show = move |outcome: Lookup| {
            if let Lookup::Found(found) = outcome {
                with_pane(id, move |pane| pane.results.show(&found));
            }
        };
        match message {
            Message::Kanji { kanji } => self.results.look_up_kanji(&kanji, show),
            Message::Word { word } => self.results.look_up(&word, 0, None, show),
            Message::Levels { kanken } => {
                let store = settings_store();
                KanjiPageSettings::new(&*store).set_kanken(kanken);
                self.load();
            }
            Message::Mode { list } => {
                let store = settings_store();
                KanjiPageSettings::new(&*store).set_list(list);
                self.load();
            }
            Message::Common { kanji } => {
                let page = if which == Which::Grid { Which::Grid } else { Which::Radicals };
                let colors = theme::result_colors();
                self.results.words_with(&kanji.clone(), COMMON_WORDS, move |words| {
                    with_pane(id, move |pane| {
                        let deck = pane.state.borrow().deck.clone();
                        let script = KanjiPage::new(colors).common_words(&kanji, &words, deck.as_deref());
                        match page {
                            Which::Grid => pane.grid.run(&script),
                            Which::Radicals => pane.radicals.run(&script),
                        }
                    });
                });
            }
            Message::Radical { glyph } => {
                {
                    let mut state = self.state.borrow_mut();
                    if !state.chosen.shift_remove(&glyph) {
                        state.chosen.insert(glyph);
                    }
                }
                self.update_radicals();
            }
            Message::RadicalQuery { q } => {
                self.state.borrow_mut().query = q;
                self.update_radicals();
            }
            Message::ClearRadicals => {
                self.state.borrow_mut().chosen.clear();
                self.update_radicals();
            }
            Message::Nickname { glyph } => self.edit_nickname(&glyph),
            Message::HiroiPainted {} => {}
        }
    }

    /// The radical search as chosen and typed: the radicals marked, dimmed and shown, the kanji found
    fn update_radicals(&self) {
        if !self.radicals_loaded.get() {
            return;
        }
        let state = self.state.borrow();
        let Some(rules) = &state.rules else { return };
        let search = radicals::search(&state.chosen);
        let store = settings_store();
        let nicknames: HashMap<String, Vec<String>> = KanjiPageSettings::new(&*store).nicknames().into_iter().collect();
        let named = Some(&state.query)
            .filter(|it| !it.trim().is_empty())
            .map(|query| radicals::named(query, &nicknames));
        let script = self
            .page
            .update(&state.chosen, &search.possible, named.as_ref(), &search.kanji, state.deck.as_deref(), rules);
        self.radicals.run(&script);
    }

    /// Your own names for `glyph`, comma-separated, to find it by
    fn edit_nickname(self: &Rc<Self>, glyph: &str) {
        let Some(radical) = radicals::all().iter().find(|it| it.glyph == glyph) else { return };
        let store = settings_store();
        let nicknames = KanjiPageSettings::new(&*store).nicknames();
        let current = nicknames.get(glyph).map(|it| it.join(", ")).unwrap_or_default();
        let hint = if radical.names.is_empty() {
            "Your own, separated by commas".to_owned()
        } else {
            format!("{} · your own, separated by commas", radical.names.join(", "))
        };
        let id = self.id;
        let glyph = glyph.to_owned();
        let own_names = radical.names.clone();
        dialogs::edit_text(
            self.window.upgrade().as_ref(),
            &format!("Names for {glyph}"),
            &current,
            &hint,
            Box::new(move |names| {
                with_pane(id, move |pane| {
                    let list: Vec<String> = names
                        .split([',', '、'])
                        .map(str::trim)
                        .filter(|it| !it.is_empty())
                        .map(str::to_owned)
                        .collect();
                    let store = settings_store();
                    let settings = KanjiPageSettings::new(&*store);
                    let mut nicknames = settings.nicknames();
                    nicknames.insert(glyph.clone(), list.clone());
                    settings.set_nicknames(&nicknames);
                    let all: Vec<String> = own_names.iter().cloned().chain(list).collect();
                    pane.radicals.run(&format!(
                        "setNames({},{});",
                        serde_json::Value::from(glyph.as_str()),
                        serde_json::Value::from(all.join(", "))
                    ));
                    pane.update_radicals();
                });
            }),
        );
    }
}

impl Drop for KanjiPane {
    fn drop(&mut self) {
        self.close();
    }
}
