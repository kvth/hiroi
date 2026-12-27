//! What the desktop's windows share, as the Kotlin app's Desktop.kt: the settings (a [JsonStore]
//! per group and profile, named as the app's SharedPreferences files are, so a backup from the
//! phone fits), the dictionaries, the lookups and comments, the same files in the same folders.
//! An overlay uses the profile of the app it's over ([crate::active_app]), the window the default one.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use hiroi_core::anki::note_type_styles::NoteTypeStyles;
use hiroi_core::dictionary::dictionary_db::{DictionaryDb, Progress};
use hiroi_core::dictionary::hiroi_collection;
use hiroi_core::settings::profiles::{self, Profiles};
use hiroi_core::settings::settings_backup;
use hiroi_core::share::zip_start;
use hiroi_core::stats::lookup_history::{LookupHistory, Zone};
use hiroi_core::stats::word_comments::WordComments;

use crate::images;
use crate::json_store::JsonStore;
use crate::paths;

static STORES: LazyLock<Mutex<HashMap<String, Arc<JsonStore>>>> = LazyLock::new(Mutex::default);

/// The settings group in `config/FILE.json`, read once and kept
pub fn store(file: &str) -> Arc<JsonStore> {
    let mut stores = STORES.lock().unwrap_or_else(|it| it.into_inner());
    stores
        .entry(file.to_owned())
        .or_insert_with(|| Arc::new(JsonStore::new(paths::config().join(format!("{file}.json")))))
        .clone()
}

/// The profile settings are read for: the overlay's in front (the app it's over), else the default one
pub fn active_profile() -> i32 {
    profiles::active_profile::current(|| Profiles::new(&*store(profiles::PREFS)).default())
}

/// The profiles' list
pub fn profiles_store() -> Arc<JsonStore> {
    store(profiles::PREFS)
}

/// Settings group `name` of the profile in use, as the app's Context.preferences
pub fn preferences(name: &str) -> Arc<JsonStore> {
    preferences_of(name, active_profile())
}

pub fn preferences_of(name: &str, profile: i32) -> Arc<JsonStore> {
    if settings_backup::FILES.contains(&name) {
        store(&profiles::file(name, profile))
    } else {
        store(name)
    }
}

/// The desktop's own settings: how screenshots are taken, the theme
pub fn desktop() -> Arc<JsonStore> {
    store("desktop")
}

static DICTIONARIES: LazyLock<Arc<DictionaryDb>> = LazyLock::new(|| {
    let data = paths::data();
    Arc::new(DictionaryDb::new(
        data.join("dictionaries"),
        data.join("dictionaries.json"),
        active_profile,
        images::raster_size,
    ))
});

pub fn dictionaries() -> Arc<DictionaryDb> {
    DICTIONARIES.clone()
}

static HISTORY: LazyLock<Arc<LookupHistory>> = LazyLock::new(|| Arc::new(LookupHistory::new(paths::data().join("lookups.tsv"))));
static COMMENTS: LazyLock<Arc<WordComments>> = LazyLock::new(|| Arc::new(WordComments::new(paths::data().join("comments.json"))));
static NOTE_TYPE_STYLES: LazyLock<Arc<NoteTypeStyles>> =
    LazyLock::new(|| Arc::new(NoteTypeStyles::new(paths::data().join("note-type-styles.json"))));

pub fn history() -> Arc<LookupHistory> {
    HISTORY.clone()
}

pub fn comments() -> Arc<WordComments> {
    COMMENTS.clone()
}

pub fn note_type_styles() -> Arc<NoteTypeStyles> {
    NOTE_TYPE_STYLES.clone()
}

/// The anki settings' store of the profile in use; `AnkiSettings::new(&*anki())`
pub fn anki() -> Arc<JsonStore> {
    preferences("anki")
}

/// The local time zone, as core takes it: the system's offset from UTC at each instant (daylight saving included)
pub fn zone() -> Zone {
    Zone::new(|time| {
        let local = gtk::glib::DateTime::from_unix_utc(time.div_euclid(1000)).and_then(|it| it.to_local());
        local.map_or(0, |it| (it.utc_offset().0 / 1_000_000) as i32)
    })
}

/// The version, CHANGELOG.md's newest heading, for About and {hiroi-version}
pub fn version() -> String {
    static CHANGELOG: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../CHANGELOG.md"));
    let version = CHANGELOG
        .lines()
        .find_map(|it| it.strip_prefix("## "))
        .map(str::trim)
        .unwrap_or("?");
    format!("{version} (Rust)")
}

/// Gives the memory mimalloc keeps free back to the system, after a job that allocated a lot (a
/// dictionary's import, OCR): mimalloc would keep it for the thread otherwise
pub fn release_memory() {
    // SAFETY: mi_collect only gives back memory mimalloc holds unused
    #[allow(unsafe_code)]
    unsafe {
        libmimalloc_sys::mi_collect(true)
    }
}

/// Imports `file`, a Yomitan dictionary or Hiroi's collection (told by its first entry), as the
/// Dictionaries page does (DictionaryImport.kt); what was done, to show
pub fn import_dictionary(file: &Path, on_progress: &mut dyn FnMut(Progress)) -> Result<String, String> {
    let done = import(file, on_progress);
    release_memory();
    done
}

fn import(file: &Path, on_progress: &mut dyn FnMut(Progress)) -> Result<String, String> {
    let name = file.file_name().map(|it| it.to_string_lossy().into_owned()).unwrap_or_default();
    let first = std::fs::File::open(file)
        .map_err(|it| it.to_string())
        .and_then(|it| zip_start::first_entry(&mut std::io::BufReader::new(it)).map_err(|it| it.to_string()))?;
    let db = dictionaries();
    if first.as_deref() != Some(hiroi_collection::MANIFEST) {
        let info = db.import(file, on_progress).map_err(|it| it.to_string())?;
        return Ok(format!("Imported {}", info.title));
    }
    let size = std::fs::metadata(file).map(|it| it.len()).unwrap_or(0);
    let input = std::io::BufReader::new(std::fs::File::open(file).map_err(|it| it.to_string())?);
    let imported = db
        .import_collection(input, &mut |done| on_progress(Progress::new(name.clone(), done, size)))
        .map_err(|it| it.to_string())?;
    let mut parts = Vec::new();
    if !imported.added.is_empty() {
        parts.push(format!("Added {} dictionaries from {name}", imported.added.len()));
    }
    if !imported.skipped.is_empty() {
        parts.push(format!("Already here: {}", imported.skipped.join(", ")));
    }
    Ok(if parts.is_empty() {
        format!("Nothing new in {name}")
    } else {
        parts.join(". ")
    })
}
