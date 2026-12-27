//! What the app's sessions share: the dictionaries (core's DictionaryDb over the app's
//! files/dictionaries and files/dictionaries.json), the lookup history and word comments, HTTP,
//! the local audio database and the example sentences; and the dictionaries' import. Kotlin's
//! side is RustCore.kt's `AppBridge`. The app has no other copy of these: the dictionary page,
//! settings files and stats change them here (dictionaries.rs, stores.rs).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use hiroi_core::anki::card_creator::Examples;
use hiroi_core::anki::example_corpus::ExampleCorpus;
use hiroi_core::anki::example_sentences::{ExampleSentences, HttpFetch};
use hiroi_core::anki::note_type_styles::NoteTypeStyles;
use hiroi_core::audio::local_audio::LocalAudioStore;
use hiroi_core::dictionary::dictionary_db::{DictionaryDb, Progress};
use hiroi_core::stats::lookup_history::LookupHistory;
use hiroi_core::stats::word_comments::WordComments;
use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString};
use jni::sys::jlong;
use serde_json::json;

use crate::adapters::{BridgeHttp, LocalAudio};
use crate::bridge::{Bridge, KotlinBridge, ask};
use crate::outcome::dictionary_info_json;
use crate::{Error, Thrown};

pub(crate) struct App {
    pub bridge: Arc<dyn Bridge>,
    /// The app's files folder
    pub files: PathBuf,
    pub db: Arc<DictionaryDb>,
    pub history: Arc<LookupHistory>,
    pub comments: Arc<WordComments>,
    pub http: BridgeHttp,
    pub local_audio: Arc<dyn LocalAudioStore>,
    pub examples: Arc<dyn Examples>,
    /// The dictionaries' stylesheets for the note type (files/note-type-styles.json, the Kotlin's file too)
    pub styles: Arc<NoteTypeStyles>,
}

static APP: OnceLock<App> = OnceLock::new();

/// The app's shared parts, once `HiroiNative.init` has made them
pub(crate) fn app() -> Result<&'static App, Error> {
    APP.get().ok_or_else(|| Error::Failed("HiroiNative.init wasn't called".into()))
}

/// The app's bridge, for its log; None before `init`
pub(crate) fn bridge() -> Option<&'static Arc<dyn Bridge>> {
    APP.get().map(|app| &app.bridge)
}

impl App {
    fn new(bridge: Arc<dyn Bridge>, files: &Path) -> App {
        let profile = bridge.clone();
        let raster = bridge.clone();
        let db = DictionaryDb::new(
            files.join("dictionaries"),
            files.join("dictionaries.json"),
            move || ask(&*profile, "profile", "").and_then(|it| it.parse().ok()).unwrap_or(0),
            move |bytes| raster_size(&*raster, bytes),
        );
        let history = Arc::new(LookupHistory::new(files.join("lookups.tsv")));
        // For the overlay's marks of words looked up
        let changed = bridge.clone();
        history.add_listener(move || {
            ask(&*changed, "lookupsChanged", "");
        });
        let examples_bridge = bridge.clone();
        let opened: Mutex<Option<(String, SystemTime, Arc<ExampleCorpus>)>> = Mutex::new(None);
        let examples = ExampleSentences::with_corpus(HttpFetch(BridgeHttp::new(bridge.clone())), move || corpus(&*examples_bridge, &opened));
        App {
            db: Arc::new(db),
            history,
            comments: Arc::new(WordComments::new(files.join("comments.json"))),
            http: BridgeHttp::new(bridge.clone()),
            local_audio: Arc::new(LocalAudio(bridge.clone())),
            examples: Arc::new(examples),
            styles: Arc::new(NoteTypeStyles::new(files.join("note-type-styles.json"))),
            files: files.to_path_buf(),
            bridge,
        }
    }
}

/// A PNG's, JPEG's… width and height, from Android's BitmapFactory: "width height"
fn raster_size(bridge: &dyn Bridge, bytes: &[u8]) -> Option<(i32, i32)> {
    let answer = bridge.send("rasterSize", "", bytes).ok().flatten()?;
    let (width, height) = answer.split_once(' ')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// Tatoeba's sentences on the phone, if they're there (OfflineExamples), opened once for each
/// file the app has (a new download is a new file's time)
fn corpus(bridge: &dyn Bridge, opened: &Mutex<Option<(String, SystemTime, Arc<ExampleCorpus>)>>) -> Option<Arc<ExampleCorpus>> {
    let path = ask(bridge, "examplesFile", "")?;
    let time = std::fs::metadata(&path).and_then(|it| it.modified()).ok()?;
    let mut opened = opened.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, t, corpus)) = opened.as_ref()
        && *p == path
        && *t == time
    {
        return Some(corpus.clone());
    }
    let corpus = Arc::new(ExampleCorpus::open(Path::new(&path)).ok()?);
    *opened = Some((path, time, corpus.clone()));
    Some(corpus)
}

/// `HiroiNative.init(app, files)`: the shared parts over the app's files folder, with `app` (an
/// `AppBridge`) answering what they ask of the app. Once; later calls change nothing.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_init<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    bridge: JObject<'local>,
    files: JString<'local>,
) {
    env.with_env(|env| -> Result<(), Error> {
        if APP.get().is_some() {
            return Ok(());
        }
        let bridge: Arc<dyn Bridge> = KotlinBridge::new(env, &bridge)?.ok_or_else(|| Error::Failed("no bridge".into()))?;
        let files = PathBuf::from(files.try_to_string(env)?);
        let _ = APP.set(App::new(bridge, &files));
        // Read now, so its first reading (which deletes files no dictionary has) comes before any import
        app()?.db.has_dictionaries();
        Ok(())
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.dictionaryImport(zip, progress)`: imports the Yomitan dictionary in file `zip`,
/// telling `progress` (a Bridge: "progress", `[text, done, total]`) how far it is; the
/// dictionary as JSON. Blocks: call it off the main thread.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_dictionaryImport<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    zip: JString<'local>,
    progress: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env| -> Result<JString<'local>, Error> {
        let zip = PathBuf::from(zip.try_to_string(env)?);
        let progress = KotlinBridge::new(env, &progress)?;
        let info = app()?
            .db
            .import(&zip, &mut |p| tell(progress.as_deref(), &p))
            .map_err(|e| Error::Failed(e.to_string()));
        crate::release_memory();
        let info = info?;
        Ok(JString::from_str(env, dictionary_info_json(&info).to_string())?)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.dictionaryReplace(id, zip, progress)`: dictionary `id` replaced by its update in
/// `zip`, as [Java_io_github_kvth_hiroi_HiroiNative_dictionaryImport]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_dictionaryReplace<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    zip: JString<'local>,
    progress: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env| -> Result<JString<'local>, Error> {
        let zip = PathBuf::from(zip.try_to_string(env)?);
        let progress = KotlinBridge::new(env, &progress)?;
        let info = app()?
            .db
            .replace(id, &zip, &mut |p| tell(progress.as_deref(), &p))
            .map_err(|e| Error::Failed(e.to_string()));
        crate::release_memory();
        let info = info?;
        Ok(JString::from_str(env, dictionary_info_json(&info).to_string())?)
    })
    .resolve::<Thrown>()
}

fn tell(progress: Option<&KotlinBridge>, p: &Progress) {
    if let Some(progress) = progress {
        ask(progress, "progress", &json!([p.text, p.done, p.total]).to_string());
    }
}
