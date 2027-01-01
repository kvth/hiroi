//! Port of the Kotlin core's `dictionary/DictionaryDb.kt`.
//!
//! The list is the Kotlin's JSON file (`dictionaries.json`, no SQLite): this reads what the app
//! and the desktop wrote and writes what they read. Errors Kotlin throws are [Error]s here; the
//! lookups ([DictionaryStore]) give nothing from a dictionary whose file can't be opened, as
//! Kotlin's give nothing from one deleted meanwhile.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, RwLock, TryLockError};

use indexmap::{IndexMap, IndexSet};
use regex::Regex;
use serde_json::{Map, Value as Json, json};

use crate::dictionary::dictionary_file::{self, DictionaryFacts, DictionaryFile, PreparedMeta, PreparedTerms, WriterOptions};
use crate::dictionary::dictionary_images::{self, DictionaryMedia};
use crate::dictionary::dictionary_info::{DictionaryInfo, DictionarySummary};
use crate::dictionary::dictionary_kind::DictionaryKind;
use crate::dictionary::hiroi_collection::{self, CollectionError};
use crate::dictionary::meanings;
use crate::dictionary::result_tabs;
use crate::dictionary::translator::{DictionaryStore, Wildcard, java_hash, utf16_len};
use crate::dictionary::yomitan::{self, KanjiEntry, TagInfo, TermEntry, TermMeta, YomitanError};
use crate::dictionary::zip_archive::{self, ZipArchive, ZipWriter};
use crate::dictionary::zip_stream::ZipStream;
use crate::japanese::japanese;
use crate::org_json;
use crate::settings::settings_backup::DictionaryState;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    File(dictionary_file::Error),
    Yomitan(YomitanError),
    Collection(CollectionError),
    /// Kotlin's IllegalArgumentException: not a Yomitan dictionary, already imported, gone…
    Invalid(String),
    /// The list's file can't be read: nothing is changed then, so it isn't lost
    List(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => std::fmt::Display::fmt(e, f),
            Error::File(e) => std::fmt::Display::fmt(e, f),
            Error::Yomitan(e) => std::fmt::Display::fmt(e, f),
            Error::Collection(e) => std::fmt::Display::fmt(e, f),
            Error::Invalid(message) => f.write_str(message),
            Error::List(message) => write!(f, "The dictionary list can't be read: {message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => std::error::Error::source(e),
            Error::File(e) => std::error::Error::source(e),
            Error::Yomitan(e) => std::error::Error::source(e),
            Error::Collection(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<dictionary_file::Error> for Error {
    fn from(e: dictionary_file::Error) -> Self {
        Error::File(e)
    }
}

impl From<YomitanError> for Error {
    fn from(e: YomitanError) -> Self {
        Error::Yomitan(e)
    }
}

impl From<CollectionError> for Error {
    fn from(e: CollectionError) -> Self {
        Error::Collection(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// A dictionary in the list; `file` is its file's name in the folder, `position` its place (1
/// the first). `styles` is its styles.css, `summary` its index.json (with its update links).
#[derive(Debug, Clone)]
struct Entry {
    info: DictionaryInfo,
    position: usize,
    file: String,
    styles: Option<Arc<str>>,
    summary: Option<Arc<str>>,
}

/// A profile's order of the dictionaries (their ids; those it leaves out go after them, in the list's order) and those it has off
#[derive(Debug, Clone, Default)]
struct Layout {
    order: Vec<i64>,
    off: IndexSet<i64>,
}

/// The list as stored: the dictionaries in profile 0's order with its switches, and the other
/// profiles' [Layout]s by id. `broken`: the file couldn't be read (then nothing is written).
#[derive(Debug, Default)]
struct Stored {
    entries: Arc<Vec<Entry>>,
    layouts: BTreeMap<i32, Layout>,
    broken: Option<String>,
}

/// How far a long piece of work is: a short status line, and `done` of `total`; a `total` of 0 is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub text: String,
    pub done: u64,
    pub total: u64,
}

impl Progress {
    pub fn new(text: impl Into<String>, done: u64, total: u64) -> Self {
        Progress {
            text: text.into(),
            done,
            total,
        }
    }
}

/// What importing a collection did: the dictionaries it added, and those it left out because they were already there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionImport {
    pub added: Vec<String>,
    pub skipped: Vec<String>,
}

static BANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(term_bank|term_meta_bank|kanji_bank|kanji_meta_bank|tag_bank)_([0-9]+)\.json$").unwrap());

// Yomitan's words for telling ranks from occurrence counts (sort-frequency-dictionary-controller.js)
const MORE_COMMON: [&str; 10] = ["来る", "言う", "出る", "入る", "方", "男", "女", "今", "何", "時"];
const LESS_COMMON: [&str; 10] = ["行なう", "論じる", "過す", "行方", "人口", "猫", "犬", "滝", "理", "暁"];

/// Rows a bank is read in at a time, and how many the glossaries' deflate dictionary is made from
const CHUNK: usize = 2000;
const SAMPLE: usize = 8000;

const BUFFER: usize = 1 << 16;

/// How much the banks being parsed ahead of the writer may take: Kotlin's is a third of the
/// JVM's heap; a phone's heap is about this big
const PARSE_BUDGET: u64 = 192 << 20;

/// Threads parsing banks while another writes them: a desktop's 8 cores parse Jitendex in about
/// half the time 4 do; past that the writer is what takes long
fn parse_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    cores.saturating_sub(1).clamp(1, 8)
}

/// How many terms of a dictionary are looked at to tell whether it's one of names
const NAME_SAMPLE: usize = 200;

/// The imported Yomitan dictionaries: each in a file of its own ([DictionaryFile]) in `folder`, and
/// their list in `list`, a JSON file, with their order (their priority: the first comes first) and
/// switches. The list is kept in memory, so a lookup only opens the files of the dictionaries it
/// needs; each change writes the file anew. `raster_size` tells a PNG's, JPEG's… width and height
/// (None if it can't), for the images some dictionaries come with.
///
/// Each settings profile (`settings::profiles`) has its own order and switches, as in Yomitan:
/// `profile_in_use` is the one in use. Profile 0's are the list's own; the others' are kept
/// beside it, by the dictionaries' ids ([Layout]).
pub struct DictionaryDb {
    folder: PathBuf,
    list: PathBuf,
    profile_in_use: Box<dyn Fn() -> i32 + Send + Sync>,
    raster_size: Box<dyn Fn(&[u8]) -> Option<(i32, i32)> + Send + Sync>,
    cached: RwLock<Option<Arc<Stored>>>,
    /// Held while the list is loaded or changed (Kotlin's synchronized(this))
    updating: Mutex<()>,
    /// The entries of a profile with a layout of its own, and what they're of: the list and the profile
    arranged: Mutex<Option<(Arc<Stored>, i32, Arc<Vec<Entry>>)>>,
    /// Whether files no dictionary has (left by an import that didn't finish) were deleted, as they are on first use
    tidied: AtomicBool,
    /// The dictionary files opened so far, by name; they stay open.
    files: RwLock<HashMap<String, Arc<DictionaryFile>>>,
    /// What's wrong with the files that can't be opened or were found damaged, by name ([DictionaryDb::problems])
    problems: RwLock<HashMap<String, DictionaryProblem>>,
    /// [DictionaryDb::summaries] and the list they're of
    summaries: Mutex<Option<(Arc<Vec<Entry>>, IndexMap<String, DictionarySummary>)>>,
    /// Each dictionary's tab by its language, by file: it doesn't change
    language_tab_cache: Mutex<HashMap<String, String>>,
    /// Each dictionary's kind as detected, by file: it doesn't change
    kind_cache: Mutex<HashMap<String, DictionaryKind>>,
    /// Held while a dictionary file is made for suffix search after its import, so it isn't exported meanwhile
    writing: Mutex<()>,
}

/// Why a dictionary is left out of lookups, wholly or in part: its file can't be opened (gone, cut
/// short, not a dictionary file), or a lookup found it damaged where it read it. Each says the file's error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictionaryProblem {
    Unopenable(String),
    Damaged(String),
}

impl DictionaryProblem {
    /// "unopenable" or "damaged"
    pub fn kind(&self) -> &'static str {
        match self {
            DictionaryProblem::Unopenable(_) => "unopenable",
            DictionaryProblem::Damaged(_) => "damaged",
        }
    }

    /// The file's error
    pub fn reason(&self) -> &str {
        match self {
            DictionaryProblem::Unopenable(reason) | DictionaryProblem::Damaged(reason) => reason,
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl DictionaryDb {
    pub fn new(
        folder: impl Into<PathBuf>,
        list: impl Into<PathBuf>,
        profile_in_use: impl Fn() -> i32 + Send + Sync + 'static,
        raster_size: impl Fn(&[u8]) -> Option<(i32, i32)> + Send + Sync + 'static,
    ) -> Self {
        DictionaryDb {
            folder: folder.into(),
            list: list.into(),
            profile_in_use: Box::new(profile_in_use),
            raster_size: Box::new(raster_size),
            cached: RwLock::new(None),
            updating: Mutex::new(()),
            arranged: Mutex::new(None),
            tidied: AtomicBool::new(false),
            files: RwLock::new(HashMap::new()),
            problems: RwLock::new(HashMap::new()),
            summaries: Mutex::new(None),
            language_tab_cache: Mutex::new(HashMap::new()),
            kind_cache: Mutex::new(HashMap::new()),
            writing: Mutex::new(()),
        }
    }

    // ---- The list ------------------------------------------------------------------------------

    fn stored(&self) -> Arc<Stored> {
        if let Some(s) = self.cached.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return s.clone();
        }
        let _held = lock(&self.updating);
        self.stored_held()
    }

    /// [DictionaryDb::stored] with `updating` held
    fn stored_held(&self) -> Arc<Stored> {
        let mut cached = self.cached.write().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = cached.as_ref() {
            return s.clone();
        }
        let loaded = Arc::new(self.load());
        *cached = Some(loaded.clone());
        loaded
    }

    /// The dictionaries in the order of profile `id` (the one in use), with its switches
    fn entries_of(&self, id: i32) -> Arc<Vec<Entry>> {
        let stored = self.stored();
        let Some(layout) = stored.layouts.get(&id) else { return stored.entries.clone() };
        let mut arranged = lock(&self.arranged);
        if let Some((of, profile, entries)) = arranged.as_ref()
            && Arc::ptr_eq(of, &stored)
            && *profile == id
        {
            return entries.clone();
        }
        let entries = Arc::new(arrange(&stored.entries, layout));
        *arranged = Some((stored.clone(), id, entries.clone()));
        entries
    }

    fn entries(&self) -> Arc<Vec<Entry>> {
        self.entries_of((self.profile_in_use)())
    }

    fn load(&self) -> Stored {
        let stored = if self.list.is_file() {
            match fs::read_to_string(&self.list).map_err(|e| e.to_string()).and_then(|text| parse_list(&text)) {
                Ok(stored) => stored,
                Err(e) => {
                    return Stored {
                        broken: Some(e),
                        ..Default::default()
                    };
                }
            }
        } else {
            Stored::default()
        };
        if !self.tidied.swap(true, Ordering::SeqCst) {
            // A dictionary's file, its suffix search keys ("x.hd.rev") and its kanji's keys
            // ("x.hd.kanji"); not what imports leave behind ("x.hd.importing", files they sort in).
            let known: HashSet<String> = stored.entries.iter().flat_map(|e| [e.file.clone(), format!("{}.rev", e.file), format!("{}.kanji", e.file)]).collect();
            if let Ok(dir) = fs::read_dir(&self.folder) {
                for f in dir.flatten() {
                    if !known.contains(f.file_name().to_string_lossy().as_ref()) {
                        let path = f.path();
                        let _ = if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
                    }
                }
            }
        }
        stored
    }

    /// Changes the list with `change`, which gets the dictionaries in profile 0's order to put
    /// them as they're to be, and `layouts` the other profiles' layouts; then writes it.
    fn update(&self, layouts: impl FnOnce(&mut BTreeMap<i32, Layout>), change: impl FnOnce(&mut Vec<Entry>) -> Result<()>) -> Result<()> {
        self.stored();
        let _held = lock(&self.updating);
        self.update_held(layouts, change)
    }

    fn update_held(&self, layouts: impl FnOnce(&mut BTreeMap<i32, Layout>), change: impl FnOnce(&mut Vec<Entry>) -> Result<()>) -> Result<()> {
        let stored = self.stored_held();
        if let Some(e) = &stored.broken {
            return Err(Error::List(e.clone()));
        }
        let mut entries: Vec<Entry> = stored.entries.as_ref().clone();
        change(&mut entries)?;
        for (i, e) in entries.iter_mut().enumerate() {
            e.position = i + 1;
        }
        let ids: HashSet<i64> = entries.iter().map(|e| e.info.id).collect();
        // Those of dictionaries that are gone are left out, as ids are used again.
        let mut changed = stored.layouts.clone();
        layouts(&mut changed);
        for layout in changed.values_mut() {
            layout.order.retain(|id| ids.contains(id));
            layout.off.retain(|id| ids.contains(id));
        }
        let next = Stored {
            entries: Arc::new(entries),
            layouts: changed,
            broken: None,
        };
        save(&self.list, &next)?;
        *self.cached.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(next));
        Ok(())
    }

    /// Changes the order and switches of profile `id` (the one in use) with `change`, which gets the
    /// dictionaries in its order with its switches to put them as they're to be.
    fn rearrange(&self, id: i32, change: impl FnOnce(&mut Vec<Entry>)) -> Result<()> {
        self.stored();
        let _held = lock(&self.updating);
        // Profile 0's order and switches are the list's own.
        if id == 0 {
            return self.update_held(
                |_| {},
                |entries| {
                    change(entries);
                    Ok(())
                },
            );
        }
        let mut entries: Vec<Entry> = self.entries_of(id).as_ref().clone();
        change(&mut entries);
        let layout = layout(&entries);
        self.update_held(
            |layouts| {
                layouts.insert(id, layout);
            },
            |_| Ok(()),
        )
    }

    /// Gives profile `to` the order and switches of profile `from` (a new profile copied from it).
    pub fn copy_profile(&self, from: i32, to: i32) -> Result<()> {
        if to == 0 {
            return Ok(());
        }
        self.stored();
        let _held = lock(&self.updating);
        let stored = self.stored_held();
        let source = match stored.layouts.get(&from) {
            Some(l) => arrange(&stored.entries, l),
            None => stored.entries.as_ref().clone(),
        };
        let layout = layout(&source);
        self.update_held(
            |layouts| {
                layouts.insert(to, layout);
            },
            |_| Ok(()),
        )
    }

    /// Forgets profile `id`'s order and switches (it was removed). Profile 0's are the list's own and stay.
    pub fn remove_profile(&self, id: i32) -> Result<()> {
        self.update(
            |layouts| {
                layouts.remove(&id);
            },
            |_| Ok(()),
        )
    }

    /// `change`d entry `id`, if it's there
    fn update_entry(&self, id: i64, change: impl FnOnce(&mut Entry)) -> Result<()> {
        self.update(
            |_| {},
            |entries| {
                if let Some(e) = entries.iter_mut().find(|e| e.info.id == id) {
                    change(e);
                }
                Ok(())
            },
        )
    }

    /// The dictionaries in the order of `profile`, with its switches
    pub fn dictionaries_of(&self, profile: i32) -> Vec<DictionaryInfo> {
        self.entries_of(profile).iter().map(|e| e.info.clone()).collect()
    }

    /// The dictionaries in the order of the profile in use, with its switches
    pub fn dictionaries(&self) -> Vec<DictionaryInfo> {
        self.entries().iter().map(|e| e.info.clone()).collect()
    }

    pub fn has_dictionaries(&self) -> bool {
        !self.entries().is_empty()
    }

    /// The dictionaries lookups use, in their order: those turned on.
    pub fn enabled_dictionaries(&self) -> Vec<DictionaryInfo> {
        self.entries().iter().filter(|e| e.info.enabled).map(|e| e.info.clone()).collect()
    }

    /// Each dictionary's styles.css by title, for showing its definitions as Yomitan does.
    pub fn styles(&self) -> IndexMap<String, String> {
        self.entries().iter().filter_map(|e| e.styles.as_ref().map(|s| (e.info.title.clone(), s.to_string()))).collect()
    }

    /// What dictionary `id`'s file says about it, with the counts Yomitan's details show; None if it's gone.
    pub fn facts(&self, id: i64) -> Option<DictionaryFacts> {
        let entries = self.entries();
        let entry = entries.iter().find(|e| e.info.id == id)?;
        self.file(entry).map(|f| f.facts())
    }

    /// Dictionary `id`'s index.json as stored (with its update links), if it was stored.
    pub fn summary(&self, id: i64) -> Option<String> {
        self.entries().iter().find(|e| e.info.id == id).and_then(|e| e.summary.as_deref().map(str::to_string))
    }

    /// What each dictionary's tag in the results says about it, by title; read from their index.json once per change to the list
    pub fn summaries(&self) -> IndexMap<String, DictionarySummary> {
        let entries = self.entries();
        let mut cache = lock(&self.summaries);
        if let Some((of, map)) = cache.as_ref()
            && Arc::ptr_eq(of, &entries)
        {
            return map.clone();
        }
        let map: IndexMap<String, DictionarySummary> = entries
            .iter()
            .map(|e| {
                let index = e.summary.as_deref().and_then(|s| serde_json::from_str::<Json>(s).ok());
                let text = |key: &str| index.as_ref().and_then(|i| i.as_object()).map(|o| org_json::text(o.get(key))).unwrap_or_default();
                let summary = DictionarySummary {
                    title: e.info.title.clone(),
                    revision: e.info.revision.clone(),
                    author: text("author"),
                    description: text("description"),
                    url: text("url"),
                    terms: e.info.terms,
                    kanji: e.info.kanji,
                    frequencies: e.info.frequencies,
                };
                (e.info.title.clone(), summary)
            })
            .collect();
        *cache = Some((entries, map.clone()));
        map
    }

    /// Turns dictionary `id` on or off, as Yomitan's switch per dictionary: one that's off stays
    /// installed but is left out of lookups, frequency sorting and Anki's per-dictionary markers.
    pub fn set_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        self.rearrange((self.profile_in_use)(), |entries| {
            if let Some(e) = entries.iter_mut().find(|e| e.info.id == id) {
                e.info.enabled = enabled;
            }
        })
    }

    /// Moves dictionary `id` up (`by` < 0) or down in the order, which is their priority as in
    /// Yomitan: results show the definitions and frequencies of dictionaries higher up first.
    pub fn move_by(&self, id: i64, by: i32) -> Result<()> {
        match self.dictionaries().iter().position(|d| d.id == id) {
            Some(from) => self.move_to(id, from as i32 + by),
            None => Ok(()),
        }
    }

    /// Moves dictionary `id` to place `to` in the order (0 the first), as Yomitan's "Move to…"; one past either end goes to it.
    pub fn move_to(&self, id: i64, to: i32) -> Result<()> {
        let mut order: Vec<i64> = self.dictionaries().iter().map(|d| d.id).collect();
        let Some(from) = order.iter().position(|&i| i == id) else { return Ok(()) };
        let place = to.clamp(0, order.len() as i32 - 1) as usize;
        if place == from {
            return Ok(());
        }
        let moved = order.remove(from);
        order.insert(place, moved);
        self.set_order(&order)
    }

    /// Puts the dictionaries in `order` (their ids); any it leaves out go after them.
    fn set_order(&self, order: &[i64]) -> Result<()> {
        self.rearrange((self.profile_in_use)(), |entries| {
            entries.sort_by_key(|e| order.iter().position(|&i| i == e.info.id).unwrap_or(order.len()));
        })
    }

    /// Puts the dictionaries `states` names first, in its order and switched on or off as it
    /// says; the others keep their order after them, in `profile`'s order. Returns the titles
    /// that aren't installed.
    pub fn apply_order(&self, states: &[DictionaryState], profile: i32) -> Result<Vec<String>> {
        let installed = self.dictionaries_of(profile);
        let by_title: HashMap<&str, &DictionaryInfo> = installed.iter().map(|d| (d.title.as_str(), d)).collect();
        let listed: Vec<(&DictionaryInfo, bool)> = states.iter().filter_map(|s| by_title.get(s.title.as_str()).map(|&d| (d, s.enabled))).collect();
        let mut order: Vec<i64> = Vec::new();
        for (d, _) in &listed {
            if !order.contains(&d.id) {
                order.push(d.id);
            }
        }
        for d in &installed {
            if !listed.iter().any(|(l, _)| l.id == d.id) {
                order.push(d.id);
            }
        }
        // Kotlin's associate: the last state for a dictionary
        let mut switches: HashMap<i64, bool> = HashMap::new();
        for (d, enabled) in &listed {
            switches.insert(d.id, *enabled);
        }
        self.rearrange(profile, |entries| {
            entries.sort_by_key(|e| order.iter().position(|&i| i == e.info.id).map_or(-1, |p| p as i64));
            for e in entries.iter_mut() {
                if let Some(&enabled) = switches.get(&e.info.id) {
                    e.info.enabled = enabled;
                }
            }
        })?;
        Ok(states.iter().filter(|s| !by_title.contains_key(s.title.as_str())).map(|s| s.title.clone()).collect())
    }

    /// Adds the dictionary in file `name` (in the folder) to the end of the list, with what the file
    /// says about it: last in every profile's order, and on or off in all of them.
    fn register(&self, facts: &DictionaryFacts, name: &str, enabled: bool) -> Result<DictionaryInfo> {
        let id = self.stored().entries.iter().map(|e| e.info.id).max().unwrap_or(0) + 1;
        self.update(
            |layouts| {
                if !enabled {
                    for layout in layouts.values_mut() {
                        layout.off.insert(id);
                    }
                }
            },
            |entries| {
                if entries.iter().any(|e| e.info.title == facts.title) {
                    return Err(Error::Invalid(format!("\"{}\" is already imported", facts.title)));
                }
                let info = DictionaryInfo {
                    id,
                    title: facts.title.clone(),
                    revision: facts.revision.clone(),
                    terms: facts.terms,
                    meta: facts.meta,
                    kanji: facts.kanji,
                    frequencies: facts.frequencies,
                    frequency_mode: facts.frequency_mode.clone(),
                    enabled,
                    images: facts.images,
                    forms: facts.forms,
                };
                let position = entries.len() + 1;
                entries.push(Entry {
                    info,
                    position,
                    file: name.to_string(),
                    styles: facts.styles.as_deref().map(Arc::from),
                    summary: facts.index.as_deref().map(Arc::from),
                });
                Ok(())
            },
        )?;
        Ok(self.dictionaries().into_iter().find(|d| d.id == id).expect("just registered"))
    }

    /// A name for a new dictionary file; while it's written, it has ".importing" after it.
    fn new_file(&self) -> Result<String> {
        fs::create_dir_all(&self.folder)?;
        Ok(format!("{}.hd", random_uuid()))
    }

    fn writing_path(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.importing"))
    }

    fn finish_writing(&self, name: &str) -> Result<()> {
        fs::rename(self.writing_path(name), self.folder.join(name)).map_err(|e| Error::Io(io::Error::new(e.kind(), format!("Couldn't move {name} into place"))))
    }

    // ---- Lookups -----------------------------------------------------------------------------

    /// Dictionary `entry`'s file, opened on first use; None if it can't be (the reason kept for [DictionaryDb::problems])
    fn file(&self, entry: &Entry) -> Option<Arc<DictionaryFile>> {
        if let Some(f) = self.files.read().unwrap_or_else(|e| e.into_inner()).get(&entry.file) {
            return Some(f.clone());
        }
        let mut files = self.files.write().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = files.get(&entry.file) {
            return Some(f.clone());
        }
        let mut problems = self.problems.write().unwrap_or_else(|e| e.into_inner());
        match DictionaryFile::open(self.folder.join(&entry.file)) {
            Ok(file) => {
                let file = Arc::new(file);
                files.insert(entry.file.clone(), file.clone());
                problems.remove(&entry.file);
                Some(file)
            }
            Err(e) => {
                problems.insert(entry.file.clone(), DictionaryProblem::Unopenable(e.to_string()));
                None
            }
        }
    }

    /// Keeps that a lookup found dictionary `entry`'s file damaged, unless the error is of another kind
    fn note_damage(&self, entry: &Entry, error: &dictionary_file::Error) {
        if matches!(error, dictionary_file::Error::Damaged(_) | dictionary_file::Error::BrokenBlock(_)) {
            let mut problems = self.problems.write().unwrap_or_else(|e| e.into_inner());
            problems.entry(entry.file.clone()).or_insert_with(|| DictionaryProblem::Damaged(error.to_string()));
        }
    }

    /// The dictionaries that can't be used, wholly or in part, by id in the list's order, and
    /// why: each file is opened if it wasn't yet (an import that was cut short, a file deleted or
    /// changed outside Hiroi), and those lookups found damaged are kept until the dictionary is
    /// deleted or replaced. Lookups leave out a file that can't be opened, and the parts of a
    /// damaged one that don't read.
    pub fn problems(&self) -> Vec<(i64, DictionaryProblem)> {
        let entries = self.entries();
        for entry in entries.iter() {
            let _ = self.file(entry);
        }
        let problems = self.problems.read().unwrap_or_else(|e| e.into_inner());
        entries.iter().filter_map(|e| problems.get(&e.file).map(|p| (e.info.id, p.clone()))).collect()
    }

    /// The dictionaries lookups search: those turned on
    fn searchable(&self) -> Vec<Entry> {
        self.entries().iter().filter(|e| e.info.enabled).cloned().collect()
    }

    /// The term dictionaries lookups search: those turned on, and of them only `scope`'s titles if there is one
    fn term_dictionaries(&self, scope: Option<&HashSet<String>>) -> Vec<Entry> {
        self.entries()
            .iter()
            .filter(|e| e.info.enabled && e.info.terms > 0 && scope.is_none_or(|s| s.contains(&e.info.title)))
            .cloned()
            .collect()
    }

    fn by_title(&self, title: &str) -> Option<Entry> {
        self.entries().iter().find(|e| e.info.title == title).cloned()
    }

    /// Runs `query` on each of `entries` and gives their rows in the dictionaries' order. A
    /// dictionary whose file can't be opened, or is damaged where the query reads it, gives none.
    /// One after the other: with the files' filters, a dictionary without the forms looked up
    /// takes microseconds.
    fn each<T>(&self, entries: &[Entry], mut query: impl FnMut(&Entry, &DictionaryFile) -> dictionary_file::Result<Vec<T>>) -> Vec<T> {
        let mut out = Vec::new();
        for entry in entries {
            if let Some(f) = self.file(entry) {
                match query(entry, &f) {
                    Ok(rows) => out.extend(rows),
                    Err(e) => self.note_damage(entry, &e),
                }
            }
        }
        out
    }

    fn find_terms_in(&self, forms: &[&str], entries: &[Entry]) -> Vec<TermEntry> {
        if forms.is_empty() {
            return Vec::new();
        }
        self.each(entries, |e, f| f.find_terms(forms.iter().copied(), &e.info.title, e.position as i32))
    }

    fn unnumbered_in(&self, entries: &[Entry]) -> HashSet<String> {
        self.each(entries, |e, f| Ok(if f.numbered() { Vec::new() } else { vec![e.info.title.clone()] })).into_iter().collect()
    }

    fn find_terms_by_affix_in(&self, affix: &str, suffix: bool, limit: usize, entries: &[Entry]) -> Vec<TermEntry> {
        if affix.is_empty() {
            return Vec::new();
        }
        if suffix {
            self.build_reverse_keys(entries);
        }
        let found = self.each(entries, |e, f| f.find_terms_by_affix(affix, suffix, limit, &e.info.title, e.position as i32));
        shortest(found, limit)
    }

    /// Suffix search's keys, made on its first use, in each dictionary of `entries`
    fn build_reverse_keys(&self, entries: &[Entry]) {
        let _writing = lock(&self.writing);
        for entry in entries {
            if let Some(f) = self.file(entry) {
                let _ = f.build_reverse_keys();
            }
        }
    }

    /// Which keys each kanji is in, for a search for `text` in each dictionary of `entries` that's
    /// `searched`, made on the first one; not while one's imported, as it'd wait for that: every key
    /// is looked at then.
    fn build_kanji_keys(&self, text: &str, searched: &dyn Fn(&str) -> bool, entries: &[Entry]) {
        if !text.chars().any(japanese::is_kanji) {
            return;
        }
        let missing: Vec<Arc<DictionaryFile>> =
            entries.iter().filter(|e| searched(&e.info.title)).filter_map(|e| self.file(e)).filter(|f| !f.has_kanji_keys()).collect();
        if missing.is_empty() {
            return;
        }
        let _writing = match self.writing.try_lock() {
            Ok(held) => held,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        for f in missing {
            let _ = f.build_kanji_keys();
        }
    }

    fn find_terms_matching_in(&self, wildcard: &Wildcard, limit: usize, entries: &[Entry]) -> Vec<TermEntry> {
        if wildcard.literal().is_empty() {
            return Vec::new();
        }
        if Self::needs_suffix_keys(wildcard) {
            self.build_reverse_keys(entries);
        } else if wildcard.prefix().is_empty() {
            self.build_kanji_keys(wildcard.literal(), &|_| true, entries);
        }
        let found = self.each(entries, |e, f| f.find_terms_matching(wildcard, limit, &e.info.title, e.position as i32));
        shortest(found, limit)
    }

    /// Whether `wildcard` is searched by suffix search's keys
    pub fn needs_suffix_keys(wildcard: &Wildcard) -> bool {
        wildcard.prefix().is_empty() && !wildcard.suffix().is_empty()
    }

    fn find_keys_in(&self, affix: &str, suffix: bool, limit: usize, accepts: &dyn Fn(&str) -> bool, entries: &[Entry]) -> Vec<String> {
        if affix.is_empty() {
            return Vec::new();
        }
        let keys = self.each(entries, |_, f| f.find_keys(affix, suffix, limit, accepts));
        let distinct: IndexSet<String> = keys.into_iter().collect();
        distinct.into_iter().collect()
    }

    fn find_keys_with_in(&self, text: &str, searched: &dyn Fn(&str) -> bool, entries: &[Entry]) -> Vec<String> {
        if text.is_empty() {
            return Vec::new();
        }
        self.build_kanji_keys(text, searched, entries);
        let keys = self.each(entries, |e, f| if searched(&e.info.title) { f.find_keys_with(text) } else { Ok(Vec::new()) });
        let distinct: IndexSet<String> = keys.into_iter().collect();
        distinct.into_iter().collect()
    }

    fn find_terms_by_meaning_in(&self, query: &str, limit: usize, entries: &[Entry]) -> Vec<(TermEntry, i32)> {
        let words = meanings::words(query);
        if words.is_empty() {
            return Vec::new();
        }
        let mut found = self.each(entries, |e, f| f.find_terms_by_meaning(&words, true, limit, &e.info.title, e.position as i32));
        found.sort_by_key(|(_, fit)| *fit);
        found.truncate(limit);
        found
    }

    fn meaning_word_counts_in(&self, words: &[&str], entries: &[Entry]) -> IndexMap<String, i32> {
        let mut out: IndexMap<String, i32> = IndexMap::new();
        let counts = self.each(entries, |_, f| {
            if f.has_meanings() { words.iter().map(|w| Ok((w.to_string(), f.meaning_word_count(w)?))).collect() } else { Ok(Vec::new()) }
        });
        for (word, count) in counts {
            if count > 0 {
                *out.entry(word).or_insert(0) += count;
            }
        }
        // In the order of Kotlin's HashMap, which the translator takes the first most common of
        let mut keys: Vec<String> = out.keys().cloned().collect();
        java_hash::order(&mut keys);
        keys.into_iter().map(|k| {
            let count = out[&k];
            (k, count)
        }).collect()
    }

    fn existing_forms_in(&self, forms: &[&str], entries: &[Entry]) -> HashSet<String> {
        self.each(entries, |_, f| forms.iter().filter_map(|form| f.has_form(form).map(|has| has.then(|| form.to_string())).transpose()).collect())
            .into_iter()
            .collect()
    }

    fn dictionaries_with_forms_all(&self) -> HashSet<String> {
        self.entries().iter().filter(|e| e.info.enabled && e.info.forms.unwrap_or(0) > 0).map(|e| e.info.title.clone()).collect()
    }

    /// The dictionaries as lookups see them with only the term dictionaries `titles` of those
    /// turned on searched (the search page's choice of dictionaries): the words and definitions
    /// are theirs, found up to each search's limit among them alone. The frequencies, pitch
    /// accents and kanji stay those of all the dictionaries turned on.
    pub fn scoped(&self, titles: HashSet<String>) -> Scoped<'_> {
        Scoped { db: self, titles }
    }

    /// Each term dictionary's tab by the language of its definitions ([result_tabs::for_language]), by title: those turned on, or all
    pub fn language_tabs(&self, enabled_only: bool) -> IndexMap<String, String> {
        let entries = self.entries();
        let mut cache = lock(&self.language_tab_cache);
        entries
            .iter()
            .filter(|e| (!enabled_only || e.info.enabled) && e.info.terms > 0)
            .map(|e| {
                let tab = cache
                    .entry(e.file.clone())
                    .or_insert_with(|| {
                        self.file(e)
                            .map_or_else(|| result_tabs::JAPANESE.to_string(), |f| result_tabs::for_language(f.target_language().as_deref(), f.has_meanings(), &e.info.title))
                    })
                    .clone();
                (e.info.title.clone(), tab)
            })
            .collect()
    }

    /// Each term dictionary's kind as detected ([DictionaryKind::detect]), by title: those turned on, or all
    pub fn detected_kinds(&self, enabled_only: bool) -> IndexMap<String, DictionaryKind> {
        let entries = self.entries();
        let mut cache = lock(&self.kind_cache);
        entries
            .iter()
            .filter(|e| (!enabled_only || e.info.enabled) && e.info.terms > 0)
            .map(|e| {
                let kind = *cache.entry(e.file.clone()).or_insert_with(|| {
                    self.file(e).map_or(DictionaryKind::Words, |f| DictionaryKind::detect(&e.info.title, &f.description(), f.name_share(NAME_SAMPLE)))
                });
                (e.info.title.clone(), kind)
            })
            .collect()
    }

    /// Whether dictionary `id` can be searched by meaning
    pub fn meaning_search_available_for(&self, id: i64) -> bool {
        self.entries().iter().find(|e| e.info.id == id).is_some_and(|e| e.info.terms > 0 && self.file(e).is_some_and(|f| f.has_meanings()))
    }

    /// Whether a dictionary turned on (of `scope`'s, if there is one) can be searched by meaning (English, German…)
    pub fn meaning_search_available(&self, scope: Option<&HashSet<String>>) -> bool {
        self.term_dictionaries(scope).iter().any(|e| self.file(e).is_some_and(|f| f.has_meanings()))
    }

    /// Whether suffix search is ready (in `scope`'s dictionaries, if there is one); if not, the first one takes a while on big dictionaries.
    pub fn suffix_search_ready(&self, scope: Option<&HashSet<String>>) -> bool {
        self.term_dictionaries(scope).iter().all(|e| self.file(e).is_some_and(|f| f.has_reverse_keys()))
    }

    /// Whether lower values mean more common words in frequency dictionary `title` (ranks), as
    /// Yomitan decides it: from the dictionary's frequencyMode, else by comparing its values for
    /// common and rare words. None if it can't tell.
    pub fn frequency_ascending(&self, title: &str) -> Option<bool> {
        let entry = self.by_title(title)?;
        match entry.info.frequency_mode.as_deref() {
            Some("rank-based") => return Some(true),
            Some("occurrence-based") => return Some(false),
            _ => {}
        }
        let f = self.file(&entry)?;
        let words = MORE_COMMON.iter().chain(&LESS_COMMON).copied();
        let mut values: IndexMap<String, Vec<i32>> = IndexMap::new();
        for meta in f.find_term_meta(words, title, 0).unwrap_or_default() {
            if let Some(value) = yomitan::frequency(&meta, None).and_then(|f| f.value) {
                values.entry(meta.expression.clone()).or_default().push(value);
            }
        }
        let mut result = 0;
        for common in MORE_COMMON.iter().filter_map(|w| values.get(*w)) {
            for rare in LESS_COMMON.iter().filter_map(|w| values.get(*w)) {
                let (cmax, cmin) = (*common.iter().max().unwrap(), *common.iter().min().unwrap());
                let (rmax, rmin) = (*rare.iter().max().unwrap(), *rare.iter().min().unwrap());
                result += (cmax - rmin).signum() + (cmin - rmax).signum();
            }
        }
        if result > 0 {
            Some(false)
        } else if result < 0 {
            Some(true)
        } else {
            None
        }
    }

    // ---- Importing -----------------------------------------------------------------------------

    /// Imports a Yomitan dictionary zip into a file of its own ([write]); `on_progress` gets how
    /// far it is. A failed import leaves nothing behind.
    pub fn import(&self, zip: &Path, on_progress: &mut dyn FnMut(Progress)) -> Result<DictionaryInfo> {
        let title = {
            let mut archive = ZipArchive::new(BufReader::new(File::open(zip)?))?;
            let index = match archive.by_name("index.json") {
                Ok(mut entry) => {
                    let mut text = String::new();
                    entry.read_to_string(&mut text)?;
                    text
                }
                Err(_) => return Err(Error::Invalid("Not a Yomitan dictionary (no index.json)".to_string())),
            };
            yomitan::parse_index(&index)?.title
        };
        if self.entries().iter().any(|e| e.info.title == title) {
            return Err(Error::Invalid(format!("\"{title}\" is already imported")));
        }
        // Once suffix search was used, imports make its keys too.
        let reverse_keys = self.searchable().iter().any(|e| self.file(e).is_some_and(|f| f.has_reverse_keys()));
        let name = self.new_file()?;
        let writing = self.writing_path(&name);
        let writing_rev = with_suffix(&writing, ".rev");
        let done = self.folder.join(&name);
        let done_rev = with_suffix(&done, ".rev");
        let result = (|| -> Result<DictionaryInfo> {
            let facts = write(zip, &writing, reverse_keys, &*self.raster_size, on_progress)?;
            if reverse_keys {
                let _ = fs::rename(&writing_rev, &done_rev);
            }
            self.finish_writing(&name)?;
            self.register(&facts, &name, true)
        })();
        if result.is_err() {
            for f in [&writing, &done, &writing_rev, &done_rev] {
                let _ = fs::remove_file(f);
            }
        }
        result
    }

    /// Replaces dictionary `old_id` with the one in `zip` (its update): the new one takes the old
    /// one's place in the order and its on/off switch, and the old one goes once the new one is
    /// imported. Its title may differ (Jitendex and JMdict have their date in it), and may be the
    /// same: the old one is renamed meanwhile, and gets its title back if the import fails.
    pub fn replace(&self, old_id: i64, zip: &Path, on_progress: &mut dyn FnMut(Progress)) -> Result<DictionaryInfo> {
        let old = self
            .stored()
            .entries
            .iter()
            .find(|e| e.info.id == old_id)
            .cloned()
            .ok_or_else(|| Error::Invalid("The dictionary to update is gone".to_string()))?;
        let title = old.info.title.clone();
        let rename = |to: String| self.update_entry(old_id, |e| e.info.title = to);
        rename(format!("{title} (updating)"))?;
        let info = match self.import(zip, on_progress) {
            Ok(info) => info,
            Err(e) => {
                let _ = rename(title);
                return Err(e);
            }
        };
        // In each profile, where the old one was and on or off as it was
        self.update(
            |layouts| {
                for l in layouts.values_mut() {
                    l.order.retain(|&id| id != info.id);
                    if let Some(at) = l.order.iter().position(|&id| id == old_id) {
                        l.order.insert(at, info.id);
                    }
                    if l.off.contains(&old_id) {
                        l.off.insert(info.id);
                    } else {
                        l.off.shift_remove(&info.id);
                    }
                }
            },
            |entries| {
                let at = entries.iter().position(|e| e.info.id == info.id).expect("the new one");
                let mut new = entries.remove(at);
                new.info.enabled = old.info.enabled;
                new.position = 0;
                let place = entries.iter().position(|e| e.info.id == old_id).unwrap_or(0);
                entries.insert(place, new);
                Ok(())
            },
        )?;
        self.delete(old_id)?;
        Ok(self.dictionaries().into_iter().find(|d| d.id == info.id).expect("the new one"))
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let name = self.stored().entries.iter().find(|e| e.info.id == id).map(|e| e.file.clone());
        self.update(
            |_| {},
            |entries| {
                entries.retain(|e| e.info.id != id);
                Ok(())
            },
        )?;
        if let Some(name) = name {
            if let Some(f) = self.files.write().unwrap_or_else(|e| e.into_inner()).remove(&name) {
                f.close();
            }
            self.problems.write().unwrap_or_else(|e| e.into_inner()).remove(&name);
            let path = self.folder.join(&name);
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(with_suffix(&path, ".rev"));
            let _ = fs::remove_file(with_suffix(&path, ".kanji"));
        }
        Ok(())
    }

    // ---- Collections ---------------------------------------------------------------------------

    /// Writes every dictionary, in their order and with their switches, as a `HiroiCollection`:
    /// their files as [DictionaryFile::write_portable] writes them, zipped. `on_progress` gets the MB
    /// written and the total. Returns how many dictionaries it wrote.
    pub fn export_collection(&self, out: impl Write, on_progress: &mut dyn FnMut(u64, u64)) -> Result<usize> {
        let _writing = lock(&self.writing);
        let list = self.entries();
        let items: Vec<hiroi_collection::Item> = list
            .iter()
            .enumerate()
            .map(|(i, e)| hiroi_collection::Item::new(e.info.title.clone(), hiroi_collection::path(i + 1), e.info.enabled))
            .collect();
        let files: Vec<Arc<DictionaryFile>> = list
            .iter()
            .map(|e| self.file(e).ok_or_else(|| Error::Invalid(format!("{} can't be read", e.info.title))))
            .collect::<Result<_>>()?;
        let total: u64 = files.iter().map(|f| f.portable_size()).sum();
        let mut zip = ZipWriter::new(BufWriter::with_capacity(BUFFER, out));
        // Glossaries and images are deflated already; the fastest level does the rest nearly as well as the best.
        zip.start_file(hiroi_collection::MANIFEST, zip_archive::FileOptions::deflated(1))?;
        zip.write_all(hiroi_collection::manifest(&items).as_bytes())?;
        let mut written = 0u64;
        for (file, item) in files.iter().zip(&items) {
            // Streamed, its sizes after it (zip64's: a dictionary may pass 4 GB)
            zip.start_stream(item.path.as_str(), 1, true)?;
            let mut counting = Counting {
                inner: &mut zip,
                written: &mut written,
                total,
                on_progress: &mut *on_progress,
            };
            file.write_portable(&mut counting)?;
        }
        zip.finish()?.flush()?;
        Ok(list.len())
    }

    /// Adds the dictionaries of a `HiroiCollection` after the ones here, with their switches;
    /// those already here (by title) are left as they are. `on_progress` gets the bytes of `input`
    /// read so far. A failed import leaves nothing behind.
    pub fn import_collection(&self, input: impl Read, on_progress: &mut dyn FnMut(u64)) -> Result<CollectionImport> {
        let mut titles: HashSet<String> = self.entries().iter().map(|e| e.info.title.clone()).collect();
        let mut added: Vec<DictionaryInfo> = Vec::new();
        let mut skipped: Vec<String> = Vec::new();
        let result = (|| -> Result<()> {
            let mut read = 0u64;
            // Read as Java's ZipInputStream reads it: the entries' sizes come after them
            let mut zip = ZipStream::new(io::BufReader::with_capacity(
                BUFFER,
                CountingReader {
                    inner: input,
                    read: &mut read,
                    on_progress: &mut *on_progress,
                },
            ));
            let mut items: Option<HashMap<String, hiroi_collection::Item>> = None;
            while let Some(name) = zip.next_entry()? {
                if name == hiroi_collection::MANIFEST {
                    let mut text = String::new();
                    zip.read_to_string(&mut text)?;
                    items = Some(hiroi_collection::items(&text)?.into_iter().map(|i| (i.path.clone(), i)).collect());
                    continue;
                }
                if name.ends_with('/') || !name.ends_with(hiroi_collection::EXTENSION) {
                    continue;
                }
                let listed = items.as_ref().ok_or_else(|| Error::Invalid("Not a Hiroi dictionary collection".to_string()))?;
                let file_name = self.new_file()?;
                let portable = self.folder.join(format!("{file_name}.portable"));
                let writing = self.writing_path(&file_name);
                let step = (|| -> Result<()> {
                    {
                        let mut out = BufWriter::with_capacity(BUFFER, File::create(&portable)?);
                        io::copy(&mut zip, &mut out)?;
                        out.flush()?;
                    }
                    // The keys again, which the collection leaves out
                    dictionary_file::restore(&portable, &writing)?;
                    let _ = fs::remove_file(&portable);
                    let facts = DictionaryFile::open(&writing)?.facts();
                    if titles.contains(&facts.title) {
                        skipped.push(facts.title.clone());
                        let _ = fs::remove_file(&writing);
                    } else {
                        self.finish_writing(&file_name)?;
                        let enabled = listed.get(&name).is_none_or(|i| i.enabled);
                        added.push(self.register(&facts, &file_name, enabled)?);
                        titles.insert(facts.title);
                    }
                    Ok(())
                })();
                if let Err(e) = step {
                    let _ = fs::remove_file(&portable);
                    let _ = fs::remove_file(&writing);
                    return Err(e);
                }
            }
            if items.is_none() {
                return Err(Error::Invalid("Not a Hiroi dictionary collection".to_string()));
            }
            Ok(())
        })();
        if let Err(e) = result {
            for info in &added {
                let _ = self.delete(info.id);
            }
            return Err(e);
        }
        Ok(CollectionImport {
            added: added.into_iter().map(|i| i.title).collect(),
            skipped,
        })
    }
}

/// `found` (each entry with how long its shortest key is) the shortest first, `limit` of them, then by their expressions' length
fn shortest(mut found: Vec<(TermEntry, i32)>, limit: usize) -> Vec<TermEntry> {
    found.sort_by_key(|(_, length)| *length);
    found.truncate(limit);
    let mut out: Vec<TermEntry> = found.into_iter().map(|(e, _)| e).collect();
    out.sort_by_key(|e| utf16_len(&e.expression));
    out
}

fn arrange(entries: &[Entry], layout: &Layout) -> Vec<Entry> {
    let place: HashMap<i64, usize> = layout.order.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by_key(|e| place.get(&e.info.id).copied().unwrap_or(layout.order.len() + e.position));
    sorted
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            let mut e = e.clone();
            e.info.enabled = !layout.off.contains(&e.info.id);
            e.position = i + 1;
            e
        })
        .collect()
}

fn layout(entries: &[Entry]) -> Layout {
    Layout {
        order: entries.iter().map(|e| e.info.id).collect(),
        off: entries.iter().filter(|e| !e.info.enabled).map(|e| e.info.id).collect(),
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(suffix);
    PathBuf::from(p)
}

/// A random version 4 UUID's text, as Java's `UUID.randomUUID()` names files
fn random_uuid() -> String {
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (random(), random());
    let b = (b & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000;
    let a = (a & 0xffff_ffff_ffff_0fff) | 0x0000_0000_0000_4000;
    format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xffff, a & 0xffff, b >> 48, b & 0xffff_ffff_ffff)
}

/// Writes what `write_portable` writes on, counting it in MB
struct Counting<'a, W: Write> {
    inner: &'a mut W,
    written: &'a mut u64,
    total: u64,
    on_progress: &'a mut dyn FnMut(u64, u64),
}

impl<W: Write> Write for Counting<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        *self.written += n as u64;
        (self.on_progress)(*self.written >> 20, self.total >> 20);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct CountingReader<'a, R: Read> {
    inner: R,
    read: &'a mut u64,
    on_progress: &'a mut dyn FnMut(u64),
}

impl<R: Read> Read for CountingReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            *self.read += n as u64;
            (self.on_progress)(*self.read);
        }
        Ok(n)
    }
}

// ---- The list's file ----------------------------------------------------------------------------

/// Writes `stored` as the list at `list`: to a file beside it first, which then takes its
/// place, so the list is either as it was or as it's to be.
fn save(list: &Path, stored: &Stored) -> Result<()> {
    let temporary = with_suffix(list, ".new");
    {
        let mut out = File::create(&temporary)?;
        out.write_all(list_json(stored).as_bytes())?;
        out.sync_all()?;
    }
    fs::rename(&temporary, list).map_err(|e| Error::Io(io::Error::new(e.kind(), "Couldn't write the dictionary list")))
}

/// The list as DictionaryDb keeps it: the dictionaries in their order, and the profiles' layouts
/// (indented by one space, as Kotlin's org.json `toString(1)`)
fn list_json(stored: &Stored) -> String {
    let mut profiles = Map::new();
    for (id, layout) in &stored.layouts {
        let mut off: Vec<i64> = layout.off.iter().copied().collect();
        off.sort();
        profiles.insert(id.to_string(), json!({"order": layout.order, "off": off}));
    }
    let dictionaries: Vec<Json> = stored
        .entries
        .iter()
        .map(|e| {
            let info = &e.info;
            json!({
                "id": info.id,
                "title": info.title,
                "revision": info.revision,
                "file": e.file,
                "enabled": info.enabled,
                "terms": info.terms,
                "meta": info.meta,
                "kanji": info.kanji,
                "frequencies": info.frequencies,
                "frequencyMode": info.frequency_mode,
                "images": info.images,
                "forms": info.forms,
                "styles": e.styles.as_deref(),
                "index": e.summary.as_deref(),
            })
        })
        .collect();
    let mut list = Map::new();
    list.insert("version".into(), json!(1));
    list.insert("profiles".into(), Json::Object(profiles));
    list.insert("dictionaries".into(), Json::Array(dictionaries));
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(&Json::Object(list), &mut serializer).expect("JSON in memory");
    String::from_utf8(out).expect("JSON is UTF-8")
}

/// org.json's `getLong`/`optInt` and the like: numbers (cut to whole) and number strings
fn number(v: Option<&Json>) -> Option<i64> {
    match v? {
        Json::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|d| d as i64)),
        Json::String(s) => s.trim().parse::<i64>().ok().or_else(|| s.trim().parse::<f64>().ok().map(|d| d as i64)),
        _ => None,
    }
}

fn parse_list(json: &str) -> std::result::Result<Stored, String> {
    let list: Json = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let list = list.as_object().ok_or("not a JSON object")?;
    let array = list.get("dictionaries").and_then(Json::as_array).ok_or("no dictionaries")?;
    let mut entries = Vec::with_capacity(array.len());
    for (i, o) in array.iter().enumerate() {
        let o = o.as_object().ok_or("a dictionary isn't an object")?;
        let string = |key: &str| match o.get(key) {
            None | Some(Json::Null) => None,
            Some(Json::String(s)) => Some(s.clone()),
            Some(other) => Some(other.to_string()),
        };
        let int = |key: &str| number(o.get(key)).unwrap_or(0) as i32;
        let required = |key: &str| string(key).ok_or_else(|| format!("no {key}"));
        let info = DictionaryInfo {
            id: number(o.get("id")).ok_or("no id")?,
            title: required("title")?,
            revision: string("revision").unwrap_or_default(),
            terms: int("terms"),
            meta: int("meta"),
            kanji: int("kanji"),
            frequencies: int("frequencies"),
            frequency_mode: string("frequencyMode"),
            enabled: match o.get("enabled") {
                Some(Json::Bool(b)) => *b,
                Some(Json::String(s)) if s.eq_ignore_ascii_case("false") => false,
                _ => true,
            },
            images: int("images"),
            forms: number(o.get("forms")).map(|n| n as i32),
        };
        entries.push(Entry {
            info,
            position: i + 1,
            file: required("file")?,
            styles: string("styles").map(Arc::from),
            summary: string("index").map(Arc::from),
        });
    }
    let mut layouts = BTreeMap::new();
    if let Some(Json::Object(profiles)) = list.get("profiles") {
        for (key, o) in profiles {
            let id: i32 = key.parse().map_err(|_| format!("profile {key}"))?;
            let ids = |key: &str| -> Vec<i64> { o.get(key).and_then(Json::as_array).map(|a| a.iter().filter_map(|v| number(Some(v))).collect()).unwrap_or_default() };
            layouts.insert(
                id,
                Layout {
                    order: ids("order"),
                    off: ids("off").into_iter().collect(),
                },
            );
        }
    }
    Ok(Stored {
        entries: Arc::new(entries),
        layouts,
        broken: None,
    })
}

// ---- Writing a dictionary file -------------------------------------------------------------------

/// A zip entry's size, guessed from its compressed size if the zip doesn't say
fn entry_size(size: u64, compressed: u64) -> u64 {
    if size > 0 { size } else { compressed * 10 }
}

/// An image's size: an SVG's from its attributes, else the image's own (`raster_size`); 100 × 100 (Yomitan's default) if it can't tell.
fn image_size(media_type: &str, bytes: &[u8], raster_size: &dyn Fn(&[u8]) -> Option<(i32, i32)>) -> (i32, i32) {
    if media_type == "image/svg+xml" {
        dictionary_images::svg_size(&String::from_utf8_lossy(bytes)).unwrap_or((100, 100))
    } else {
        raster_size(bytes).filter(|&(w, h)| w > 0 && h > 0).unwrap_or((100, 100))
    }
}

/// Part of a bank as parsed, ready for the writer: a chunk of its rows, or all of a kanji or tag
/// bank; End after its last
enum Part {
    Terms(PreparedTerms),
    Meta(PreparedMeta),
    Kanji(Vec<KanjiEntry>),
    Tags(Vec<TagInfo>),
    End,
}

/// What `read` reads, a chunk of rows at a time, made into [Part]s by `prepare` and given to `send`
/// in their order: by this thread, or by it and `helpers` threads more, while it reads on
fn in_chunks<T: Send, E>(
    helpers: usize,
    read: impl FnOnce(&mut dyn FnMut(Vec<T>) -> Result<()>) -> std::result::Result<(), E>,
    prepare: impl Fn(Vec<T>) -> Part + Sync,
    send: &mut dyn FnMut(Part) -> Result<()>,
) -> Result<()>
where
    Error: From<E>,
{
    if helpers == 0 {
        return Ok(read(&mut |rows| send(prepare(rows)))?);
    }
    // A few chunks waiting for a helper at most, so memory stays as it is with none
    let (work, jobs) = std::sync::mpsc::sync_channel::<(usize, Vec<T>)>(helpers * 2);
    let jobs = Mutex::new(jobs);
    let (done, prepared) = std::sync::mpsc::channel::<(usize, Part)>();
    /// The parts done sent on, as far as those before them are
    fn pass_on(waiting: &mut BTreeMap<usize, Part>, sent: &mut usize, send: &mut dyn FnMut(Part) -> Result<()>) -> Result<()> {
        while let Some(part) = waiting.remove(sent) {
            send(part)?;
            *sent += 1;
        }
        Ok(())
    }
    std::thread::scope(|scope| {
        for _ in 0..helpers {
            let (jobs, done, prepare) = (&jobs, done.clone(), &prepare);
            scope.spawn(move || {
                loop {
                    let job = lock(jobs).recv();
                    let Ok((i, rows)) = job else { return };
                    if done.send((i, prepare(rows))).is_err() {
                        return;
                    }
                }
            });
        }
        drop(done);
        let mut waiting: BTreeMap<usize, Part> = BTreeMap::new();
        let (mut chunks, mut sent) = (0, 0);
        let read = read(&mut |rows| {
            work.send((chunks, rows)).map_err(|_| Error::Invalid("A bank's helpers stopped".to_string()))?;
            chunks += 1;
            waiting.extend(prepared.try_iter());
            // Not too many done ahead of one that takes long
            while waiting.len() >= helpers * 4 && !waiting.contains_key(&sent) {
                let Ok((i, part)) = prepared.recv() else { break };
                waiting.insert(i, part);
            }
            pass_on(&mut waiting, &mut sent, send)
        });
        drop(work);
        read?;
        for (i, part) in prepared.iter() {
            waiting.insert(i, part);
            pass_on(&mut waiting, &mut sent, send)?;
        }
        if sent < chunks {
            return Err(Error::Invalid("A bank's helpers stopped".to_string()));
        }
        Ok(())
    })
}

/// Why reading the sample stopped: enough of it, or the bank's error
enum SampleStop {
    Enough,
    Yomitan(YomitanError),
}

impl From<YomitanError> for SampleStop {
    fn from(e: YomitanError) -> Self {
        SampleStop::Yomitan(e)
    }
}

/// What the parsing threads and the writer share: which bank is next to parse, how many the writer
/// has written, and how much the banks being parsed take
struct Schedule {
    next: usize,
    written: usize,
    parsing: u64,
    stop: bool,
}

/// Writes the Yomitan dictionary in `zip` as a [DictionaryFile] at `out` (and its suffix
/// search keys if `reverse_keys`); `on_progress` gets how far it is, by the bytes of the images
/// and banks done, then (of no telling how long) the index being written. The banks are read
/// as they're read, a chunk of rows at a time: some are 50 MB of JSON, some have a million
/// rows. Several threads parse them and deflate the glossaries while this one writes, in
/// their order; with fewer banks than threads, the threads left prepare a bank's chunks of rows
/// while its thread reads on. The file is the same whatever the number of threads.
pub fn write(
    zip_path: &Path,
    out: &Path,
    reverse_keys: bool,
    raster_size: &dyn Fn(&[u8]) -> Option<(i32, i32)>,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<DictionaryFacts> {
    let mut archive = ZipArchive::new(BufReader::with_capacity(BUFFER, File::open(zip_path)?))?;
    // Another handle on the file for each thread parsing banks
    let open = |archive: &ZipArchive<BufReader<File>>| -> Result<ZipArchive<BufReader<File>>> { Ok(archive.with_input(BufReader::with_capacity(BUFFER, File::open(zip_path)?))) };
    let read_text = |archive: &mut ZipArchive<BufReader<File>>, name: &str| -> Result<String> {
        let mut text = String::new();
        archive.by_name(name)?.read_to_string(&mut text)?;
        Ok(text)
    };
    let index_json = read_text(&mut archive, "index.json")?;
    let index = yomitan::parse_index(&index_json)?;
    let styles = if archive.index_of("styles.css").is_some() { Some(read_text(&mut archive, "styles.css")?) } else { None };
    // Each entry's name and size
    let names: Vec<(String, u64, bool)> = archive.entries().iter().map(|e| (e.name.clone(), entry_size(e.size, e.compressed_size), e.is_dir())).collect();
    // The banks in order: by kind (as text), then number
    let mut banks: Vec<(String, String, u32, u64)> = names
        .iter()
        .filter_map(|(name, size, _)| {
            let m = BANK.captures(name)?;
            Some((name.clone(), m[1].to_string(), m[2].parse::<u32>().unwrap_or(u32::MAX), *size))
        })
        .collect();
    banks.sort_by(|a, b| a.1.encode_utf16().cmp(b.1.encode_utf16()).then(a.2.cmp(&b.2)));
    let images: Vec<(String, u64)> = names.iter().filter(|(n, _, dir)| !dir && dictionary_images::media_type(n).is_some()).map(|(n, s, _)| (n.clone(), *s)).collect();
    let total: u64 = images.iter().map(|i| i.1).sum::<u64>() + banks.iter().map(|b| b.3).sum::<u64>();
    let mut done = 0u64;
    let title = index.title.clone();
    let mut advance = |size: u64, step: &str, on_progress: &mut dyn FnMut(Progress)| {
        done += size;
        on_progress(Progress::new(format!("{title}: {step}"), done, total));
    };
    on_progress(Progress::new(format!("{}: reading entries", index.title), 0, total));

    // What every glossary block starts from, from the start of the first term bank
    let mut sample: Vec<String> = Vec::new();
    if let Some((name, ..)) = banks.iter().find(|b| b.1 == "term_bank") {
        let entry = archive.by_name(name)?;
        let read = yomitan::parse_term_bank_from(BufReader::with_capacity(BUFFER, entry), index.format, CHUNK, |rows| {
            sample.extend(rows.into_iter().map(|r| r.glossary));
            if sample.len() >= SAMPLE { Err(SampleStop::Enough) } else { Ok(()) }
        });
        if let Err(SampleStop::Yomitan(e)) = read {
            return Err(e.into());
        }
    }

    // Definitions in English, German… are indexed by their words, for searching by meaning
    let target_language = serde_json::from_str::<Json>(&index_json)
        .ok()
        .and_then(|i| i.as_object().map(|o| org_json::text(o.get("targetLanguage"))))
        .filter(|l| !l.is_empty());
    let meanings = meanings::in_latin_letters(target_language.as_deref(), &sample);
    let mut writer = dictionary_file::Writer::with_options(
        out,
        dictionary_file::train_dictionary(&sample),
        WriterOptions {
            meanings,
            ..Default::default()
        },
    )?;
    drop(sample);

    // Images first, so the definitions can get their sizes as Yomitan stores them.
    let mut sizes: HashMap<String, (i32, i32)> = HashMap::new();
    for (name, size) in &images {
        let mut bytes = Vec::new();
        archive.by_name(name)?.read_to_end(&mut bytes)?;
        let media_type = dictionary_images::media_type(name).expect("an image");
        let image = image_size(media_type, &bytes, raster_size);
        writer.media(name, &bytes, media_type, image)?;
        sizes.insert(name.clone(), image);
        advance(*size, "reading images", on_progress);
    }

    let preparer = writer.preparer();
    let threads = parse_threads();
    let format = index.format;
    let costs: Vec<u64> = banks.iter().map(|b| (4 * b.3).min(24 << 20)).collect();
    let schedule = Mutex::new(Schedule {
        next: 0,
        written: 0,
        parsing: 0,
        stop: false,
    });
    let changed = Condvar::new();
    let (sender, receiver) = std::sync::mpsc::channel::<(usize, Result<Part>)>();
    // Fewer banks than threads (one big bank, as Wadoku's): the threads left help prepare a bank's chunks
    let bank_threads = threads.min(banks.len());
    let helpers = (threads / bank_threads.max(1)).saturating_sub(1);

    /// Reads bank `name`, of `kind`, as the writer will write it, giving the writer its parts in order
    fn parse(
        archive: &mut ZipArchive<BufReader<File>>,
        (name, kind): (&str, &str),
        format: i32,
        sizes: &HashMap<String, (i32, i32)>,
        preparer: &dictionary_file::TermPreparer,
        helpers: usize,
        send: &mut dyn FnMut(Part) -> Result<()>,
    ) -> Result<()> {
        let entry = archive.by_name(name)?;
        let reader = BufReader::with_capacity(BUFFER, entry);
        match kind {
            "term_bank" => {
                let prepare = |mut rows: Vec<TermEntry>| {
                    if !sizes.is_empty() {
                        for row in &mut rows {
                            if let std::borrow::Cow::Owned(g) = dictionary_images::prepare(&row.glossary, |p| sizes.get(p).copied()) {
                                row.glossary = g;
                            }
                        }
                    }
                    Part::Terms(preparer.prepare_terms(&rows))
                };
                in_chunks(helpers, |each| yomitan::parse_term_bank_from(reader, format, CHUNK, each), prepare, send)
            }
            "term_meta_bank" | "kanji_meta_bank" => {
                let of_kanji = kind == "kanji_meta_bank";
                let prepare = |rows: Vec<TermMeta>| Part::Meta(dictionary_file::prepare_meta(&rows, of_kanji));
                in_chunks(helpers, |each| yomitan::parse_term_meta_bank_from(reader, CHUNK, each), prepare, send)
            }
            "kanji_bank" => {
                let mut text = String::new();
                { reader }.read_to_string(&mut text)?;
                send(Part::Kanji(yomitan::parse_kanji_bank(&text, format)?))
            }
            _ => {
                let mut text = String::new();
                { reader }.read_to_string(&mut text)?;
                send(Part::Tags(yomitan::parse_tag_bank(&text)?))
            }
        }
    }

    let written: Result<()> = std::thread::scope(|scope| {
        for _ in 0..bank_threads {
            let sender = sender.clone();
            let (schedule, changed, banks, costs, sizes, preparer, archive, open) = (&schedule, &changed, &banks, &costs, &sizes, &preparer, &archive, &open);
            scope.spawn(move || {
                let mut archive = match open(archive) {
                    Ok(a) => a,
                    Err(e) => {
                        let _ = sender.send((usize::MAX, Err(e)));
                        return;
                    }
                };
                loop {
                    // A few banks ahead of the writer, as many as the budget allows: a bank being
                    // read takes a chunk's rows and what the rows before it became.
                    let i = {
                        let mut s = lock(schedule);
                        loop {
                            if s.stop || s.next >= banks.len() {
                                return;
                            }
                            let pending = s.next - s.written;
                            let cost = costs[s.next];
                            if pending < threads * 2 && (pending == 0 || s.parsing + cost <= PARSE_BUDGET) {
                                s.parsing += cost;
                                s.next += 1;
                                break s.next - 1;
                            }
                            s = changed.wait(s).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let (name, kind, ..) = &banks[i];
                    let mut send = |part: Part| sender.send((i, Ok(part))).map_err(|_| Error::Invalid("The writer stopped".to_string()));
                    let parsed = parse(&mut archive, (name, kind), format, sizes, preparer, helpers, &mut send).and_then(|()| send(Part::End));
                    if let Err(e) = parsed {
                        let _ = sender.send((i, Err(e)));
                        return;
                    }
                }
            });
        }
        drop(sender);
        // Each bank's parts as they come, written in the banks' order
        let mut ready: BTreeMap<usize, std::collections::VecDeque<Part>> = BTreeMap::new();
        let mut next = 0;
        let result = (|| -> Result<()> {
            while next < banks.len() {
                let Some(part) = ready.get_mut(&next).and_then(|parts| parts.pop_front()) else {
                    let (i, part) = receiver.recv().map_err(|_| Error::Invalid("A bank's parsing stopped".to_string()))?;
                    ready.entry(i).or_default().push_back(part?);
                    continue;
                };
                match part {
                    Part::Terms(prepared) => writer.terms_prepared(prepared)?,
                    Part::Meta(prepared) => writer.meta_prepared(prepared)?,
                    Part::Kanji(rows) => writer.kanji(&rows)?,
                    Part::Tags(rows) => writer.tags(&rows),
                    Part::End => {
                        ready.remove(&next);
                        {
                            let mut s = lock(&schedule);
                            s.parsing -= costs[next];
                            s.written += 1;
                        }
                        changed.notify_all();
                        advance(banks[next].3, "reading entries", on_progress);
                        next += 1;
                    }
                }
            }
            Ok(())
        })();
        lock(&schedule).stop = true;
        changed.notify_all();
        drop(receiver);
        result
    });
    written?;
    on_progress(Progress::new(format!("{}: writing the index…", index.title), 0, 0));
    Ok(writer.finish(DictionaryFacts::new(index.title, index.revision, index.frequency_mode, Some(index_json), styles), reverse_keys)?)
}

// ---- The store -----------------------------------------------------------------------------------

impl DictionaryStore for DictionaryDb {
    fn find_terms(&self, forms: &[&str]) -> Vec<TermEntry> {
        self.find_terms_in(forms, &self.term_dictionaries(None))
    }

    fn dictionaries_with_forms(&self) -> HashSet<String> {
        self.dictionaries_with_forms_all()
    }

    fn unnumbered_dictionaries(&self) -> HashSet<String> {
        self.unnumbered_in(&self.term_dictionaries(None))
    }

    fn term_dictionary_titles(&self) -> Vec<String> {
        self.term_dictionaries(None).into_iter().map(|e| e.info.title).collect()
    }

    fn with_glossaries(&self, entries: Vec<TermEntry>) -> Vec<TermEntry> {
        if entries.iter().all(|e| !e.glossary.is_empty()) {
            return entries;
        }
        let mut by_dictionary: IndexMap<&str, Vec<i64>> = IndexMap::new();
        for e in entries.iter().filter(|e| e.glossary.is_empty()) {
            by_dictionary.entry(&e.dictionary).or_default().push(e.id);
        }
        let mut loaded: HashMap<(String, i64), String> = HashMap::new();
        for (title, ids) in by_dictionary {
            let Some(entry) = self.by_title(title) else { continue };
            let Some(file) = self.file(&entry) else { continue };
            let Ok(glossaries) = file.glossaries(ids) else { continue };
            for (id, glossary) in glossaries {
                loaded.insert((title.to_string(), id), glossary);
            }
        }
        // One whose dictionary was removed meanwhile shows no definitions.
        entries
            .into_iter()
            .map(|mut e| {
                if e.glossary.is_empty() {
                    e.glossary = loaded.remove(&(e.dictionary.clone(), e.id)).unwrap_or_else(|| "[]".to_string());
                }
                e
            })
            .collect()
    }

    fn find_terms_by_sequence(&self, dictionary: &str, sequences: &[i64]) -> Vec<TermEntry> {
        if sequences.is_empty() {
            return Vec::new();
        }
        let Some(entry) = self.by_title(dictionary) else { return Vec::new() };
        self.each(std::slice::from_ref(&entry), |e, f| f.find_terms_by_sequence(sequences.iter().copied(), &e.info.title, e.position as i32))
    }

    /// Suffix search's keys are made on its first use, in each dictionary ([DictionaryFile::build_reverse_keys]).
    fn find_terms_by_affix(&self, affix: &str, suffix: bool, limit: usize) -> Vec<TermEntry> {
        self.find_terms_by_affix_in(affix, suffix, limit, &self.term_dictionaries(None))
    }

    /// A pattern without text at its start but with some at its end looks at suffix search's keys, made on its first use
    fn find_terms_matching(&self, wildcard: &Wildcard, limit: usize) -> Vec<TermEntry> {
        self.find_terms_matching_in(wildcard, limit, &self.term_dictionaries(None))
    }

    fn find_keys(&self, affix: &str, suffix: bool, limit: usize, accepts: &dyn Fn(&str) -> bool) -> Vec<String> {
        self.find_keys_in(affix, suffix, limit, accepts, &self.term_dictionaries(None))
    }

    fn find_keys_with(&self, text: &str, searched: &dyn Fn(&str) -> bool) -> Vec<String> {
        self.find_keys_with_in(text, searched, &self.term_dictionaries(None))
    }

    fn find_terms_by_meaning(&self, query: &str, limit: usize) -> Vec<(TermEntry, i32)> {
        self.find_terms_by_meaning_in(query, limit, &self.term_dictionaries(None))
    }

    fn meaning_word_counts(&self, words: &[&str]) -> IndexMap<String, i32> {
        self.meaning_word_counts_in(words, &self.term_dictionaries(None))
    }

    fn existing_forms(&self, forms: &[&str]) -> HashSet<String> {
        self.existing_forms_in(forms, &self.term_dictionaries(None))
    }

    fn find_term_meta(&self, expressions: &[&str]) -> Vec<TermMeta> {
        if expressions.is_empty() {
            return Vec::new();
        }
        let entries: Vec<Entry> = self.searchable().into_iter().filter(|e| e.info.meta > 0).collect();
        self.each(&entries, |e, f| f.find_term_meta(expressions.iter().copied(), &e.info.title, e.position as i32))
    }

    fn find_kanji(&self, character: &str) -> Vec<KanjiEntry> {
        let entries: Vec<Entry> = self.searchable().into_iter().filter(|e| e.info.kanji > 0).collect();
        self.each(&entries, |e, f| f.find_kanji(character, &e.info.title))
    }

    fn find_kanji_meta(&self, character: &str) -> Vec<TermMeta> {
        let entries: Vec<Entry> = self.searchable().into_iter().filter(|e| e.info.meta > 0).collect();
        self.each(&entries, |e, f| f.find_kanji_meta(character, &e.info.title, e.position as i32))
    }

    fn find_tags(&self, dictionary: &str, names: &[&str]) -> Vec<TagInfo> {
        let Some(entry) = self.by_title(dictionary) else { return Vec::new() };
        self.each(std::slice::from_ref(&entry), |e, f| f.find_tags(names.iter().copied(), &e.info.title))
    }

    fn find_media(&self, dictionary: &str, path: &str) -> Option<DictionaryMedia> {
        let entry = self.by_title(dictionary)?;
        self.file(&entry)?.find_media(path).ok().flatten()
    }
}

/// [DictionaryDb] with only some of the term dictionaries turned on searched ([DictionaryDb::scoped])
pub struct Scoped<'a> {
    db: &'a DictionaryDb,
    titles: HashSet<String>,
}

impl Scoped<'_> {
    fn terms(&self) -> Vec<Entry> {
        self.db.term_dictionaries(Some(&self.titles))
    }
}

impl DictionaryStore for Scoped<'_> {
    fn find_terms(&self, forms: &[&str]) -> Vec<TermEntry> {
        self.db.find_terms_in(forms, &self.terms())
    }

    fn with_glossaries(&self, entries: Vec<TermEntry>) -> Vec<TermEntry> {
        self.db.with_glossaries(entries)
    }

    fn find_term_meta(&self, expressions: &[&str]) -> Vec<TermMeta> {
        self.db.find_term_meta(expressions)
    }

    fn dictionaries_with_forms(&self) -> HashSet<String> {
        self.db.dictionaries_with_forms_all().into_iter().filter(|t| self.titles.contains(t)).collect()
    }

    fn unnumbered_dictionaries(&self) -> HashSet<String> {
        self.db.unnumbered_in(&self.terms())
    }

    fn term_dictionary_titles(&self) -> Vec<String> {
        self.terms().into_iter().map(|e| e.info.title).collect()
    }

    fn find_kanji(&self, character: &str) -> Vec<KanjiEntry> {
        self.db.find_kanji(character)
    }

    fn find_kanji_meta(&self, character: &str) -> Vec<TermMeta> {
        self.db.find_kanji_meta(character)
    }

    fn find_media(&self, dictionary: &str, path: &str) -> Option<DictionaryMedia> {
        self.db.find_media(dictionary, path)
    }

    fn find_tags(&self, dictionary: &str, names: &[&str]) -> Vec<TagInfo> {
        self.db.find_tags(dictionary, names)
    }

    fn find_terms_by_sequence(&self, dictionary: &str, sequences: &[i64]) -> Vec<TermEntry> {
        if self.titles.contains(dictionary) { self.db.find_terms_by_sequence(dictionary, sequences) } else { Vec::new() }
    }

    fn find_terms_by_affix(&self, affix: &str, suffix: bool, limit: usize) -> Vec<TermEntry> {
        self.db.find_terms_by_affix_in(affix, suffix, limit, &self.terms())
    }

    fn find_keys(&self, affix: &str, suffix: bool, limit: usize, accepts: &dyn Fn(&str) -> bool) -> Vec<String> {
        self.db.find_keys_in(affix, suffix, limit, accepts, &self.terms())
    }

    fn find_keys_with(&self, text: &str, searched: &dyn Fn(&str) -> bool) -> Vec<String> {
        self.db.find_keys_with_in(text, searched, &self.terms())
    }

    fn find_terms_matching(&self, wildcard: &Wildcard, limit: usize) -> Vec<TermEntry> {
        self.db.find_terms_matching_in(wildcard, limit, &self.terms())
    }

    fn find_terms_by_meaning(&self, query: &str, limit: usize) -> Vec<(TermEntry, i32)> {
        self.db.find_terms_by_meaning_in(query, limit, &self.terms())
    }

    fn meaning_word_counts(&self, words: &[&str]) -> IndexMap<String, i32> {
        self.db.meaning_word_counts_in(words, &self.terms())
    }

    fn existing_forms(&self, forms: &[&str]) -> HashSet<String> {
        self.db.existing_forms_in(forms, &self.terms())
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn is<T: Send + Sync>() {}
    is::<DictionaryDb>();
}

#[cfg(test)]
#[path = "dictionary_db_tests.rs"]
mod tests;
