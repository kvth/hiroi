//! Port of the Kotlin core's `anki/AnkiBackend.kt`.
//!
//! What Hiroi asks of Anki: AnkiConnect (desktop Anki, or AnkiConnect Android) or the AnkiDroid
//! API (AnkiDroid on the phone, directly). IPC or network, so every call is async. Errors are
//! `io::Error`s, as Kotlin's IOExceptions; AnkiConnect's own (Kotlin's AnkiException) are
//! [AnkiException](super::anki_connect::AnkiException)s inside one.

use std::future::Future;
use std::io;
use std::sync::LazyLock;

use indexmap::{IndexMap, IndexSet};
use regex::Regex;

/// A note: `fields` in the note type's order; `mod_time` (Kotlin's `mod`) is when it was last
/// edited, in seconds (0 if unknown).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Note {
    pub id: i64,
    pub fields: IndexMap<String, String>,
    pub model_name: String,
    pub tags: Vec<String>,
    pub mod_time: i64,
}

impl Note {
    pub fn new(id: i64, fields: IndexMap<String, String>) -> Self {
        Note {
            id,
            fields,
            ..Default::default()
        }
    }
}

/// A note to add, with AnkiConnect's duplicate options: unless `allow_duplicate`, it can't be
/// added while a note has the same first field, in the note type (all of them with
/// `check_all_models`) and, for `duplicate_scope` "deck", with a card in `scope_deck` (or its
/// subdecks with `check_children`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNote {
    pub deck: String,
    pub model: String,
    pub fields: IndexMap<String, String>,
    pub tags: Vec<String>,
    pub allow_duplicate: bool,
    pub duplicate_scope: String,
    pub scope_deck: String,
    pub check_children: bool,
    pub check_all_models: bool,
}

impl NewNote {
    /// Kotlin's defaults: no tags, duplicates allowed, scope "collection" in `deck`
    pub fn new(deck: &str, model: &str, fields: IndexMap<String, String>) -> Self {
        NewNote {
            deck: deck.into(),
            model: model.into(),
            fields,
            tags: Vec::new(),
            allow_duplicate: true,
            duplicate_scope: "collection".into(),
            scope_deck: deck.into(),
            check_children: false,
            check_all_models: false,
        }
    }
}

const MAX_NOTES: usize = 300;
const FIELD_SAMPLE: usize = 50;

/// How many notes [AnkiBackend::notes_info] asks for at once (Kotlin's default `batch`)
pub const NOTES_INFO_BATCH: usize = 100;

/// What Hiroi asks of Anki. Call it off the UI thread; its futures are `Send`, to spawn.
pub trait AnkiBackend: Send + Sync {
    fn deck_names(&self) -> impl Future<Output = io::Result<Vec<String>>> + Send;

    fn model_names(&self) -> impl Future<Output = io::Result<Vec<String>>> + Send;

    fn model_field_names(&self, model: &str) -> impl Future<Output = io::Result<Vec<String>>> + Send;

    /// Whether each note would be added; false for a duplicate (by its options) or an empty first field.
    fn can_add_notes(&self, notes: &[NewNote]) -> impl Future<Output = io::Result<Vec<bool>>> + Send;

    fn can_add_note(&self, note: &NewNote) -> impl Future<Output = io::Result<bool>> + Send {
        async move {
            let can_add = self.can_add_notes(std::slice::from_ref(note)).await?;
            match can_add[..] {
                [one] => Ok(one),
                _ => Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} answers for one note", can_add.len()),
                )),
            }
        }
    }

    /// The notes each of `notes` would duplicate by its options (none for one that can be added):
    /// canAddNotes for all at once, then `search` for each one that can't be added.
    fn duplicate_notes(
        &self,
        notes: &[NewNote],
        search: impl Fn(&NewNote) -> String + Send + Sync,
    ) -> impl Future<Output = io::Result<Vec<Vec<i64>>>> + Send {
        async move {
            let can_add = self.can_add_notes(notes).await?;
            let mut duplicates = Vec::with_capacity(notes.len());
            for (i, note) in notes.iter().enumerate() {
                duplicates.push(if can_add.get(i) == Some(&true) {
                    Vec::new()
                } else {
                    self.find_notes(&search(note)).await?
                });
            }
            Ok(duplicates)
        }
    }

    /// Adds `note` and returns its id.
    fn add_note(&self, note: &NewNote) -> impl Future<Output = io::Result<i64>> + Send;

    /// Replaces the given fields of note `id`; the others stay.
    fn update_note_fields(&self, id: i64, fields: &IndexMap<String, String>) -> impl Future<Output = io::Result<()>> + Send;

    /// Gives note `id` just `tags`, where Anki can (AnkiConnect Android can't: the tags stay).
    fn replace_note_tags(&self, id: i64, tags: &[String]) -> impl Future<Output = io::Result<()>> + Send;

    /// Moves note `id`'s cards to `deck`, where Anki can (AnkiConnect Android can't: they stay).
    fn change_deck(&self, id: i64, deck: &str) -> impl Future<Output = io::Result<()>> + Send;

    /// Stores a media file and returns the name Anki gave it, which may differ from `name`.
    fn store_media_file(&self, name: &str, data: &[u8]) -> impl Future<Output = io::Result<String>> + Send;

    fn find_notes(&self, query: &str) -> impl Future<Output = io::Result<Vec<i64>>> + Send;

    /// The notes `ids`, asked for `batch` at a time (Kotlin's `notesInfo(ids, batch)`)
    fn notes_info_in_batches(&self, ids: &[i64], batch: usize) -> impl Future<Output = io::Result<Vec<Note>>> + Send;

    /// The notes `ids`, [NOTES_INFO_BATCH] at a time (Kotlin's `notesInfo(ids)`)
    fn notes_info(&self, ids: &[i64]) -> impl Future<Output = io::Result<Vec<Note>>> + Send {
        self.notes_info_in_batches(ids, NOTES_INFO_BATCH)
    }

    /// When each note was last edited, or None where Anki can't tell. An unreachable Anki still errs.
    fn notes_mod_time(&self, ids: &[i64]) -> impl Future<Output = io::Result<Option<IndexMap<i64, i64>>>> + Send;

    /// Opens Anki's card browser on `query`.
    fn gui_browse(&self, query: &str) -> impl Future<Output = io::Result<()>> + Send;

    /// The note type's Styling (its CSS).
    fn model_styling(&self, model: &str) -> impl Future<Output = io::Result<String>> + Send;

    fn update_model_styling(&self, model: &str, css: &str) -> impl Future<Output = io::Result<()>> + Send;

    /// Field names of (a sample of) the notes in `deck`, in the order they appear.
    fn field_names(&self, deck: &str) -> impl Future<Output = io::Result<Vec<String>>> + Send {
        async move {
            let ids = self.find_notes(&deck_query(deck)).await?;
            let notes = self.notes_info(&ids[..ids.len().min(FIELD_SAMPLE)]).await?;
            let names: IndexSet<String> = notes.into_iter().flat_map(|n| n.fields.into_keys()).collect();
            Ok(names.into_iter().collect())
        }
    }

    /// The notes in `deck` whose `field` is one of `words` (ignoring HTML and furigana), by word.
    fn notes_in_deck(
        &self,
        deck: &str,
        field: &str,
        words: &[String],
    ) -> impl Future<Output = io::Result<IndexMap<String, Vec<i64>>>> + Send {
        async move {
            if words.is_empty() {
                return Ok(IndexMap::new());
            }
            // A contains-search finds notes whose field has extra markup; the exact check happens below.
            let terms: Vec<String> = words.iter().map(|w| format!("\"{}:*{}*\"", escape(field), escape(w))).collect();
            let ids = self.find_notes(&format!("{} ({})", deck_query(deck), terms.join(" OR "))).await?;
            let wanted: IndexSet<&str> = words.iter().map(String::as_str).collect();
            let mut found: IndexMap<String, Vec<i64>> = IndexMap::new();
            for note in self.notes_info(&ids[..ids.len().min(MAX_NOTES)]).await? {
                if let Some(text) = note.fields.get(field).map(|f| field_text(f))
                    && wanted.contains(text.as_str())
                {
                    found.entry(text).or_default().push(note.id);
                }
            }
            Ok(found)
        }
    }
}

pub fn deck_query(deck: &str) -> String {
    format!("\"deck:{}\"", escape(deck))
}

static SEARCH_SYNTAX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([\\"*_])"#).unwrap());

/// Escapes text for an Anki search inside double quotes: \ " and the wildcards * _
pub fn escape(text: &str) -> String {
    SEARCH_SYNTAX.replace_all(text, r"\${1}").into_owned()
}

/// Java's `.`: any character but a line terminator
const DOT: &str = r"[^\n\r\x{85}\x{2028}\x{2029}]";

/// `<(rt|rp)\b[^>]*>.*?</\1>`, without the backreference
static RUBY_TEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)<rt\b[^>]*>{DOT}*?</rt>|<rp\b[^>]*>{DOT}*?</rp>")).unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static ANKI_FURIGANA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" ?([^ \t\n\x0B\x0C\r\[\]]*)\[[^\]]*\]").unwrap());

/// A field's plain text: HTML, ruby readings and Anki furigana (日本[にほん]) removed.
pub fn field_text(html: &str) -> String {
    let text = RUBY_TEXT.replace_all(html, "");
    let text = TAG.replace_all(&text, "");
    let text = text.replace("&nbsp;", " ");
    ANKI_FURIGANA.replace_all(&text, "${1}").trim().to_string()
}
