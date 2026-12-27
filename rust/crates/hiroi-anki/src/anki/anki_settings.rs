//! Port of the Kotlin core's `anki/AnkiSettings.kt`.
//!
//! Kotlin's `openAnkiDroid` lambda is the argument of [AnkiSettings::client], which gives an
//! [AnkiClient]: AnkiConnect or the AnkiDroid the platform opens (AnkiBackend's async methods
//! make it no trait object, so the two are an enum).

use std::collections::HashSet;
use std::io;
use std::ops::RangeInclusive;

use indexmap::IndexMap;

use crate::anki::anki_backend::{AnkiBackend, NewNote, Note};
use crate::anki::card_format::CardFormat;
use crate::anki::example_sentences;
use crate::conjugation_table;
use crate::settings::key_value_store::KeyValueStore;

/// How many examples of each source a list of them has, unless chosen otherwise, and how many it can have
pub const EXAMPLES_PER_SOURCE: i32 = 2;
pub const EXAMPLES_PER_SOURCES: RangeInclusive<i32> = 1..=5;

/// AnkiConnect Android on the same phone; desktop Anki's AnkiConnect uses the same port
pub const DEFAULT_URL: &str = "http://127.0.0.1:8765";

pub const SCREENSHOT_FORMATS: [&str; 4] = ["webp", "webp-lossless", "png", "jpeg"];

/// The formats that have a quality
pub const LOSSY_SCREENSHOT_FORMATS: [&str; 2] = ["webp", "jpeg"];

pub const BACKENDS: [&str; 2] = ["ankiconnect", "ankidroid"];

/// Where to find Anki and which deck/field holds the words. Lookups check Anki once both are chosen.
pub struct AnkiSettings<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> AnkiSettings<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        AnkiSettings { prefs }
    }

    fn put_string(&self, key: &str, value: &str) {
        self.prefs.edit().put_string(key, Some(value)).apply()
    }

    /// How Hiroi reaches Anki: "ankiconnect" ([AnkiSettings::url]) or "ankidroid" (AnkiDroid on this phone, directly).
    pub fn backend(&self) -> String {
        self.prefs.get_string("backend", None).filter(|b| BACKENDS.contains(&b.as_str())).unwrap_or_else(|| "ankiconnect".to_string())
    }

    pub fn set_backend(&self, value: &str) {
        self.put_string("backend", value)
    }

    pub fn anki_droid(&self) -> bool {
        self.backend() == "ankidroid"
    }

    /// Which Anki the marks' cached notes came from: they're read again for another.
    pub fn source(&self) -> String {
        if self.anki_droid() { "ankidroid".to_string() } else { self.url() }
    }

    pub fn url(&self) -> String {
        self.prefs.get_string("url", None).filter(|u| !u.trim().is_empty()).unwrap_or_else(|| DEFAULT_URL.to_string())
    }

    pub fn set_url(&self, value: &str) {
        self.put_string("url", value.trim())
    }

    pub fn api_key(&self) -> String {
        self.prefs.get_string("key", None).unwrap_or_default()
    }

    pub fn set_api_key(&self, value: &str) {
        self.put_string("key", value.trim())
    }

    pub fn deck(&self) -> String {
        self.prefs.get_string("deck", None).unwrap_or_default()
    }

    pub fn set_deck(&self, value: &str) {
        self.put_string("deck", value)
    }

    pub fn field(&self) -> String {
        self.prefs.get_string("field", None).unwrap_or_default()
    }

    pub fn set_field(&self, value: &str) {
        self.put_string("field", value)
    }

    pub fn enabled(&self) -> bool {
        !self.deck().is_empty() && !self.field().is_empty()
    }

    /// How cards made from the overlay look (see CardFormat).
    pub fn card_format(&self) -> CardFormat {
        self.prefs.get_string("card_format", None).and_then(|json| CardFormat::from_json(&json).ok()).unwrap_or_default()
    }

    pub fn set_card_format(&self, value: &CardFormat) {
        self.put_string("card_format", &value.to_json())
    }

    /// Yomitan's Anki card templates (Handlebars) the fields are rendered with; None for Yomitan's default ones.
    pub fn field_templates(&self) -> Option<String> {
        self.prefs.get_string("field_templates", None)
    }

    pub fn set_field_templates(&self, value: Option<&str>) {
        self.prefs.edit().put_string("field_templates", value).apply()
    }

    /// Yomitan's "compact" glossary layout: {glossary} without the list around single definitions' entries.
    pub fn compact_glossaries(&self) -> bool {
        self.prefs.get_boolean("compact_glossaries", false)
    }

    pub fn set_compact_glossaries(&self, value: bool) {
        self.prefs.edit().put_boolean("compact_glossaries", value).apply()
    }

    /// Yomitan's "compact tags": a definition's tags left out where they repeat the previous definition's.
    pub fn compact_tags(&self) -> bool {
        self.prefs.get_boolean("compact_tags", false)
    }

    pub fn set_compact_tags(&self, value: bool) {
        self.prefs.edit().put_boolean("compact_tags", value).apply()
    }

    /// Whether a long-pressed ＋ Anki's dialog opens with More open, as it was left
    pub fn card_edits_open(&self) -> bool {
        self.prefs.get_boolean("card_edits_open", false)
    }

    pub fn set_card_edits_open(&self, value: bool) {
        self.prefs.edit().put_boolean("card_edits_open", value).apply()
    }

    /// Fill {audio} with word audio from JapanesePod101, as Yomitan's default audio source does.
    pub fn word_audio(&self) -> bool {
        self.prefs.get_boolean("word_audio", true)
    }

    pub fn set_word_audio(&self, value: bool) {
        self.prefs.edit().put_boolean("word_audio", value).apply()
    }

    /// How {screenshot} is stored: "png" or "jpeg" as Yomitan's screenshot format, or "webp" (lossy) or "webp-lossless"
    pub fn screenshot_format(&self) -> String {
        self.prefs
            .get_string("screenshot_format", None)
            .filter(|f| SCREENSHOT_FORMATS.contains(&f.as_str()))
            .unwrap_or_else(|| "webp".to_string())
    }

    pub fn set_screenshot_format(&self, value: &str) {
        self.put_string("screenshot_format", value)
    }

    /// JPEG or lossy WebP quality, 0–100 (Yomitan's default is 92)
    pub fn screenshot_quality(&self) -> i32 {
        self.prefs.get_int("screenshot_quality", 92)
    }

    pub fn set_screenshot_quality(&self, value: i32) {
        self.prefs.edit().put_int("screenshot_quality", value.clamp(0, 100)).apply()
    }

    /// Take the dictionaries' stylesheets out of new cards and keep them in Hiroi, to add to the
    /// note type's Styling once (NoteTypeStyles), as anki-yomitan-css-dedup does for old notes.
    pub fn dedup_styles(&self) -> bool {
        self.prefs.get_boolean("dedup_styles", false)
    }

    pub fn set_dedup_styles(&self, value: bool) {
        self.prefs.edit().put_boolean("dedup_styles", value).apply()
    }

    /// With [AnkiSettings::dedup_styles], Hiroi puts the stylesheets into the card format's note type's Styling
    /// itself whenever they change. Desktop Anki and AnkiDroid (directly) can; AnkiConnect Android can't.
    pub fn update_note_type_css(&self) -> bool {
        self.prefs.get_boolean("update_note_type_css", false)
    }

    pub fn set_update_note_type_css(&self, value: bool) {
        self.prefs.edit().put_boolean("update_note_type_css", value).apply()
    }

    /// The sources {example-sentence} takes the first example of, in this order (ExampleSentences)
    pub fn example_sources(&self) -> Vec<String> {
        match self.prefs.get_string("example_sources", None) {
            Some(text) => text.split(',').filter(|s| example_sentences::SOURCES.contains(s)).map(str::to_string).collect(),
            None => example_sentences::SOURCES.iter().map(|s| s.to_string()).collect(),
        }
    }

    pub fn set_example_sources(&self, value: &[String]) {
        self.put_string("example_sources", &value.join(","))
    }

    /// How many examples of each source a list of them has ({tatoeba-sentences}, {example-sentences}), [EXAMPLES_PER_SOURCES]
    pub fn examples_per_source(&self) -> i32 {
        self.prefs.get_int("examples_per_source", EXAMPLES_PER_SOURCE).clamp(*EXAMPLES_PER_SOURCES.start(), *EXAMPLES_PER_SOURCES.end())
    }

    pub fn set_examples_per_source(&self, value: i32) {
        self.prefs.edit().put_int("examples_per_source", value.clamp(*EXAMPLES_PER_SOURCES.start(), *EXAMPLES_PER_SOURCES.end())).apply()
    }

    /// The rows {conjugations} puts on cards ([conjugation_table::CARD_ROWS]'s keys); [conjugation_table::CARD_DEFAULT] until chosen
    pub fn conjugation_card_rows(&self) -> HashSet<String> {
        match self.prefs.get_string("conjugation_card_rows", None) {
            Some(text) => text.split('\n').filter(|s| !s.is_empty()).map(str::to_string).collect(),
            None => conjugation_table::CARD_DEFAULT.clone(),
        }
    }

    /// Kept in the order given (Kotlin's set keeps its order)
    pub fn set_conjugation_card_rows(&self, value: &[String]) {
        self.put_string("conjugation_card_rows", &value.join("\n"))
    }

    /// AnkiConnect at [AnkiSettings::url] with [AnkiSettings::api_key]; `timeout` how long an answer may take (Kotlin's 3000 ms by default)
    #[cfg(feature = "net")]
    pub fn anki_connect(
        &self,
        timeout: std::time::Duration,
    ) -> crate::anki::anki_connect::AnkiConnect<crate::anki::anki_connect::HttpTransport> {
        let key = self.api_key();
        crate::anki::anki_connect::AnkiConnect::new(&self.url(), (!key.is_empty()).then_some(key.as_str()), timeout)
    }

    /// The Anki to ask: AnkiDroid (`open_anki_droid`, which errs where there's none) or AnkiConnect.
    /// `timeout`: for AnkiConnect; AnkiDroid's own API has none.
    #[cfg(feature = "net")]
    pub fn client<D: AnkiBackend>(
        &self,
        timeout: std::time::Duration,
        open_anki_droid: impl FnOnce() -> io::Result<D>,
    ) -> io::Result<AnkiClient<crate::anki::anki_connect::AnkiConnect<crate::anki::anki_connect::HttpTransport>, D>> {
        Ok(if self.anki_droid() { AnkiClient::AnkiDroid(open_anki_droid()?) } else { AnkiClient::AnkiConnect(self.anki_connect(timeout)) })
    }
}

/// What [AnkiSettings::client] gives: AnkiConnect (`C`) or AnkiDroid (`D`), asked alike
pub enum AnkiClient<C, D> {
    AnkiConnect(C),
    AnkiDroid(D),
}

/// Calls the same method on whichever it is
macro_rules! either {
    ($self:ident, $b:ident => $call:expr) => {
        match $self {
            AnkiClient::AnkiConnect($b) => $call.await,
            AnkiClient::AnkiDroid($b) => $call.await,
        }
    };
}

impl<C: AnkiBackend, D: AnkiBackend> AnkiBackend for AnkiClient<C, D> {
    async fn deck_names(&self) -> io::Result<Vec<String>> {
        either!(self, b => b.deck_names())
    }

    async fn model_names(&self) -> io::Result<Vec<String>> {
        either!(self, b => b.model_names())
    }

    async fn model_field_names(&self, model: &str) -> io::Result<Vec<String>> {
        either!(self, b => b.model_field_names(model))
    }

    async fn can_add_notes(&self, notes: &[NewNote]) -> io::Result<Vec<bool>> {
        either!(self, b => b.can_add_notes(notes))
    }

    async fn can_add_note(&self, note: &NewNote) -> io::Result<bool> {
        either!(self, b => b.can_add_note(note))
    }

    async fn duplicate_notes(&self, notes: &[NewNote], search: impl Fn(&NewNote) -> String + Send + Sync) -> io::Result<Vec<Vec<i64>>> {
        either!(self, b => b.duplicate_notes(notes, search))
    }

    async fn add_note(&self, note: &NewNote) -> io::Result<i64> {
        either!(self, b => b.add_note(note))
    }

    async fn update_note_fields(&self, id: i64, fields: &IndexMap<String, String>) -> io::Result<()> {
        either!(self, b => b.update_note_fields(id, fields))
    }

    async fn replace_note_tags(&self, id: i64, tags: &[String]) -> io::Result<()> {
        either!(self, b => b.replace_note_tags(id, tags))
    }

    async fn change_deck(&self, id: i64, deck: &str) -> io::Result<()> {
        either!(self, b => b.change_deck(id, deck))
    }

    async fn store_media_file(&self, name: &str, data: &[u8]) -> io::Result<String> {
        either!(self, b => b.store_media_file(name, data))
    }

    async fn find_notes(&self, query: &str) -> io::Result<Vec<i64>> {
        either!(self, b => b.find_notes(query))
    }

    async fn notes_info_in_batches(&self, ids: &[i64], batch: usize) -> io::Result<Vec<Note>> {
        either!(self, b => b.notes_info_in_batches(ids, batch))
    }

    async fn notes_info(&self, ids: &[i64]) -> io::Result<Vec<Note>> {
        either!(self, b => b.notes_info(ids))
    }

    async fn notes_mod_time(&self, ids: &[i64]) -> io::Result<Option<IndexMap<i64, i64>>> {
        either!(self, b => b.notes_mod_time(ids))
    }

    async fn gui_browse(&self, query: &str) -> io::Result<()> {
        either!(self, b => b.gui_browse(query))
    }

    async fn model_styling(&self, model: &str) -> io::Result<String> {
        either!(self, b => b.model_styling(model))
    }

    async fn update_model_styling(&self, model: &str, css: &str) -> io::Result<()> {
        either!(self, b => b.update_model_styling(model, css))
    }

    async fn field_names(&self, deck: &str) -> io::Result<Vec<String>> {
        either!(self, b => b.field_names(deck))
    }

    async fn notes_in_deck(&self, deck: &str, field: &str, words: &[String]) -> io::Result<IndexMap<String, Vec<i64>>> {
        either!(self, b => b.notes_in_deck(deck, field, words))
    }
}

#[cfg(test)]
#[path = "anki_settings_tests.rs"]
mod tests;
