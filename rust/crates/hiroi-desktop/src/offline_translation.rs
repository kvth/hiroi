//! Translation on this computer, as the phone has it (its OnDeviceTranslation and Lfm2Translation):
//! Firefox's translation models (core's [firefox_models]) run by slimt, and LFM2 (core's
//! [lfm2_model]) run by llama.cpp, through the hiroi-translation crate (the features
//! `offline-translation` and `lfm2`). Firefox's models aren't in the packages: Hiroi downloads them
//! from Mozilla's Remote Settings as the phone takes them, into
//! `~/.local/share/hiroi/firefox-models/<from>-<to>` (model, lex, vocab or srcvocab and trgvocab,
//! and version last, the mark it's all there: the phone's layout), on first use or from the
//! Settings page. LFM2's GGUF is in the packages, `<the program's folder>/../share/hiroi/lfm2`
//! ([lfm2_packaged]); a build without it (from the checkout) downloads it from the Settings page,
//! from Hugging Face at the revision the APK's build takes, into `~/.local/share/hiroi/lfm2`. Each
//! file downloaded is checked against its SHA-256.
//!
//! The models loaded live on a thread of their own per engine, fed by a tokio channel: slimt's
//! service with the two language pairs used last ([firefox_worker]), llama.cpp's LFM2
//! ([lfm2_worker], up to four texts at once); closed again after ten minutes without a
//! translation. A translation waits on the worker's answer (a oneshot), so it's awaited on tokio,
//! never on GTK's thread; one whose answer nobody waits for any more stops LFM2.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use gtk::glib;
use hiroi_core::translation::firefox_models::{self, Model};
use hiroi_core::translation::lfm2_model;
use hiroi_core::translation::translation_service::TargetLanguage;
use serde_json::{Value as Json, json};

use crate::{download, paths};

/// LFM2-350M-ENJP-MT, Q4_K_M (LFM Open License v1.0), at the revision app/build.gradle.kts's
/// Lfm2Asset puts in the APK. scripts/linux-app-image.sh reads these three constants for the packages.
const LFM2_URL: &str =
    "https://huggingface.co/LiquidAI/LFM2-350M-ENJP-MT-GGUF/resolve/889c88c3d3681b4f342ae210a1d2a1369aba0e10/LFM2-350M-ENJP-MT-Q4_K_M.gguf";
const LFM2_SHA256: &str = "574ef7980dd20d69b494bce82565db5f25124d404be02052bbca62277d33077b";
const LFM2_SIZE: u64 = 229_310_240;
const LFM2_FILE: &str = "LFM2-350M-ENJP-MT-Q4_K_M.gguf";

/// The engines, for their downloads' status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Firefox,
    Lfm2,
}

impl Engine {
    pub fn of(name: &str) -> Option<Engine> {
        match name {
            "firefox" => Some(Engine::Firefox),
            "lfm2" => Some(Engine::Lfm2),
            _ => None,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Whether this build has Firefox's models (slimt)
pub fn firefox_built() -> bool {
    cfg!(feature = "offline-translation")
}

/// Why LFM2 can't translate here, to tell when it's asked for: not in this build, or the
/// processor too old for it; None if it can
pub fn lfm2_unavailable() -> Option<&'static str> {
    if !cfg!(feature = "lfm2") {
        Some("LFM2 isn't in this build of Hiroi")
    } else if !processor_runs_lfm2() {
        Some("This computer's processor is too old for LFM2: it needs AVX and F16C, as processors have from about 2012 on")
    } else {
        None
    }
}

/// llama.cpp is built for x86-64 with AVX and F16C (crates/hiroi-translation's CMakeLists.txt):
/// on a processor without, loading it would crash
fn processor_runs_lfm2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx") && std::arch::is_x86_feature_detected!("f16c")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        true
    }
}

fn firefox_root() -> PathBuf {
    paths::data().join("firefox-models")
}

fn pair_dir((from, to): &(String, String)) -> PathBuf {
    firefox_root().join(format!("{from}-{to}"))
}

fn installed(pair: &(String, String)) -> bool {
    pair_dir(pair).join("version").is_file()
}

/// Whether `source` → `target` works with Firefox's models without downloading
pub fn firefox_ready(source: &str, target: &str) -> bool {
    firefox_models::pairs(source, target).iter().all(installed)
}

/// LFM2's model as the packages have it, beside the OCR models; None in a build without it
fn lfm2_packaged() -> Option<PathBuf> {
    lfm2_packaged_in(&paths::exe_dir()?)
}

fn lfm2_packaged_in(exe_dir: &Path) -> Option<PathBuf> {
    Some(exe_dir.join("../share/hiroi/lfm2").join(LFM2_FILE)).filter(|it| it.is_file())
}

/// Where Hiroi downloads LFM2's model, if it isn't in the package (or an earlier version did)
fn lfm2_downloaded() -> PathBuf {
    paths::data().join("lfm2").join(LFM2_FILE)
}

fn lfm2_file() -> PathBuf {
    lfm2_packaged().unwrap_or_else(lfm2_downloaded)
}

/// Whether LFM2's model is here, in the package or downloaded
pub fn lfm2_ready() -> bool {
    lfm2_file().is_file()
}

/// Whether LFM2 can translate now: in this build, on this processor, its model here
pub fn lfm2_usable() -> bool {
    lfm2_unavailable().is_none() && lfm2_ready()
}

// ---- Downloads -----------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Work {
    working: bool,
    progress: f32,
    last_step: f32,
    error: Option<String>,
}

static WORK: LazyLock<Mutex<[Work; 2]>> = LazyLock::new(Mutex::default);

/// One download per engine at a time
static DOWNLOADING: LazyLock<[tokio::sync::Mutex<()>; 2]> = LazyLock::new(Default::default);

fn work() -> std::sync::MutexGuard<'static, [Work; 2]> {
    WORK.lock().unwrap_or_else(|it| it.into_inner())
}

fn begin(engine: Engine) {
    work()[engine.index()] = Work {
        working: true,
        ..Work::default()
    };
    notify();
}

fn end(engine: Engine, error: Option<&String>) {
    {
        let mut work = work();
        let it = &mut work[engine.index()];
        it.working = false;
        it.error = error.cloned();
    }
    notify();
}

fn step(engine: Engine, done: f32) {
    {
        let mut work = work();
        let it = &mut work[engine.index()];
        it.progress = done;
        if done - it.last_step < 0.01 && done < 1.0 {
            return;
        }
        it.last_step = done;
    }
    notify();
}

/// Downloads the Firefox models `source` → `target` needs (Japanese → English, and from English on
/// into another language), if they aren't there yet
pub async fn download_firefox(source: &str, target: &str) -> Result<(), String> {
    let _one = DOWNLOADING[Engine::Firefox.index()].lock().await;
    let missing: Vec<(String, String)> = firefox_models::pairs(source, target)
        .into_iter()
        .filter(|it| !installed(it))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    begin(Engine::Firefox);
    let done = async {
        let records = download::text(firefox_models::RECORDS_URL)
            .await
            .map_err(|it| format!("Mozilla's list of models: {it}"))?;
        let models = firefox_models::models(&records).map_err(|it| format!("Mozilla's list of models: {it}"))?;
        let chosen = missing
            .iter()
            .map(|pair| {
                models
                    .get(pair)
                    .cloned()
                    .ok_or_else(|| format!("Firefox can't translate {} into {}", pair.0, pair.1))
            })
            .collect::<Result<Vec<Model>, String>>()?;
        let total = chosen.iter().map(|it| it.size().max(0) as u64).sum::<u64>().max(1);
        let mut before = 0;
        for (pair, model) in missing.iter().zip(&chosen) {
            install(model, pair_dir(pair), before, total).await?;
            before += model.size().max(0) as u64;
        }
        Ok(())
    }
    .await;
    if let Err(error) = &done {
        log::warn!("Downloading Firefox's models failed: {error}");
    }
    end(Engine::Firefox, done.as_ref().err());
    done
}

/// `model`'s files into `dir`, named by their type, each checked against its SHA-256; `version`
/// last, the mark it's all there
async fn install(model: &Model, dir: PathBuf, before: u64, total: u64) -> Result<(), String> {
    let part = dir.with_extension("part");
    let _ = tokio::fs::remove_dir_all(&part).await;
    tokio::fs::create_dir_all(&part).await.map_err(|it| it.to_string())?;
    let done = async {
        let mut offset = before;
        for file in &model.files {
            let at = offset;
            download::to_file_checked(&file.url(), &part.join(&file.type_), &file.sha256, move |done, _| {
                step(Engine::Firefox, (at + done) as f32 / total as f32)
            })
            .await
            .map_err(|it| format!("{}: {it}", file.name))?;
            offset += file.size.max(0) as u64;
        }
        tokio::fs::write(part.join("version"), &model.version)
            .await
            .map_err(|it| it.to_string())?;
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::rename(&part, &dir)
            .await
            .map_err(|_| "Couldn't save the model".to_string())
    }
    .await;
    let _ = tokio::fs::remove_dir_all(&part).await;
    done
}

/// Downloads LFM2's model (230 MB), if it isn't there yet
pub async fn download_lfm2() -> Result<(), String> {
    if let Some(why) = lfm2_unavailable() {
        return Err(why.into());
    }
    let _one = DOWNLOADING[Engine::Lfm2.index()].lock().await;
    if lfm2_ready() {
        return Ok(());
    }
    begin(Engine::Lfm2);
    let file = lfm2_downloaded();
    let part = file.with_extension("part");
    let done = download::to_file_checked(LFM2_URL, &part, LFM2_SHA256, |done, total| {
        step(Engine::Lfm2, done as f32 / total.unwrap_or(LFM2_SIZE).max(1) as f32)
    })
    .await
    .map_err(|it| format!("LFM2's model: {it}"));
    let done = match done {
        Ok(()) => tokio::fs::rename(&part, &file)
            .await
            .map_err(|_| "Couldn't save LFM2's model".to_string()),
        Err(error) => Err(error),
    };
    if let Err(error) = &done {
        log::warn!("Downloading LFM2 failed: {error}");
    }
    end(Engine::Lfm2, done.as_ref().err());
    done
}

/// Deletes `engine`'s downloaded models, closed first
pub async fn delete(engine: Engine) -> Result<(), String> {
    let _one = DOWNLOADING[engine.index()].lock().await;
    match engine {
        Engine::Firefox => {
            #[cfg(feature = "offline-translation")]
            firefox_worker::unload().await;
            remove(firefox_root()).await
        }
        Engine::Lfm2 => {
            #[cfg(feature = "lfm2")]
            lfm2_worker::unload().await;
            remove(lfm2_downloaded().parent().map(PathBuf::from).unwrap_or_default()).await
        }
    }?;
    work()[engine.index()].error = None;
    notify();
    Ok(())
}

async fn remove(dir: PathBuf) -> Result<(), String> {
    match tokio::fs::remove_dir_all(&dir).await {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't delete {}: {error}", dir.display())),
        _ => Ok(()),
    }
}

/// What the Settings page shows of the engines, for the languages translated into: each one's
/// state as text, whether it's `ready` (downloaded, or in the package), `working` (downloading),
/// `available` (in this build, on this processor) and `deletable` (downloaded, so Delete has
/// something to delete)
pub fn models(targets: &[String]) -> Json {
    let work = work().clone();
    let language = targets.iter().map(|it| TargetLanguage::of(it).name).collect::<Vec<_>>().join(", ");
    let firefox = &work[Engine::Firefox.index()];
    let firefox_ready = targets.iter().all(|it| firefox_ready(TargetLanguage::JAPANESE, it));
    let firefox_text = if !firefox_built() {
        "not in this build of Hiroi".to_string()
    } else if firefox.working {
        format!("downloading… {}%", (firefox.progress * 100.0) as i32)
    } else if let Some(error) = &firefox.error {
        format!("couldn't download: {error}")
    } else if firefox_ready {
        "downloaded".into()
    } else {
        // Japanese → English, and from English into each other language
        format!(
            "not downloaded (about {} MB, downloaded on first use)",
            70 + 40 * targets.iter().filter(|it| *it != "en").count()
        )
    };
    let lfm2 = &work[Engine::Lfm2.index()];
    let lfm2_downloaded = lfm2_downloaded().is_file();
    let lfm2_text = if let Some(why) = lfm2_unavailable() {
        why.to_string()
    } else if lfm2.working {
        format!("downloading… {}%", (lfm2.progress * 100.0) as i32)
    } else if let Some(error) = &lfm2.error {
        format!("couldn't download: {error}")
    } else if lfm2_packaged().is_some() {
        if lfm2_downloaded {
            "comes with Hiroi (the copy downloaded before, 230 MB, isn't needed any more)".into()
        } else {
            "comes with Hiroi".into()
        }
    } else if lfm2_downloaded {
        "downloaded (230 MB)".into()
    } else {
        "not downloaded (230 MB)".into()
    };
    json!({
        "firefox": {
            "text": format!("Firefox's models for {language}: {firefox_text}"),
            "ready": firefox_ready,
            "working": firefox.working,
            "available": firefox_built(),
            "deletable": firefox_ready,
        },
        "lfm2": {
            "text": format!("LFM2's model: {lfm2_text}"),
            "ready": lfm2_ready(),
            "working": lfm2.working,
            "available": lfm2_unavailable().is_none(),
            "deletable": lfm2_downloaded,
        },
    })
}

thread_local! {
    /// Called on GTK's thread when a download's status changes, by their number
    static LISTENERS: RefCell<Vec<(u64, Box<dyn Fn()>)>> = RefCell::default();
}

static NEXT_LISTENER: AtomicU64 = AtomicU64::new(1);

/// Calls `listener` on GTK's thread whenever a download's status changes, until [remove_listener]
pub fn add_listener(listener: impl Fn() + 'static) -> u64 {
    let id = NEXT_LISTENER.fetch_add(1, Ordering::Relaxed);
    LISTENERS.with_borrow_mut(|it| it.push((id, Box::new(listener))));
    id
}

pub fn remove_listener(id: u64) {
    LISTENERS.with_borrow_mut(|it| it.retain(|(i, _)| *i != id));
}

fn notify() {
    glib::MainContext::default().invoke(|| {
        let listeners = LISTENERS.take();
        for (_, listener) in &listeners {
            listener();
        }
        LISTENERS.with_borrow_mut(|it| {
            let added = std::mem::take(it);
            *it = listeners;
            it.extend(added);
        });
    });
}

/// What's being downloaded now, to say while a translation waits for it
pub fn downloading() -> Option<String> {
    let work = work();
    let firefox = &work[Engine::Firefox.index()];
    firefox
        .working
        .then(|| format!("Downloading Firefox's translation models… {}%", (firefox.progress * 100.0) as i32))
}

// ---- Translating ---------------------------------------------------------------------------

/// Each of `texts` from `source` into `target` by Firefox's models, in one go; downloaded first
/// if they aren't here yet
pub async fn translate_firefox(texts: Vec<String>, source: &str, target: &str) -> Result<Vec<String>, String> {
    #[cfg(not(feature = "offline-translation"))]
    {
        let _ = (texts, source, target);
        Err("Firefox's models aren't in this build of Hiroi".into())
    }
    #[cfg(feature = "offline-translation")]
    {
        if !firefox_ready(source, target) {
            download_firefox(source, target).await?;
        }
        let dirs = firefox_models::pairs(source, target).iter().map(pair_dir).collect();
        let out = firefox_worker::translate(dirs, texts).await?;
        Ok(out.into_iter().map(|it| it.trim().to_string()).collect())
    }
}

/// `text` from `source` into `target`: by LFM2 between Japanese and English, and on with
/// Firefox's models into or from another language. `on_text` gets LFM2's translation as it
/// grows, where it's the last step. A text for the `background` waits for those someone waits for.
pub async fn translate_lfm2(
    text: &str,
    source: &str,
    target: &str,
    on_text: Option<Arc<dyn Fn(&str) + Send + Sync>>,
    background: bool,
) -> Result<String, String> {
    if let Some(why) = lfm2_unavailable() {
        return Err(why.into());
    }
    if !lfm2_ready() {
        return Err("LFM2's model isn't here: download it (Settings → Translation)".into());
    }
    let steps = lfm2_model::steps(source, target).ok_or("LFM2 only translates from or into Japanese")?;
    let last = steps.len() - 1;
    let mut current = text.to_string();
    for (i, step) in steps.into_iter().enumerate() {
        current = if step.lfm2 {
            generate(current, &step.to, if i == last { on_text.clone() } else { None }, background).await?
        } else {
            translate_firefox(vec![current], &step.from, &step.to)
                .await?
                .pop()
                .unwrap_or_default()
        };
    }
    Ok(current)
}

async fn generate(
    text: String,
    target: &str,
    on_text: Option<Arc<dyn Fn(&str) + Send + Sync>>,
    background: bool,
) -> Result<String, String> {
    #[cfg(not(feature = "lfm2"))]
    {
        let _ = (text, target, on_text, background);
        Err("LFM2 isn't in this build of Hiroi".into())
    }
    #[cfg(feature = "lfm2")]
    {
        let answer = lfm2_worker::generate(lfm2_file(), lfm2_model::system_prompt(target), text, on_text, background).await?;
        Ok(lfm2_model::clean(&answer))
    }
}

/// How long the models stay loaded after their last translation: loading them again takes a
/// moment (Firefox's 0.6 s, LFM2's 0.2 s), keeping them a few hundred MB
#[cfg(any(feature = "offline-translation", feature = "lfm2"))]
const IDLE: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Calls `unload` after [IDLE] unless another job came since: `jobs` counts a worker's jobs,
/// `job` is this one's number
#[cfg(any(feature = "offline-translation", feature = "lfm2"))]
fn unload_when_idle(jobs: &'static AtomicU64, job: u64, unload: impl FnOnce() + Send + 'static) {
    crate::runtime::runtime().spawn(async move {
        tokio::time::sleep(IDLE).await;
        if jobs.load(Ordering::Relaxed) == job {
            unload();
        }
    });
}

/// slimt's service and the two language pairs' models used last, on a thread of their own
#[cfg(feature = "offline-translation")]
mod firefox_worker {
    use std::path::{Path, PathBuf};
    use std::sync::LazyLock;
    use std::sync::atomic::{AtomicU64, Ordering};

    use hiroi_translation::slimt::{Model, Service};
    use tokio::sync::{mpsc, oneshot};

    enum Job {
        /// Through the models in these folders, one after another (Japanese → English → German)
        Translate {
            dirs: Vec<PathBuf>,
            texts: Vec<String>,
            reply: oneshot::Sender<Result<Vec<String>, String>>,
        },
        /// Every model closed (to delete them)
        Unload(oneshot::Sender<()>),
        /// Every model closed, nothing translated for a while
        Idle,
    }

    static JOBS: AtomicU64 = AtomicU64::new(0);

    static WORKER: LazyLock<mpsc::UnboundedSender<Job>> = LazyLock::new(|| {
        let (sender, receiver) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("hiroi-firefox".into())
            .spawn(move || run(receiver))
            .expect("a thread for Firefox's models");
        sender
    });

    pub async fn translate(dirs: Vec<PathBuf>, texts: Vec<String>) -> Result<Vec<String>, String> {
        let (reply, answer) = oneshot::channel();
        let job = JOBS.fetch_add(1, Ordering::Relaxed) + 1;
        WORKER
            .send(Job::Translate { dirs, texts, reply })
            .map_err(|_| "The translation stopped".to_string())?;
        let answer = answer.await.map_err(|_| "The translation stopped".to_string())?;
        super::unload_when_idle(&JOBS, job, || {
            let _ = WORKER.send(Job::Idle);
        });
        answer
    }

    pub async fn unload() {
        let (done, answer) = oneshot::channel();
        if WORKER.send(Job::Unload(done)).is_ok() {
            let _ = answer.await;
        }
    }

    fn run(mut jobs: mpsc::UnboundedReceiver<Job>) {
        let mut service: Option<Service> = None;
        // The last used last
        let mut open: Vec<(PathBuf, Model)> = Vec::new();
        while let Some(job) = jobs.blocking_recv() {
            match job {
                Job::Translate { dirs, texts, reply } => {
                    let _ = reply.send(translate_now(&mut service, &mut open, &dirs, &texts));
                }
                Job::Unload(done) => {
                    open.clear();
                    let _ = done.send(());
                }
                Job::Idle if !open.is_empty() => {
                    open.clear();
                    log::info!("Closed Firefox's models, not used for a while");
                }
                Job::Idle => {}
            }
        }
    }

    fn translate_now(
        service: &mut Option<Service>,
        open: &mut Vec<(PathBuf, Model)>,
        dirs: &[PathBuf],
        texts: &[String],
    ) -> Result<Vec<String>, String> {
        if service.is_none() {
            *service = Some(Service::new().map_err(|it| it.to_string())?);
        }
        let mut models = Vec::new();
        for dir in dirs {
            let model = match open.iter().position(|(it, _)| it == dir) {
                Some(i) => open.remove(i).1,
                None => load(dir)?,
            };
            models.push((dir.clone(), model));
        }
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let service = service.as_mut().expect("made above");
        let done = match models.as_mut_slice() {
            [(_, first)] => service.translate(first, None, &texts),
            [(_, first), (_, second)] => service.translate(first, Some(second), &texts),
            _ => Err(hiroi_translation::Error("No model for these languages".into())),
        };
        open.extend(models);
        while open.len() > 2 {
            open.remove(0);
        }
        done.map_err(|it| it.to_string())
    }

    fn load(dir: &Path) -> Result<Model, String> {
        let file = |name: &str| Some(dir.join(name)).filter(|it| it.is_file());
        let model = file("model").ok_or("The on-device model isn't downloaded")?;
        let vocabulary = file("vocab")
            .or_else(|| file("srcvocab"))
            .ok_or("The on-device model has no vocabulary")?;
        let shortlist = file("lex").ok_or("The on-device model has no shortlist")?;
        let started = std::time::Instant::now();
        let loaded = Model::load(&model, &vocabulary, file("trgvocab").as_deref(), &shortlist).map_err(|it| it.to_string())?;
        log::info!("Loaded Firefox's model {} in {} ms", dir.display(), started.elapsed().as_millis());
        Ok(loaded)
    }
}

/// LFM2 loaded, on a thread of its own, translating up to four texts at once: those waited for
/// (a block right clicked, the panel's) first, the background's standing still meanwhile, each
/// joining those being translated at their next token
#[cfg(feature = "lfm2")]
mod lfm2_worker {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, LazyLock};

    use hiroi_core::translation::lfm2_model;
    use hiroi_translation::llm::{self, Llm};
    use tokio::sync::{mpsc, oneshot};

    struct Generate {
        model: PathBuf,
        system: &'static str,
        text: String,
        on_text: Option<Arc<dyn Fn(&str) + Send + Sync>>,
        reply: oneshot::Sender<Result<String, String>>,
        /// A block in the background: after those someone waits for
        background: bool,
    }

    enum Job {
        Generate(Generate),
        Unload(oneshot::Sender<()>),
        /// Closed, nothing translated for a while
        Idle,
    }

    /// Texts translated at once
    const AT_ONCE: usize = 4;

    static JOBS: AtomicU64 = AtomicU64::new(0);

    static WORKER: LazyLock<mpsc::UnboundedSender<Job>> = LazyLock::new(|| {
        let (sender, receiver) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("hiroi-lfm2".into())
            .spawn(move || run(receiver))
            .expect("a thread for LFM2");
        sender
    });

    pub async fn generate(
        model: PathBuf,
        system: &'static str,
        text: String,
        on_text: Option<Arc<dyn Fn(&str) + Send + Sync>>,
        background: bool,
    ) -> Result<String, String> {
        let (reply, answer) = oneshot::channel();
        let job = JOBS.fetch_add(1, Ordering::Relaxed) + 1;
        WORKER
            .send(Job::Generate(Generate {
                model,
                system,
                text,
                on_text,
                reply,
                background,
            }))
            .map_err(|_| "The translation stopped".to_string())?;
        let answer = answer.await.map_err(|_| "The translation stopped".to_string())?;
        super::unload_when_idle(&JOBS, job, || {
            let _ = WORKER.send(Job::Idle);
        });
        answer
    }

    pub async fn unload() {
        let (done, answer) = oneshot::channel();
        if WORKER.send(Job::Unload(done)).is_ok() {
            let _ = answer.await;
        }
    }

    /// llama.cpp's threads: half the processor's (its cores, where each runs two), 2 to 8;
    /// measured on 8 cores, 4 threads 0.33 s a sentence, 8 threads 0.25 s
    fn threads() -> usize {
        let all = std::thread::available_parallelism().map_or(4, |it| it.get());
        (all / 2).clamp(2, 8).min(all)
    }

    /// The jobs waiting, and what's to be done once the texts being translated are
    #[derive(Default)]
    struct Waiting {
        texts: VecDeque<Generate>,
        unload: Vec<oneshot::Sender<()>>,
        idle: bool,
    }

    impl Waiting {
        fn add(&mut self, job: Job) {
            match job {
                // Nobody waits for it any more (the overlay closed)
                Job::Generate(it) if it.reply.is_closed() => {}
                Job::Generate(it) => self.texts.push_back(it),
                Job::Unload(done) => self.unload.push(done),
                Job::Idle => self.idle = true,
            }
        }

        /// The next text for `model` and `system`: one waited for before the background's (none of
        /// those with `only_waited`), none while another model or prompt's waits (those being
        /// translated finish first)
        fn next(&mut self, model: &PathBuf, system: &str, only_waited: bool) -> Option<Generate> {
            self.texts.retain(|it| !it.reply.is_closed());
            if !self.unload.is_empty() || self.texts.iter().any(|it| it.model != *model || it.system != system) {
                return None;
            }
            let i = self
                .texts
                .iter()
                .position(|it| !it.background)
                .or(if only_waited || self.texts.is_empty() { None } else { Some(0) })?;
            self.texts.remove(i)
        }

        /// Those waited for whose text is being translated already (in the background) get that one's
        /// translation: with it in `taken`
        fn join(&mut self, model: &PathBuf, system: &str, taken: &mut [Vec<Generate>]) {
            let mut i = 0;
            while i < self.texts.len() {
                let it = &self.texts[i];
                let same = |jobs: &&mut Vec<Generate>| jobs.first().is_some_and(|job| job.text == it.text);
                if it.background || it.model != *model || it.system != system {
                    i += 1;
                } else if let Some(jobs) = taken.iter_mut().find(same) {
                    jobs.extend(self.texts.remove(i));
                } else {
                    i += 1;
                }
            }
        }
    }

    fn run(mut jobs: mpsc::UnboundedReceiver<Job>) {
        // ggml's CPU code chosen (x86-64-v3's where the processor runs it) before llama.cpp starts
        llm::init(None);
        log::info!("LFM2 runs ggml's {:?} CPU code", llm::cpu_code());
        let mut loaded: Option<(PathBuf, Llm)> = None;
        let mut waiting = Waiting::default();
        loop {
            while let Ok(job) = jobs.try_recv() {
                waiting.add(job);
            }
            for done in waiting.unload.drain(..) {
                loaded = None;
                let _ = done.send(());
            }
            if std::mem::take(&mut waiting.idle) && waiting.texts.is_empty() && loaded.is_some() {
                loaded = None;
                log::info!("Closed LFM2, not used for a while");
            }
            waiting.texts.retain(|it| !it.reply.is_closed());
            // The first waited for, else the background's first
            let first = waiting
                .texts
                .iter()
                .position(|it| !it.background)
                .or(if waiting.texts.is_empty() { None } else { Some(0) });
            let Some(first) = first.and_then(|i| waiting.texts.remove(i)) else {
                match jobs.blocking_recv() {
                    Some(job) => waiting.add(job),
                    None => return,
                }
                continue;
            };
            if loaded.as_ref().is_none_or(|(path, _)| *path != first.model) {
                loaded = None;
                let started = std::time::Instant::now();
                match Llm::load(&first.model, threads(), AT_ONCE) {
                    Ok(llm) => {
                        log::info!("Loaded LFM2 in {} ms", started.elapsed().as_millis());
                        loaded = Some((first.model.clone(), llm));
                    }
                    Err(error) => {
                        let _ = first.reply.send(Err(error.to_string()));
                        continue;
                    }
                }
            }
            let (model, llm) = loaded.as_mut().expect("loaded above");
            let system = first.system;
            let mut first = Some(first);
            // Those taken, by their number: where their translation goes (none once it's done)
            let taken: RefCell<Vec<Vec<Generate>>> = RefCell::default();
            let waiting = RefCell::new(&mut waiting);
            let jobs = RefCell::new(&mut jobs);
            // The jobs that came meanwhile
            let receive = || {
                let mut waiting = waiting.borrow_mut();
                while let Ok(job) = jobs.borrow_mut().try_recv() {
                    waiting.add(job);
                }
                waiting.join(model, system, &mut taken.borrow_mut());
            };
            let answered = llm.generate_each(
                system,
                lfm2_model::MAX_TOKENS,
                &mut |only_waited| {
                    receive();
                    if only_waited && first.as_ref().is_some_and(|it| it.background) {
                        return None;
                    }
                    let next = first.take().or_else(|| waiting.borrow_mut().next(model, system, only_waited))?;
                    let text = next.text.clone();
                    taken.borrow_mut().push(vec![next]);
                    Some(text)
                },
                &mut |index| {
                    receive();
                    taken
                        .borrow()
                        .get(index)
                        .is_some_and(|jobs| jobs.iter().any(|it| !it.background && !it.reply.is_closed()))
                },
                &mut |index, so_far| {
                    let taken = taken.borrow();
                    let Some(jobs) = taken.get(index) else { return false };
                    for on_text in jobs.iter().filter_map(|it| it.on_text.as_ref()) {
                        on_text(&lfm2_model::clean(so_far));
                    }
                    jobs.iter().any(|it| !it.reply.is_closed())
                },
                &mut |index, answer| {
                    let done = taken.borrow_mut().get_mut(index).map(std::mem::take);
                    let answer = answer.map_err(|it| it.to_string());
                    for job in done.into_iter().flatten() {
                        let _ = job.reply.send(answer.clone());
                    }
                    true
                },
            );
            if let Err(error) = answered {
                for job in taken.into_inner().into_iter().flatten() {
                    let _ = job.reply.send(Err(error.to_string()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_are_named_as_the_services() {
        assert_eq!(Engine::of("firefox"), Some(Engine::Firefox));
        assert_eq!(Engine::of("lfm2"), Some(Engine::Lfm2));
        assert_eq!(Engine::of("deepl"), None);
        // Where it's built and the processor runs it, LFM2 is offered
        assert_eq!(lfm2_unavailable().is_none(), cfg!(feature = "lfm2") && processor_runs_lfm2());
        assert_eq!(firefox_built(), cfg!(feature = "offline-translation"));
    }

    #[test]
    fn lfm2s_file_is_the_one_the_apk_has() {
        assert!(LFM2_URL.ends_with(LFM2_FILE));
        assert_eq!(LFM2_SHA256.len(), 64);
    }

    #[test]
    fn lfm2s_model_is_found_as_the_packages_have_it() {
        let root = std::env::temp_dir().join(format!("hiroi-lfm2-package-{}", std::process::id()));
        let (bin, models) = (root.join("bin"), root.join("share/hiroi/lfm2"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&models).unwrap();
        assert_eq!(lfm2_packaged_in(&bin), None);
        std::fs::write(models.join(LFM2_FILE), "model").unwrap();
        let found = lfm2_packaged_in(&bin).map(|it| it.canonicalize().unwrap());
        assert_eq!(found, Some(models.join(LFM2_FILE).canonicalize().unwrap()));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
