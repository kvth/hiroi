//! Port of the Kotlin core's `anki/NoteTypeStyles.kt`.
//!
//! Writing the file gives an `io::Result` where Kotlin throws.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use indexmap::IndexMap;
use serde_json::{Map, Value};

use crate::anki::anki_backend::AnkiBackend;
use crate::anki::style_dedup;
use crate::dictionary::yomitan::write_json;
use crate::org_json::coerce_int;

static LOCK: Mutex<()> = Mutex::new(());

/// Java's `String.hashCode()`, which the file keeps (as Kotlin's)
fn java_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

/// `copied` and `applied` (by note type) are hashes of the section then.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct State {
    sheets: IndexMap<String, String>,
    copied: Option<i32>,
    applied: IndexMap<String, i32>,
}

/// The dictionaries' stylesheets [style_dedup] took out of cards, one per dictionary (the latest),
/// and Hiroi's own for its markers ([hiroi_styles](super::hiroi_styles)), for the note type's
/// Styling: added by hand (AnkiConnect Android can't change it), or by Hiroi with "update the
/// note type" on ([NoteTypeStyles::apply]). Kept in a file, with whether they
/// changed since they were last copied, and which note types have them.
pub struct NoteTypeStyles {
    file: PathBuf,
}

impl NoteTypeStyles {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        NoteTypeStyles { file: file.into() }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The stylesheets by dictionary, in the order they came.
    pub fn sheets(&self) -> IndexMap<String, String> {
        let _lock = Self::lock();
        self.read().sheets
    }

    /// Whether [NoteTypeStyles::section] changed since [NoteTypeStyles::copied] was last called (and there is one).
    pub fn changed_since_copied(&self) -> bool {
        let _lock = Self::lock();
        let state = self.read();
        !state.sheets.is_empty() && state.copied != Some(java_hash(&style_dedup::section(&state.sheets)))
    }

    /// Whether `model`'s Styling may lack some of the sheets: Hiroi hasn't put the latest there yet.
    pub fn needs_applying(&self, model: &str) -> bool {
        let _lock = Self::lock();
        let state = self.read();
        !state.sheets.is_empty() && state.applied.get(model) != Some(&java_hash(&style_dedup::section(&state.sheets)))
    }

    /// Puts the sheets into `model`'s Styling through `anki`, merged with those already there
    /// ([style_dedup::with_sheets]); written only if that changes it. Whether it did; None without sheets.
    pub async fn apply(&self, anki: &(impl AnkiBackend + ?Sized), model: &str) -> io::Result<Option<bool>> {
        let sheets = self.sheets();
        if sheets.is_empty() {
            return Ok(None);
        }
        let css = anki.model_styling(model).await?;
        let updated = style_dedup::with_sheets(&css, &sheets);
        if updated != css {
            anki.update_model_styling(model, &updated).await?;
        }
        {
            let _lock = Self::lock();
            let mut state = self.read();
            state.applied.insert(model.to_string(), java_hash(&style_dedup::section(&sheets)));
            self.write(&state)?;
        }
        Ok(Some(updated != css))
    }

    /// The section to put at the end of the note type's Styling; None before any card had stylesheets.
    pub fn section(&self) -> Option<String> {
        let sheets = self.sheets();
        (!sheets.is_empty()).then(|| style_dedup::section(&sheets))
    }

    /// Keeps `moved` (stylesheets from a card); true if that changed [NoteTypeStyles::section].
    pub fn add(&self, moved: &[String]) -> io::Result<bool> {
        self.add_with(moved, &[])
    }

    /// Keeps `moved` (stylesheets from a card) and `own` (Hiroi's, [hiroi_styles](super::hiroi_styles),
    /// by their key); true if that changed [Self::section].
    pub fn add_with(&self, moved: &[String], own: &[(&str, &str)]) -> io::Result<bool> {
        let _lock = Self::lock();
        if moved.is_empty() && own.is_empty() {
            return Ok(false);
        }
        let mut state = self.read();
        let mut updated = state.sheets.clone();
        for sheet in moved {
            updated.insert(style_dedup::sheet_key(sheet), sheet.clone());
        }
        for (key, sheet) in own {
            updated.insert(key.to_string(), sheet.to_string());
        }
        // LinkedHashMap's equality: the same entries, whatever their order
        if updated.len() == state.sheets.len() && updated.iter().all(|(k, v)| state.sheets.get(k) == Some(v)) {
            return Ok(false);
        }
        state.sheets = updated;
        self.write(&state)?;
        Ok(true)
    }

    /// The section was copied (or shared) to be added to the note type.
    pub fn copied(&self) -> io::Result<()> {
        let _lock = Self::lock();
        let mut state = self.read();
        state.copied = Some(java_hash(&style_dedup::section(&state.sheets)));
        self.write(&state)
    }

    fn read(&self) -> State {
        let Ok(text) = std::fs::read_to_string(&self.file) else { return State::default() };
        let Ok(json @ Value::Object(_)) = serde_json::from_str::<Value>(&text) else { return State::default() };
        let object = |key: &str| match json.get(key) {
            Some(Value::Object(o)) => o.clone(),
            _ => Map::new(),
        };
        State {
            // A sheet that isn't a string (Kotlin's getString throws) is left out
            sheets: object("sheets").into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect(),
            copied: json.get("copied").map(|v| coerce_int(Some(v), 0) as i32),
            applied: object("applied").into_iter().map(|(k, v)| (k, coerce_int(Some(&v), 0) as i32)).collect(),
        }
    }

    fn write(&self, state: &State) -> io::Result<()> {
        let mut o = Map::new();
        o.insert("sheets".into(), Value::Object(state.sheets.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()));
        o.insert("applied".into(), Value::Object(state.applied.iter().map(|(k, v)| (k.clone(), Value::from(*v))).collect()));
        if let Some(copied) = state.copied {
            o.insert("copied".into(), copied.into());
        }
        let mut text = String::new();
        write_json(&Value::Object(o), &mut text);
        let temp = with_suffix(&self.file, ".tmp");
        std::fs::write(&temp, text)?;
        std::fs::rename(&temp, &self.file)
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

#[cfg(test)]
#[path = "note_type_styles_tests.rs"]
mod tests;
