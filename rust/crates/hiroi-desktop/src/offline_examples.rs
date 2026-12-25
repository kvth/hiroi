//! Tatoeba's sentences on this computer (core's [ExampleCorpus]), as the phone keeps them (its
//! OfflineExamples), so a result's examples and a card's come without asking Tatoeba's website:
//! the Tanaka Corpus from the EDRDG, Tatoeba's furigana and its list of recordings (about 14 MB),
//! made into one file in the data folder. On unless turned off; downloaded when it's missing, and
//! again when it's older than [UPDATE_DAYS] days. The Kotlin app's OfflineExamples.kt.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use gtk::glib;
use hiroi_core::anki::bzip2_input_stream::Bzip2InputStream;
use hiroi_core::anki::example_corpus::{self, ExampleCorpus};
use hiroi_core::settings::key_value_store::KeyValueStore;
use hiroi_core::stats::lookup_history::now_millis;

use crate::json_store::JsonStore;
use crate::{desktop, download, paths, runtime};

const UPDATE_DAYS: i64 = 30;
const RETRY_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 86_400_000;

/// What the Settings page says: downloading (with how far, 0–1), or what there is, or why it failed
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub working: bool,
    pub progress: f32,
    pub sentences: i32,
    /// When it was made, in milliseconds since 1970 (a day's start)
    pub updated: i64,
    pub size: u64,
    pub error: Option<String>,
}

#[derive(Default)]
struct State {
    working: bool,
    progress: f32,
    last_step: f32,
    error: Option<String>,
    failed_at: i64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|it| it.into_inner())
}

fn store() -> Arc<JsonStore> {
    desktop::store("offline_examples")
}

fn file() -> PathBuf {
    paths::data().join("examples/tatoeba.bin")
}

pub fn enabled() -> bool {
    store().get_boolean("enabled", true)
}

/// Turns them on (downloading them if they're missing) or off (deleting them)
pub fn set_enabled(on: bool) {
    store().edit().put_boolean("enabled", on).apply();
    if on {
        runtime::runtime().spawn_blocking(start);
    } else {
        let _held = state();
        example_corpus::set_installed(None);
        let _ = std::fs::remove_file(file());
        store().edit().remove("sentences").remove("updated").apply();
        drop(_held);
        state().error = None;
    }
    notify();
}

/// Opens the file there is, if it's on, and downloads it if it's missing or old (off GTK's thread)
pub fn start() {
    if !enabled() {
        return;
    }
    installed();
    let now = now_millis();
    let stale = now - i64::from(store().get_int("updated_days", 0)) * DAY_MS > UPDATE_DAYS * DAY_MS;
    let failed_at = state().failed_at;
    if (example_corpus::installed().is_none() || stale) && now - failed_at > RETRY_MS {
        download();
    }
}

fn installed() -> Option<Arc<ExampleCorpus>> {
    let _held = state();
    if let Some(corpus) = example_corpus::installed() {
        return Some(corpus);
    }
    let file = file();
    if !enabled() || !file.exists() {
        return None;
    }
    match ExampleCorpus::open(&file) {
        Ok(corpus) => {
            let corpus = Arc::new(corpus);
            example_corpus::set_installed(Some(corpus.clone()));
            Some(corpus)
        }
        Err(error) => {
            log::warn!("Can't open {}: {error}", file.display());
            None
        }
    }
}

/// Downloads and makes the file now, unless that's under way
pub fn download() {
    {
        let mut state = state();
        if state.working {
            return;
        }
        state.working = true;
        state.progress = 0.0;
        state.last_step = 0.0;
        state.error = None;
    }
    notify();
    runtime::runtime().spawn(async {
        let dir = paths::cache().join("examples");
        let made = make(&dir).await;
        let _ = tokio::fs::remove_dir_all(&dir).await;
        {
            let mut state = state();
            if let Err(error) = &made {
                log::warn!("Downloading the example sentences failed: {error}");
                state.error = Some(error.clone());
                state.failed_at = now_millis();
            }
            state.working = false;
        }
        notify();
    });
}

async fn make(dir: &std::path::Path) -> Result<(), String> {
    let examples = dir.join("examples.utf.gz");
    let furigana = dir.join("jpn_transcriptions.tsv.bz2");
    let audio = dir.join("jpn_sentences_with_audio.tsv.bz2");
    let share = |from: f32, part: f32| move |done: u64, total: Option<u64>| {
        if let Some(total) = total {
            step(from + done as f32 / total as f32 * part);
        }
    };
    download::to_file(example_corpus::EXAMPLES_URL, &examples, share(0.0, 0.45))
        .await
        .map_err(|it| it.to_string())?;
    download::to_file(example_corpus::FURIGANA_URL, &furigana, share(0.45, 0.2))
        .await
        .map_err(|it| it.to_string())?;
    download::to_file(example_corpus::AUDIO_URL, &audio, |_, _| {})
        .await
        .map_err(|it| it.to_string())?;
    tokio::task::spawn_blocking(move || build(&examples, &furigana, &audio))
        .await
        .map_err(|it| it.to_string())?
}

/// Makes the file from what was downloaded, and opens it in place of the one there was
fn build(examples: &std::path::Path, furigana: &std::path::Path, audio: &std::path::Path) -> Result<(), String> {
    let out = file();
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|it| it.to_string())?;
    }
    let built = out.with_extension("bin.new");
    let open = |path: &std::path::Path| std::fs::File::open(path).map(|it| std::io::BufReader::with_capacity(1 << 16, it));
    let mut furigana = Bzip2InputStream::new(open(furigana).map_err(|it| it.to_string())?).map_err(|it| it.to_string())?;
    let mut audio = Bzip2InputStream::new(open(audio).map_err(|it| it.to_string())?).map_err(|it| it.to_string())?;
    let count = example_corpus::build(
        &|| open(examples).map(flate2::read::MultiGzDecoder::new),
        Some(&mut furigana),
        Some(&mut audio),
        &built,
        &|done| step(0.65 + done * 0.35),
    )
    .map_err(|it| it.to_string())?;
    {
        let _held = state();
        std::fs::rename(&built, &out).map_err(|_| format!("Can't move {} into place", out.display()))?;
        let corpus = if enabled() {
            Some(Arc::new(ExampleCorpus::open(&out).map_err(|it| it.to_string())?))
        } else {
            None
        };
        example_corpus::set_installed(corpus);
        if !enabled() {
            let _ = std::fs::remove_file(&out);
        }
    }
    store()
        .edit()
        .put_int("sentences", count as i32)
        .put_int("updated_days", (now_millis() / DAY_MS) as i32)
        .apply();
    log::info!(
        "Made {count} example sentences, {} bytes",
        std::fs::metadata(&out).map(|it| it.len()).unwrap_or(0)
    );
    Ok(())
}

pub fn status() -> Status {
    let state = state();
    Status {
        working: state.working,
        progress: state.progress,
        sentences: store().get_int("sentences", 0),
        updated: i64::from(store().get_int("updated_days", 0)) * DAY_MS,
        size: std::fs::metadata(file()).map(|it| it.len()).unwrap_or(0),
        error: state.error.clone(),
    }
}

/// What the Settings page shows of `status`
pub fn describe(status: &Status) -> String {
    if status.working {
        format!("Downloading and making them… {}%", (status.progress * 100.0) as i32)
    } else if let Some(error) = &status.error {
        format!("Couldn't download them: {error}")
    } else if status.sentences > 0 {
        let date = glib::DateTime::from_unix_local(status.updated / 1000)
            .ok()
            .and_then(|it| it.format("%x").ok())
            .map(|it| it.to_string())
            .unwrap_or_default();
        format!("{} sentences, {} MB, from {date}", status.sentences, status.size / 1_000_000)
    } else if enabled() {
        "Not downloaded yet".into()
    } else {
        "Off: examples come from Tatoeba's website".into()
    }
}

fn step(done: f32) {
    {
        let mut state = state();
        state.progress = done;
        if done - state.last_step < 0.02 && done < 1.0 {
            return;
        }
        state.last_step = done;
    }
    notify();
}

thread_local! {
    /// Called on GTK's thread when the status changes, by their number
    static LISTENERS: RefCell<Vec<(u64, Box<dyn Fn(&Status)>)>> = RefCell::default();
}

static NEXT_LISTENER: AtomicU64 = AtomicU64::new(1);

/// Calls `listener` on GTK's thread whenever the status changes, until [remove_listener]
pub fn add_listener(listener: impl Fn(&Status) + 'static) -> u64 {
    let id = NEXT_LISTENER.fetch_add(1, Ordering::Relaxed);
    LISTENERS.with_borrow_mut(|it| it.push((id, Box::new(listener))));
    id
}

pub fn remove_listener(id: u64) {
    LISTENERS.with_borrow_mut(|it| it.retain(|(i, _)| *i != id));
}

fn notify() {
    let status = status();
    glib::MainContext::default().invoke(move || {
        let listeners = LISTENERS.take();
        for (_, listener) in &listeners {
            listener(&status);
        }
        LISTENERS.with_borrow_mut(|it| {
            let added = std::mem::take(it);
            *it = listeners;
            it.extend(added);
        });
    });
}
