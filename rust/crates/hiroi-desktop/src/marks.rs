//! The words you have in Anki, marked over the screen in their rules' colours as on the phone
//! (the Kotlin app's Marks.kt, the same files): each profile's in a [KnownWordsFile] in the data
//! folder, synced from desktop Anki through AnkiConnect when due ([MarkSettings::sync_minutes]) or
//! asked, the field script run in a hidden web view ([anki_templates::run_field_script]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use gtk::glib;
use hiroi_core::anki::anki_backend::Note;
use hiroi_core::anki::anki_settings::AnkiSettings;
use hiroi_core::marks::deck_kanji::DeckKanji;
use hiroi_core::marks::field_script_runner;
use hiroi_core::marks::known_words_file::{KnownWordsFile, RuleMatch};
use hiroi_core::marks::mark_settings::MarkSettings;
use hiroi_core::marks::mark_sync::{Config, MarkSync, RuleNote, ScriptResult, ScriptRunner, SyncInfo};
use hiroi_core::marks::word_matcher::WordMatcher;
use hiroi_core::settings::profiles;
use hiroi_core::stats::lookup_history::now_millis;

use crate::json_store::JsonStore;
use crate::{anki_templates, desktop, paths, runtime};

const SYNC_TIMEOUT: Duration = Duration::from_secs(60);

/// A profile's marks and Anki settings' stores, which [MarkSettings] borrow
pub struct Stores {
    pub marks: Arc<JsonStore>,
    pub anki: Arc<JsonStore>,
}

impl Stores {
    pub fn of(profile: i32) -> Stores {
        Stores {
            marks: desktop::preferences_of("marks", profile),
            anki: desktop::preferences_of("anki", profile),
        }
    }

    pub fn active() -> Stores {
        Stores::of(desktop::active_profile())
    }

    pub fn settings(&self) -> MarkSettings<'_> {
        MarkSettings::new(&*self.marks, AnkiSettings::new(&*self.anki))
    }
}

static FILES: LazyLock<Mutex<HashMap<i32, Arc<KnownWordsFile>>>> = LazyLock::new(Mutex::default);

fn file_of(profile: i32) -> Arc<KnownWordsFile> {
    let mut files = FILES.lock().unwrap_or_else(|it| it.into_inner());
    files
        .entry(profile)
        .or_insert_with(|| {
            let data = paths::data();
            Arc::new(KnownWordsFile::new(
                data.join(format!("{}.json", profiles::file("marks", profile))),
                data.join(format!("{}.json", profiles::file("marks-notes", profile))),
            ))
        })
        .clone()
}

fn file() -> Arc<KnownWordsFile> {
    file_of(desktop::active_profile())
}

pub fn sync_info() -> Option<SyncInfo> {
    file().sync_info()
}

/// The matcher for marking ([KnownWordsFile::matcher]); None if marking is off or there's nothing
/// to mark. Off GTK's thread (it reads files).
pub fn matcher(settings: &MarkSettings<'_>) -> Option<Arc<WordMatcher<RuleNote>>> {
    if !settings.enabled() {
        return None;
    }
    let looked_up: Vec<String> = if settings.looked_up() {
        desktop::history()
            .looked_up_at_least(settings.looked_up_min())
            .into_keys()
            .collect()
    } else {
        Vec::new()
    };
    file().matcher(settings, &looked_up)
}

pub fn rule(settings: &MarkSettings<'_>, word: &str) -> Option<RuleMatch> {
    file().rule(settings, word)
}

pub fn deck_kanji(settings: &MarkSettings<'_>) -> Option<Arc<DeckKanji>> {
    file().deck_kanji(settings)
}

thread_local! {
    /// Called on GTK's thread when a sync changed the words (the overlays' decor), by their number
    static LISTENERS: RefCell<Vec<(u64, Box<dyn Fn()>)>> = RefCell::default();
}

static NEXT_LISTENER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Calls `listener` on GTK's thread whenever a sync changes the words, until [remove_listener]
pub fn add_listener(listener: impl Fn() + 'static) -> u64 {
    let id = NEXT_LISTENER.fetch_add(1, Ordering::Relaxed);
    LISTENERS.with_borrow_mut(|it| it.push((id, Box::new(listener))));
    id
}

pub fn remove_listener(id: u64) {
    LISTENERS.with_borrow_mut(|it| it.retain(|(i, _)| *i != id));
}

fn changed() {
    // Not borrowed while they run: a listener may add or remove one
    let listeners = LISTENERS.take();
    for (_, listener) in &listeners {
        listener();
    }
    LISTENERS.with_borrow_mut(|it| {
        let added = std::mem::take(it);
        *it = listeners;
        it.extend(added);
    });
}

static SYNCING: AtomicBool = AtomicBool::new(false);

/// The field script, in the hidden web view
struct FieldScript;

impl ScriptRunner for FieldScript {
    async fn run(&self, code: &str, notes: &[Note]) -> Vec<ScriptResult> {
        let script = format!("JSON.stringify({})", field_script_runner::script(code, notes));
        let answer = anki_templates::run_field_script(script).await;
        match answer.and_then(|it| field_script_runner::results(Some(&it))) {
            Ok(results) => results,
            Err(error) => {
                log::warn!("{error}");
                notes
                    .iter()
                    .map(|_| ScriptResult {
                        words: None,
                        error: Some(error.to_string()),
                    })
                    .collect()
            }
        }
    }
}

/// Syncs now, unless a sync is running; `on_done` on GTK's thread (call this there)
pub fn sync(on_done: impl FnOnce(Result<SyncInfo, String>) + 'static) {
    if SYNCING.swap(true, Ordering::SeqCst) {
        return;
    }
    let profile = desktop::active_profile();
    glib::spawn_future_local(async move {
        let result = runtime::run(async move {
            let stores = Stores::of(profile);
            let settings = stores.settings();
            let anki = AnkiSettings::new(&*stores.anki);
            let config = Config {
                notes_batch: settings.notes_batch().max(1) as usize,
                memory: settings.memory_levels(),
                ..Config::new(
                    &settings.base_query(),
                    settings.rules(),
                    settings.fields(),
                    &settings.field_script(),
                    &anki.source(),
                )
            };
            let client = anki.anki_connect(SYNC_TIMEOUT);
            let synced = file_of(profile)
                .sync(&MarkSync::new(&client, FieldScript), &config)
                .await
                .map_err(|it| it.to_string())?;
            log::info!(
                "Synced {} words from {} notes ({} read)",
                synced.info.words,
                synced.info.notes,
                synced.info.read
            );
            Ok::<_, String>(synced)
        })
        .await;
        SYNCING.store(false, Ordering::SeqCst);
        match result {
            Ok(synced) => {
                if synced.changed {
                    changed();
                }
                on_done(Ok(synced.info));
            }
            Err(error) => {
                log::warn!("Marks' sync failed: {error}");
                on_done(Err(error));
            }
        }
    });
}

/// Syncs when the last sync is older than the setting, if marking is on; checked every minute
/// while Hiroi runs (the first time 5 s after it starts)
pub fn sync_when_due() {
    fn check() {
        let stores = Stores::active();
        let settings = stores.settings();
        if !settings.enabled() || settings.sync_minutes() <= 0 || settings.base_query().trim().is_empty() && settings.fields().is_empty() {
            return;
        }
        let last = sync_info().map(|it| it.time).unwrap_or(0);
        if now_millis() - last > i64::from(settings.sync_minutes()) * 60_000 {
            sync(|_| {});
        }
    }
    glib::timeout_add_seconds_local_once(5, move || {
        check();
        glib::timeout_add_seconds_local(60, || {
            check();
            glib::ControlFlow::Continue
        });
    });
}
