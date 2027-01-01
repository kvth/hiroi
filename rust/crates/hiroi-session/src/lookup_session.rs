//! Port of the Kotlin core's `LookupSession.kt`.
//!
//! Threads: Kotlin's single-thread executors (the lookups, the cards, Anki, audio, the card
//! dialog's requests) are workers, each a tokio task draining its queue in order, on the
//! runtime whose [Handle] the session is given; the example sentences' pool of three is tasks
//! three at a time. CPU work (lookups, pages, words with, strokes) runs in `spawn_blocking`.
//! What Kotlin runs "on the main thread" goes through [LookupHost::on_main], as there; the
//! session's own methods are meant to be called on that thread too (they're thread-safe all the
//! same: the session's state is behind mutexes, never held while the host is called).
//!
//! Calls that wait for the user ([LookupHost::choose], [LookupHost::edit_text],
//! [LookupHost::edit_card]) take a boxed `FnOnce` the host calls on its main thread once there's
//! an answer (never, if the user cancels), as Kotlin's callbacks: that maps onto a GTK signal
//! handler and onto a JNI call back from Android's dialog alike.
//!
//! Texts the results page gets ([LookupHost::run_script]) are the Kotlin's, strings quoted as
//! org.json's `JSONObject.quote`; offsets the page sends (`lookUpIn`'s) are UTF-16 indices,
//! turned into char indices here.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::{Duration, Instant};

use indexmap::{IndexMap, IndexSet};
use regex::Regex;
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::anki::anki_backend::AnkiBackend;
use crate::anki::anki_connect::base64;
use crate::anki::anki_settings::AnkiSettings;
use crate::anki::card_creator::{
    self, AddResult, BoxFuture, CardCreator, CardData, DEFAULT_EXAMPLES, Examples, LocalDateTime, NoteRenderer, Screenshots,
};
use crate::anki::card_edits::{CardEditing, CardEdits, Duplicate, WordNote, context_key};
use crate::anki::card_format::CardFormat;
use crate::anki::example_corpus;
use crate::anki::example_sentences::{self, Example};
use crate::anki::furigana::{self, Segment, TermGroupLike, html};
use crate::anki::marked_glossary::{self, Mark};
use crate::anki::yomitan_note_data;
use crate::audio::audio_settings::AudioSettings;
use crate::audio::word_audio::{AudioInfo, AudioSource, WordAudio};
use crate::org_json::quote;
use crate::dictionary::dictionary_db::DictionaryDb;
use crate::dictionary::dictionary_images;
use crate::dictionary::dictionary_settings::DictionarySettings;
use crate::dictionary::translator::{DictionaryStore, Headword, LookupResult, SectionTitles, TermGroup, Translator, Wildcard, WordsWith};
use crate::dictionary::yomitan::KanjiEntry;
use crate::japanese::kanji_parts::KanjiParts;
use crate::kanji_cards;
use crate::japanese::kanji_strokes::KanjiStrokes;
use crate::page_markup::{PageMarkup, page_address};
use crate::results_html::{AnkiStatus, Colors, CorpusSide, Frequencies, PageOptions, ResultsHtml, Tabs, WordRule};
use crate::org_json::{coerce_int, opt_bool, opt_int, opt_string};
use crate::settings::key_value_store::KeyValueStore;
use crate::stats::lookup_history::{LookupHistory, Zone, now_millis};
use crate::stats::word_comments::WordComments;
use crate::text_index::utf16_to_char;
use crate::translation::online_translation::Http;

// ---- What a lookup came to --------------------------------------------------------------------

/// What a lookup came to: a [Lookup::Message] to show instead of results, or results [Lookup::Found]
#[derive(Clone)]
pub enum Lookup {
    Message(String),
    Found(Arc<Found>),
}

impl fmt::Debug for Lookup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Lookup::Message(text) => f.debug_tuple("Message").field(text).finish(),
            Lookup::Found(found) => f.debug_tuple("Found").field(&found.text).finish(),
        }
    }
}

/// Results found (Kotlin's `Lookup.Found`). `text` is the text the lookup ran on (for a card's
/// sentence), `script` what shows the results in the page (their beginning: the rest is added
/// once it shows) and `styles` the dictionaries whose styles it has. `page`: what the web page the
/// text is from said about it (its furigana, links and section), for cards. What changes as the
/// results are shown, Anki answers and cards are added is in [Found::state]. Results are told
/// apart by identity ([Arc::ptr_eq]), as Kotlin's `===`.
pub struct Found {
    pub result: Arc<LookupResult>,
    pub text: String,
    pub script: String,
    pub styles: HashSet<String>,
    pub page: PageMarkup,
    /// The kanji of the first result's word that have a card ([kanji_cards::characters]), for the word in short
    pub card_kanji: Vec<String>,
    /// The mark rule the first result's word is in, as its Anki tag has it ([LookupHost::word_rule]), for the word in short
    pub rule: Option<WordRule>,
    state: Mutex<FoundState>,
}

/// What changes about [Found] results (Kotlin's mutable members of `Lookup.Found`)
#[derive(Clone, Default)]
pub struct FoundState {
    /// Each result's Anki notes (by index), known once Anki was asked and growing as cards are added
    pub notes: BTreeMap<usize, Vec<i64>>,
    /// Each result's existing notes with the same first field (Yomitan's duplicate check), by index
    pub duplicates: BTreeMap<usize, Vec<i64>>,
    /// With a [CardFormat::context], each result's notes with the same first field and their
    /// contexts, by index: those without one are its `duplicates`, the rest its other senses
    pub contexts: BTreeMap<usize, IndexMap<i64, String>>,
    /// Those of `duplicates` whose cards are all new, not studied yet: a card can replace them
    pub unstudied: HashSet<i64>,
    /// Anki's answers, asked for as soon as the words are found, while the page is made: the
    /// notes each result would duplicate (None if the check failed), and which words have a note
    /// in the deck. None where Anki isn't asked.
    pub duplicate_check: Option<Arc<Pending<Option<Duplicates>>>>,
    pub deck_check: Option<Arc<Pending<Option<AnkiStatus>>>>,
    /// Whether the page has the duplicate check's answer (its card buttons wait for it), and the deck check's
    pub cards_checked: bool,
    pub deck_status: Option<AnkiStatus>,
    /// The recording chosen in a result's audio menu, by index: what its card's {audio} gets
    pub audio: HashMap<usize, AudioInfo>,
    /// The cards being added, by index: set to cancel one (its button tapped again)
    pub adding: HashMap<usize, Arc<AtomicBool>>,
    /// The script with the rest of the results (made after the first part shows), its
    /// dictionaries' styles, and whether the page has it: not if a lookup from a definition
    /// showed in its place first, until [LookupSession::back] brings these results back
    pub rest: Option<String>,
    pub rest_styles: HashSet<String>,
    pub rest_shown: bool,
}

impl Found {
    fn new(result: Arc<LookupResult>, text: String, script: String, styles: HashSet<String>, page: PageMarkup, card_kanji: Vec<String>, rule: Option<WordRule>) -> Self {
        Found {
            result,
            text,
            script,
            styles,
            page,
            card_kanji,
            rule,
            state: Mutex::new(FoundState::default()),
        }
    }

    /// What changed about these results (lock it briefly: the session locks it too)
    pub fn state(&self) -> MutexGuard<'_, FoundState> {
        lock(&self.state)
    }

    fn snapshot(&self) -> FoundState {
        self.state().clone()
    }
}

/// An answer that comes later, as Kotlin's `CompletableFuture` here: [Pending::then] runs an
/// action with it once it's there (at once if it is), [Pending::wait] waits for it on a thread
/// that may block, [Pending::value] in async code.
pub struct Pending<T> {
    state: Mutex<PendingState<T>>,
    changed: Condvar,
}

type Then<T> = Box<dyn FnOnce(&T) + Send>;

enum PendingState<T> {
    Waiting(Vec<Then<T>>),
    Done(T),
}

impl<T: Clone + Send + 'static> Pending<T> {
    fn new() -> Arc<Self> {
        Arc::new(Pending {
            state: Mutex::new(PendingState::Waiting(Vec::new())),
            changed: Condvar::new(),
        })
    }

    fn complete(&self, value: T) {
        let waiting = {
            let mut state = lock(&self.state);
            match std::mem::replace(&mut *state, PendingState::Done(value.clone())) {
                PendingState::Waiting(waiting) => waiting,
                // Answered once only: the first answer stays
                done @ PendingState::Done(_) => {
                    *state = done;
                    return;
                }
            }
        };
        self.changed.notify_all();
        for action in waiting {
            action(&value);
        }
    }

    /// Runs `action` with the answer once it's there, on the thread that gives it, or at once
    pub fn then(&self, action: impl FnOnce(&T) + Send + 'static) {
        let mut state = lock(&self.state);
        match &mut *state {
            PendingState::Waiting(waiting) => waiting.push(Box::new(action)),
            PendingState::Done(value) => {
                let value = value.clone();
                drop(state);
                action(&value);
            }
        }
    }

    /// The answer, if it's there
    pub fn get(&self) -> Option<T> {
        match &*lock(&self.state) {
            PendingState::Done(value) => Some(value.clone()),
            PendingState::Waiting(_) => None,
        }
    }

    /// The answer, waiting up to `timeout` for it (blocks the thread); None if it didn't come by then
    pub fn wait(&self, timeout: Duration) -> Option<T> {
        let until = Instant::now() + timeout;
        let mut state = lock(&self.state);
        loop {
            if let PendingState::Done(value) = &*state {
                return Some(value.clone());
            }
            let left = until.checked_duration_since(Instant::now())?;
            state = self.changed.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// The answer, once it's there; None if it never comes (its worker was stopped)
    pub async fn value(&self) -> Option<T> {
        let (tx, rx) = oneshot::channel();
        self.then(move |value| {
            let _ = tx.send(value.clone());
        });
        rx.await.ok()
    }
}

/// The texts a [LookupSession] shows, which the platform has in the user's language;
/// [LookupHost::text] gives each one. [LookupText::name] is the Kotlin constant's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LookupText {
    SearchPreparingSuffix,
    /// The Japanese word Latin letters spell (an argument)
    SectionJapanese,
    SectionMeaning,
    /// What was meant, perhaps (an argument)
    SectionDidYouMean,
    /// The text the words start with (an argument)
    SectionCompletions,
    /// The text typed, which is a word too, and the words it starts (an argument)
    SectionTypedAndCompletions,
    NoMatch,
    SearchMeaningUnavailable,
    NoDictionaries,
    NoEnabledDictionaries,
    NotJapanese,
    /// Why (an argument)
    LookupFailed,
    AudioNoTts,
    /// A source that has no recording (an argument)
    AudioMenuNone,
    /// The word (an argument)
    AudioMenuTitle,
    AnkiInDeck,
    /// Why (an argument)
    AnkiUnreachable,
    AnkiDuplicate,
    AnkiOverwrite,
    AnkiAddAgain,
    /// How many notes (an argument)
    AnkiOpenNotes,
    AnkiContextOne,
    /// How many contexts (an argument)
    AnkiContexts,
    /// The contexts, a line each (an argument)
    AnkiContextsDetails,
    AnkiNoContext,
    /// The word's other forms in Anki (an argument)
    AnkiOtherForms,
    AnkiOpen,
    AnkiOverwriting,
    AnkiReplace,
    AnkiReplacing,
    AnkiReplaced,
    AnkiAdding,
    /// The templates that failed (an argument)
    AnkiTemplateErrors,
    /// Why (an argument)
    DedupUpdateFailedToast,
    /// The note type (an argument)
    DedupUpdatedToast,
    DedupChangedToast,
    AnkiOverwritten,
    AnkiAdded,
    AnkiAdd,
    /// Why (an argument)
    AnkiAddFailed,
    /// The word, and how adding its card went (arguments)
    AnkiCardOf,
    /// The word (an argument)
    CommentTitle,
    CommentHint,
}

impl LookupText {
    /// The Kotlin enum constant's name ("ANKI_ADDED"), which Android's resources are found by
    pub fn name(self) -> &'static str {
        match self {
            LookupText::SearchPreparingSuffix => "SEARCH_PREPARING_SUFFIX",
            LookupText::SectionJapanese => "SECTION_JAPANESE",
            LookupText::SectionMeaning => "SECTION_MEANING",
            LookupText::SectionDidYouMean => "SECTION_DID_YOU_MEAN",
            LookupText::SectionCompletions => "SECTION_COMPLETIONS",
            LookupText::SectionTypedAndCompletions => "SECTION_TYPED_AND_COMPLETIONS",
            LookupText::NoMatch => "NO_MATCH",
            LookupText::SearchMeaningUnavailable => "SEARCH_MEANING_UNAVAILABLE",
            LookupText::NoDictionaries => "NO_DICTIONARIES",
            LookupText::NoEnabledDictionaries => "NO_ENABLED_DICTIONARIES",
            LookupText::NotJapanese => "NOT_JAPANESE",
            LookupText::LookupFailed => "LOOKUP_FAILED",
            LookupText::AudioNoTts => "AUDIO_NO_TTS",
            LookupText::AudioMenuNone => "AUDIO_MENU_NONE",
            LookupText::AudioMenuTitle => "AUDIO_MENU_TITLE",
            LookupText::AnkiInDeck => "ANKI_IN_DECK",
            LookupText::AnkiUnreachable => "ANKI_UNREACHABLE",
            LookupText::AnkiDuplicate => "ANKI_DUPLICATE",
            LookupText::AnkiOverwrite => "ANKI_OVERWRITE",
            LookupText::AnkiAddAgain => "ANKI_ADD_AGAIN",
            LookupText::AnkiOpenNotes => "ANKI_OPEN_NOTES",
            LookupText::AnkiContextOne => "ANKI_CONTEXT_ONE",
            LookupText::AnkiContexts => "ANKI_CONTEXTS",
            LookupText::AnkiContextsDetails => "ANKI_CONTEXTS_DETAILS",
            LookupText::AnkiNoContext => "ANKI_NO_CONTEXT",
            LookupText::AnkiOtherForms => "ANKI_OTHER_FORMS",
            LookupText::AnkiOpen => "ANKI_OPEN",
            LookupText::AnkiOverwriting => "ANKI_OVERWRITING",
            LookupText::AnkiReplace => "ANKI_REPLACE",
            LookupText::AnkiReplacing => "ANKI_REPLACING",
            LookupText::AnkiReplaced => "ANKI_REPLACED",
            LookupText::AnkiAdding => "ANKI_ADDING",
            LookupText::AnkiTemplateErrors => "ANKI_TEMPLATE_ERRORS",
            LookupText::DedupUpdateFailedToast => "DEDUP_UPDATE_FAILED_TOAST",
            LookupText::DedupUpdatedToast => "DEDUP_UPDATED_TOAST",
            LookupText::DedupChangedToast => "DEDUP_CHANGED_TOAST",
            LookupText::AnkiOverwritten => "ANKI_OVERWRITTEN",
            LookupText::AnkiAdded => "ANKI_ADDED",
            LookupText::AnkiAdd => "ANKI_ADD",
            LookupText::AnkiAddFailed => "ANKI_ADD_FAILED",
            LookupText::AnkiCardOf => "ANKI_CARD_OF",
            LookupText::CommentTitle => "COMMENT_TITLE",
            LookupText::CommentHint => "COMMENT_HINT",
        }
    }
}

/// An argument of a [LookupText] (Kotlin's `vararg args: Any`): text, or a number (Android's
/// `%d`). Shown as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextArg {
    Text(String),
    Number(i64),
}

impl fmt::Display for TextArg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextArg::Text(text) => f.write_str(text),
            TextArg::Number(n) => write!(f, "{n}"),
        }
    }
}

impl From<&str> for TextArg {
    fn from(text: &str) -> Self {
        TextArg::Text(text.to_string())
    }
}

impl From<String> for TextArg {
    fn from(text: String) -> Self {
        TextArg::Text(text)
    }
}

impl From<usize> for TextArg {
    fn from(n: usize) -> Self {
        TextArg::Number(n as i64)
    }
}

// ---- The platform ------------------------------------------------------------------------------

/// What runs on the host's main thread
pub type MainAction = Box<dyn FnOnce() + Send>;

/// Makes cards and asks Anki about a lookup's words (Kotlin's `CardCreator` as the session uses
/// it): every [CardCreator] is one. Dyn-compatible, so a host gives whichever it builds.
pub trait Cards: Send + Sync {
    /// [CardCreator::notes_of]
    fn notes_of<'s>(&'s self, terms: &'s [TermGroup]) -> BoxFuture<'s, io::Result<Vec<IndexMap<i64, String>>>>;

    /// [CardCreator::studied]
    fn studied<'s>(&'s self, ids: &'s [i64]) -> BoxFuture<'s, io::Result<IndexSet<i64>>>;

    /// [CardCreator::duplicates]
    fn duplicates<'s>(&'s self, terms: &'s [TermGroup], context: &'s str) -> BoxFuture<'s, io::Result<Vec<Vec<i64>>>>;

    /// [CardCreator::word_notes]
    fn word_notes<'s>(&'s self, term: &'s TermGroup) -> BoxFuture<'s, io::Result<Vec<WordNote>>>;

    /// [CardCreator::add_with]
    fn add<'s, 'd: 's>(
        &'s self,
        data: &'s mut CardData<'d>,
        screenshots: &'s Screenshots,
        cancelled: &'s (dyn Fn() -> bool + Sync),
        allow_duplicate: bool,
    ) -> BoxFuture<'s, Result<AddResult, card_creator::Error>>;

    /// [CardCreator::overwrite_with]
    fn overwrite<'s, 'd: 's>(
        &'s self,
        id: i64,
        data: &'s mut CardData<'d>,
        screenshots: &'s Screenshots,
        cancelled: &'s (dyn Fn() -> bool + Sync),
        replace: bool,
    ) -> BoxFuture<'s, Result<AddResult, card_creator::Error>>;
}

impl<A: std::ops::Deref<Target: AnkiBackend> + Send + Sync, R: NoteRenderer, H: Http> Cards for CardCreator<'_, A, R, H> {
    fn notes_of<'s>(&'s self, terms: &'s [TermGroup]) -> BoxFuture<'s, io::Result<Vec<IndexMap<i64, String>>>> {
        Box::pin(CardCreator::notes_of(self, terms))
    }

    fn studied<'s>(&'s self, ids: &'s [i64]) -> BoxFuture<'s, io::Result<IndexSet<i64>>> {
        Box::pin(CardCreator::studied(self, ids))
    }

    fn duplicates<'s>(&'s self, terms: &'s [TermGroup], context: &'s str) -> BoxFuture<'s, io::Result<Vec<Vec<i64>>>> {
        Box::pin(CardCreator::duplicates(self, terms, context))
    }

    fn word_notes<'s>(&'s self, term: &'s TermGroup) -> BoxFuture<'s, io::Result<Vec<WordNote>>> {
        Box::pin(CardCreator::word_notes(self, term))
    }

    fn add<'s, 'd: 's>(
        &'s self,
        data: &'s mut CardData<'d>,
        screenshots: &'s Screenshots,
        cancelled: &'s (dyn Fn() -> bool + Sync),
        allow_duplicate: bool,
    ) -> BoxFuture<'s, Result<AddResult, card_creator::Error>> {
        Box::pin(self.add_with(data, screenshots, cancelled, allow_duplicate))
    }

    fn overwrite<'s, 'd: 's>(
        &'s self,
        id: i64,
        data: &'s mut CardData<'d>,
        screenshots: &'s Screenshots,
        cancelled: &'s (dyn Fn() -> bool + Sync),
        replace: bool,
    ) -> BoxFuture<'s, Result<AddResult, card_creator::Error>> {
        Box::pin(self.overwrite_with(id, data, screenshots, cancelled, replace))
    }
}

/// What the session asks Anki itself (Kotlin's `anki.client()`): every [AnkiBackend] is one
pub trait AnkiAsk: Send + Sync {
    fn notes_in_deck<'s>(
        &'s self,
        deck: &'s str,
        field: &'s str,
        words: &'s [String],
    ) -> BoxFuture<'s, io::Result<IndexMap<String, Vec<i64>>>>;

    fn deck_names(&self) -> BoxFuture<'_, io::Result<Vec<String>>>;

    fn gui_browse<'s>(&'s self, query: &'s str) -> BoxFuture<'s, io::Result<()>>;
}

impl<B: AnkiBackend> AnkiAsk for B {
    fn notes_in_deck<'s>(
        &'s self,
        deck: &'s str,
        field: &'s str,
        words: &'s [String],
    ) -> BoxFuture<'s, io::Result<IndexMap<String, Vec<i64>>>> {
        Box::pin(AnkiBackend::notes_in_deck(self, deck, field, words))
    }

    fn deck_names(&self) -> BoxFuture<'_, io::Result<Vec<String>>> {
        Box::pin(AnkiBackend::deck_names(self))
    }

    fn gui_browse<'s>(&'s self, query: &'s str) -> BoxFuture<'s, io::Result<()>> {
        Box::pin(AnkiBackend::gui_browse(self, query))
    }
}

/// Where a word's recordings come from (Kotlin's `WordAudio` as the session uses it): every [WordAudio] is one
pub trait WordRecordings: Send + Sync {
    /// [WordAudio::infos]
    fn infos<'s>(&'s self, source: &'s AudioSource, term: &'s str, reading: &'s str) -> BoxFuture<'s, Vec<AudioInfo>>;

    /// [WordAudio::download]
    fn download<'s>(&'s self, info: &'s AudioInfo) -> BoxFuture<'s, Option<Vec<u8>>>;
}

impl<H: Http> WordRecordings for WordAudio<H> {
    fn infos<'s>(&'s self, source: &'s AudioSource, term: &'s str, reading: &'s str) -> BoxFuture<'s, Vec<AudioInfo>> {
        Box::pin(WordAudio::infos(self, source, term, reading))
    }

    fn download<'s>(&'s self, info: &'s AudioInfo) -> BoxFuture<'s, Option<Vec<u8>>> {
        Box::pin(WordAudio::download(self, info))
    }
}

/// What a [LookupSession] needs of the platform it runs on: the results page it fills, its main
/// thread, its texts, sound, Anki and what a card is made from. It's called from the session's
/// workers too, so it's `Send + Sync`; what Kotlin calls on the main thread is called inside
/// [LookupHost::on_main] (or from the session's own methods, which run there).
pub trait LookupHost: Send + Sync + 'static {
    /// Runs `action` on the main thread, unless the window the results are in is gone by then
    fn on_main(&self, action: MainAction);

    /// Runs `action` on the main thread, or `gone` if the window the results are in is closing or gone by then
    fn on_main_or(&self, action: MainAction, gone: MainAction);

    /// Runs `script` on the results page ([ResultsHtml::shell]), once it's loaded
    fn run_script(&self, script: &str);

    fn text(&self, text: LookupText, args: &[TextArg]) -> String;

    /// Shows `text` briefly, over the results
    fn toast(&self, text: &str);

    /// Shows `text` in full, over the results, until it's dismissed: for what a toast would cut off (it shows two lines)
    fn message(&self, text: &str);

    /// Shows `text` briefly, over whatever is on screen: for what's done after the results are closed
    fn notice(&self, text: &str);

    /// A line for the log: what happened, or with `error` what went wrong (Kotlin's Throwable, as its message)
    fn log(&self, message: &str, error: Option<&str>);

    /// The title of what the text is from, for {document-title}
    fn document_title(&self) -> String;

    /// The text selected where the word was looked up, for {popup-selection-text}
    fn selection(&self) -> String;

    /// The address of the page the text is from, for {url}; empty if it isn't from one
    fn page_url(&self) -> String;

    /// Where a video was when the text was read, as its player showed it, for {playback-time}; empty without one
    fn playback_time(&self) -> String;

    /// The version of Hiroi and the commit it was built from, for {hiroi-version}
    fn hiroi_version(&self) -> String;

    /// The screenshot for {screenshot}, {screenshot-region} and {screenshot-picture}; nones without one
    fn screenshots(&self) -> Screenshots;

    /// Translates `sentence`, for {sentence-translation} and the card's dialog; the reason when it can't
    fn translate(&self, sentence: String) -> BoxFuture<'static, Result<String, String>>;

    /// Makes cards with the user's card format and Anki, with `clipboard` for {clipboard-text};
    /// an error if there's no Anki to make them with. Called off the main thread.
    fn card_creator(&self, clipboard: Option<String>) -> io::Result<Box<dyn Cards + '_>>;

    /// The Anki to ask which words have notes in the deck, its decks and to show notes in its
    /// browser (Kotlin's `AnkiSettings.client()`: AnkiConnect at the settings' address, or the
    /// platform's AnkiDroid). Called off the main thread.
    fn anki_client(&self) -> io::Result<Box<dyn AnkiAsk + '_>>;

    /// The text on the clipboard, if any; on the main thread, as Android gives it only to the app in front
    fn clipboard_text(&self) -> Option<String>;

    /// Opens Anki's card browser with `query`, on the deck of `note` (one of the notes it finds),
    /// if Anki is on this device; false if it isn't. Called off the main thread (it may block).
    fn browse_in_local_anki(&self, query: &str, note: i64) -> bool;

    /// Your words in Anki with `kanji`, each with its marks' colour, the best known first; none without marks. Called off the main thread.
    fn deck_words(&self, _kanji: &str) -> Vec<(String, i32)> {
        Vec::new()
    }

    /// The rule `kanji` is coloured by on the kanji page (Mature, Learning…), its name and colour; None if none or without marks. Called off the main thread.
    fn kanji_rule(&self, _kanji: &str) -> Option<(String, i32)> {
        None
    }

    /// The mark rule `word`'s note in Anki matches first, for its Anki tag; None if none or without marks. Called off the main thread.
    fn word_rule(&self, _word: &str) -> Option<WordRule> {
        None
    }

    fn play(&self, audio: Vec<u8>, volume: i32);

    /// Says `text` with text-to-speech; `on_failure` if it can't
    fn speak(&self, text: &str, volume: i32, on_failure: MainAction);

    /// Yomitan's sound for no audio: "none", "click" or "bloop"
    fn play_fallback(&self, sound: &str, volume: i32);

    /// What audio source `source` is called
    fn audio_source_label(&self, source: &AudioSource) -> String;

    /// Offers `items` under `title`, and calls `on_chosen` (on the main thread) with the index of the one chosen
    fn choose(&self, title: &str, items: Vec<String>, on_chosen: Box<dyn FnOnce(usize) + Send>);

    /// Lets the user change `text` (several lines), with `hint` while it's empty, and calls
    /// `on_done` (on the main thread) with it if they keep it
    fn edit_text(&self, title: &str, text: &str, hint: &str, on_done: Box<dyn FnOnce(String) + Send>);

    /// Lets the user choose what a card gets (`editing`): its sentence, which starts as the one
    /// around the word, the word in bold, to cut shorter, take all of the text or correct; and under
    /// More what the card format offers (its translation, a hint, the picture, tags, fields…).
    /// Calls `on_done` (on the main thread) with what was chosen, unless they cancel.
    fn edit_card(&self, editing: CardEditing, on_done: Box<dyn FnOnce(CardEdits) + Send>);
}

/// The notes each result would duplicate ([CardCreator::duplicates]), and those of them with no
/// card studied yet; with a [CardFormat::context], each result's notes with their `contexts` too
/// ([CardCreator::notes_of]), the duplicates those without one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Duplicates {
    pub notes: Vec<Vec<i64>>,
    pub unstudied: HashSet<i64>,
    pub contexts: Vec<IndexMap<i64, String>>,
}

impl Duplicates {
    pub fn new(notes: Vec<Vec<i64>>) -> Self {
        Duplicates {
            notes,
            ..Default::default()
        }
    }
}

/// A card button that's its icon, ＋ and Anki's card (LookupSession's on_card)
pub const CARD_ADD: &str = "add";

/// A card button not shown: the word has notes, and Open in Anki shows instead
pub const CARD_IN_ANKI: &str = "dup";

/// A card button that says what it does (adding, added)
pub const CARD_TEXT: &str = "text";

/// About how many characters of definitions a results page has at first, about what the panel shows; the rest follow
const FIRST_PART: usize = 10_000;

/// How many examples of each source a result's "Examples" has to show, one by one
const OVERLAY_EXAMPLES: usize = 10;

/// How many of each group of the phone's examples a result shows at first, and adds with each "More"
const FIRST_IN_GROUP: usize = 2;
const PAGE_IN_GROUP: usize = 10;

/// How many words with a word in them a result's "Words with" shows in each line before "All ›"
const WORDS_WITH: usize = 12;

/// How many examples (and pictures) are kept as the page shows them
const EXAMPLES_KEPT: usize = 50;
const IMAGES_KEPT: usize = 20;

/// How many example sources are asked at once (Kotlin's fixed pool of three)
const EXAMPLE_THREADS: usize = 3;

// ---- Workers -----------------------------------------------------------------------------------

type Job = BoxFuture<'static, ()>;

/// Kotlin's single-thread executor: a task running the jobs sent to it one after another
struct Worker {
    queue: Mutex<Option<mpsc::UnboundedSender<Job>>>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Worker {
    fn new(handle: &Handle) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Job>();
        let task = handle.spawn(async move {
            while let Some(job) = rx.recv().await {
                // A task of its own, so that a panic ends only the job, as an exception on Kotlin's executor
                let _ = tokio::spawn(job).await;
            }
        });
        Worker {
            queue: Mutex::new(Some(tx)),
            task: Mutex::new(Some(task)),
        }
    }

    /// Runs `job` after those sent before it; nothing once the worker is shut down
    fn execute(&self, job: impl Future<Output = ()> + Send + 'static) {
        if let Some(queue) = lock(&self.queue).as_ref() {
            let _ = queue.send(Box::pin(job));
        }
    }

    /// Takes no more jobs; those sent before still run (Kotlin's `shutdown`)
    fn shutdown(&self) {
        lock(&self.queue).take();
    }

    /// Takes no more jobs and drops those waiting (Kotlin's `shutdownNow`; the job running finishes)
    fn shutdown_now(&self) {
        self.shutdown();
        if let Some(task) = lock(&self.task).take() {
            task.abort();
        }
    }

    /// Once the jobs sent before have run
    fn idle(&self) -> impl Future<Output = ()> + Send + 'static {
        let (tx, rx) = oneshot::channel::<()>();
        self.execute(async move {
            let _ = tx.send(());
        });
        async move {
            let _ = rx.await;
        }
    }
}

/// Kotlin's fixed thread pool: up to [EXAMPLE_THREADS] jobs at once
struct Pool {
    handle: Handle,
    running: Arc<Semaphore>,
    closed: Arc<AtomicBool>,
}

impl Pool {
    fn execute(&self, job: impl Future<Output = ()> + Send + 'static) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let running = self.running.clone();
        let closed = self.closed.clone();
        self.handle.spawn(async move {
            let Ok(_permit) = running.acquire_owned().await else { return };
            if !closed.load(Ordering::SeqCst) {
                job.await;
            }
        });
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn read<T: Clone>(m: &RwLock<T>) -> T {
    m.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn write<T>(m: &RwLock<T>, value: T) {
    *m.write().unwrap_or_else(|e| e.into_inner()) = value;
}

/// A panic's message, as an exception's
fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = panic.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = panic.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic".to_string()
    }
}

fn millis(since: Instant) -> u128 {
    since.elapsed().as_millis()
}

/// A map that keeps its last `max` entries, the least recently used going first (Kotlin's `lru`)
struct Lru {
    max: usize,
    map: IndexMap<String, String>,
}

impl Lru {
    fn new(max: usize) -> Self {
        Lru { max, map: IndexMap::new() }
    }

    fn get(&mut self, key: &str) -> Option<String> {
        let value = self.map.shift_remove(key)?;
        self.map.insert(key.to_string(), value.clone());
        Some(value)
    }

    fn put(&mut self, key: String, value: String) {
        self.map.shift_remove(&key);
        self.map.insert(key, value);
        while self.map.len() > self.max {
            self.map.shift_remove_index(0);
        }
    }
}

/// Java's `URI(url).host`: what's between "//" and the port, path, query or fragment; None without one
fn uri_host(url: &str) -> Option<String> {
    let rest = &url[url.find("://")? + 3..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = if host.starts_with('[') {
        &host[..host.find(']').map_or(host.len(), |i| i + 1)]
    } else {
        host.split(':').next().unwrap_or("")
    };
    (!host.is_empty()).then(|| host.to_string())
}

/// Java's `URI(url).path` (not decoded, which only the extension is wanted of): the part after the authority up to the query or fragment
fn uri_path(url: &str) -> String {
    let before = url.split(['?', '#']).next().unwrap_or("");
    match before.find("://") {
        Some(i) => {
            let rest = &before[i + 3..];
            rest.find('/').map_or(String::new(), |j| rest[j..].to_string())
        }
        None => before.split_once(':').map_or(before, |(_, p)| p).to_string(),
    }
}

// Java's \s: ASCII whitespace
static LINE_BREAKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\n\x0B\f\r]*\n[ \t\n\x0B\f\r]*").unwrap());

// ---- The session -------------------------------------------------------------------------------

/// What a [LookupSession] is made with (Kotlin's constructor's arguments): the settings are
/// read from their stores each time, as Kotlin's settings objects read theirs. `history`,
/// `comments`, `example_sentences` and `zone` have Kotlin's defaults from [SessionParts::new].
pub struct SessionParts {
    pub host: Arc<dyn LookupHost>,
    pub dictionaries: Arc<DictionaryDb>,
    /// [DictionarySettings]' store
    pub settings: Arc<dyn KeyValueStore>,
    /// [AnkiSettings]' store
    pub anki: Arc<dyn KeyValueStore>,
    /// [AudioSettings]' store
    pub audio: Arc<dyn KeyValueStore>,
    pub word_audio: Arc<dyn WordRecordings>,
    pub colors: Colors,
    /// Lookups and cards added go into it, whose counts the results show
    pub history: Option<Arc<LookupHistory>>,
    /// Each word's comment shows under it, its ✎ edits it, and its card gets it as {comment}
    pub comments: Option<Arc<WordComments>>,
    /// Finds the example sentences a result's "Examples" shows (and the cards', whose answers are reused)
    pub example_sentences: Arc<dyn Examples>,
    /// The time zone of the cards' {local-time} and the lookups tag's date (Kotlin: the system's); UTC by default
    pub zone: Zone,
}

impl SessionParts {
    /// With Kotlin's defaults: no history nor comments, example sentences from the network, UTC
    pub fn new(
        host: Arc<dyn LookupHost>,
        dictionaries: Arc<DictionaryDb>,
        settings: Arc<dyn KeyValueStore>,
        anki: Arc<dyn KeyValueStore>,
        audio: Arc<dyn KeyValueStore>,
        word_audio: Arc<dyn WordRecordings>,
        colors: Colors,
    ) -> Self {
        SessionParts {
            host,
            dictionaries,
            settings,
            anki,
            audio,
            word_audio,
            colors,
            history: None,
            comments: None,
            example_sentences: DEFAULT_EXAMPLES.clone(),
            zone: Zone::UTC,
        }
    }
}

/// A lookup's callback: called on the main thread, perhaps more than once (a message first, then the results)
type OnResult = Arc<dyn Fn(Lookup) + Send + Sync>;
type OnTileSearch = Arc<dyn Fn(&str, &str) + Send + Sync>;
type OnPractise = Arc<dyn Fn(&str) + Send + Sync>;

/// What a kanji's cue for writing practice says of it without showing it: its meanings (the first
/// kanji dictionary's that has some) and its on and kun readings
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KanjiBrief {
    pub meanings: Vec<String>,
    pub on: Vec<String>,
    pub kun: Vec<String>,
}

/// A word with a kanji, for its cue for writing practice: what it `means` in short, in the first
/// language that says so ("" if none does)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExampleWord {
    pub word: String,
    pub reading: String,
    pub means: String,
    /// Where in `reading` the kanji is read, as char indices from and to ([kanji_in_reading::find])
    pub read: Vec<(usize, usize)>,
}
type OnTabs = Arc<dyn Fn(&[(String, i32)], &str) + Send + Sync>;
type OnCard = Arc<dyn Fn(usize, &str, bool, &str, bool) + Send + Sync>;
type OnAudio = Arc<dyn Fn(usize, &str) + Send + Sync>;

/// What a [LookupSession::look_up] is told besides its text and offset (Kotlin's default
/// arguments): with a `screen` (any number that tells one screen from another) the word found
/// counts as looked up in the history, once per screen; `page`: what the web page the text is
/// from says about it (its furigana come first, and its cards get them, its link and section);
/// `until`: the word found ends there at the latest (a selection's end, a char index), the rest
/// of the text still its sentence.
#[derive(Debug, Clone, Default)]
pub struct LookUp {
    pub screen: Option<u64>,
    pub page: PageMarkup,
    pub until: Option<usize>,
}

/// The lookups' translator: all the dictionaries turned on, or those of the scope
trait Search {
    fn look_up(&self, text: &str, start: usize, until: usize) -> Option<LookupResult>;
    fn look_up_completing(&self, text: &str, start: usize, title: &dyn Fn(&str, bool) -> String) -> Option<LookupResult>;
    fn look_up_word(&self, expression: &str, reading: Option<&str>) -> Option<LookupResult>;
    fn look_up_wildcard(&self, wildcard: &Wildcard) -> LookupResult;
    fn look_up_latin(&self, query: &str, kana: Option<&str>, correct_romaji: bool, titles: &SectionTitles) -> LookupResult;
    fn look_up_kanji(&self, character: &str) -> LookupResult;
    fn common_words_with(&self, kanji: &str, limit: usize) -> Vec<Headword>;
    fn all_words_with(&self, kanji: &str) -> Vec<String>;
    fn next_of_words(&self, words: &[String], from: usize, limit: usize) -> (Vec<TermGroup>, usize);
    fn words_with(&self, word: &str, limit: usize) -> WordsWith;
}

impl<S: DictionaryStore> Search for Translator<S> {
    fn look_up(&self, text: &str, start: usize, until: usize) -> Option<LookupResult> {
        self.look_up_with(text, start, true, until)
    }

    fn look_up_completing(&self, text: &str, start: usize, title: &dyn Fn(&str, bool) -> String) -> Option<LookupResult> {
        Translator::look_up_completing(self, text, start, title)
    }

    fn look_up_word(&self, expression: &str, reading: Option<&str>) -> Option<LookupResult> {
        Translator::look_up_word(self, expression, reading)
    }

    fn look_up_wildcard(&self, wildcard: &Wildcard) -> LookupResult {
        self.look_up_wildcard_pattern(wildcard)
    }

    fn look_up_latin(&self, query: &str, kana: Option<&str>, correct_romaji: bool, titles: &SectionTitles) -> LookupResult {
        Translator::look_up_latin(self, query, kana, correct_romaji, titles)
    }

    fn look_up_kanji(&self, character: &str) -> LookupResult {
        Translator::look_up_kanji(self, character)
    }

    fn common_words_with(&self, kanji: &str, limit: usize) -> Vec<Headword> {
        Translator::common_words_with(self, kanji, limit)
    }

    fn all_words_with(&self, kanji: &str) -> Vec<String> {
        Translator::all_words_with(self, kanji)
    }

    fn next_of_words(&self, words: &[String], from: usize, limit: usize) -> (Vec<TermGroup>, usize) {
        Translator::next_of_words(self, words, from, limit)
    }

    fn words_with(&self, word: &str, limit: usize) -> WordsWith {
        Translator::words_with(self, word, limit)
    }
}

/// A search run on the lookup thread, which can post something to show before its outcome
type SearchJob = Box<dyn FnOnce(&Inner, &dyn Search, &dyn Fn(Lookup)) -> Option<LookupResult> + Send>;
type NoMatch = Box<dyn FnOnce(&Inner) -> String + Send>;

/// A translator over `store` with the settings' frequency sort, grouping, kinds and options, read for each lookup
fn new_translator<S: DictionaryStore>(store: S, dictionaries: &Arc<DictionaryDb>, settings: &Arc<dyn KeyValueStore>) -> Translator<S> {
    let (db, prefs) = (dictionaries.clone(), settings.clone());
    let frequency_sort = move || DictionarySettings::new(&*prefs).frequency_sort(&db);
    let prefs = settings.clone();
    let grouping = move || DictionarySettings::new(&*prefs).grouping();
    let (db, prefs) = (dictionaries.clone(), settings.clone());
    let kinds = move || DictionarySettings::new(&*prefs).kinds(&db, true).into_iter().collect();
    let prefs = settings.clone();
    let options = move || DictionarySettings::new(&*prefs).options();
    Translator::new(store)
        .with_frequency_sort(frequency_sort)
        .with_grouping(grouping)
        .with_kinds(kinds)
        .with_options(options)
}

/// What only the main thread changes (Kotlin: fields read and written there)
#[derive(Default)]
struct MainState {
    shown: Option<Arc<Found>>,
    /// The results that lookups from their definitions showed in place of, the last most recently ([Inner::look_up_in])
    stack: Vec<Arc<Found>>,
    /// The words whose comments were changed (word and reading), for results shown again from the stack, which have the old ones
    changed_comments: HashSet<(String, String)>,
}

struct Inner {
    host: Arc<dyn LookupHost>,
    dictionaries: Arc<DictionaryDb>,
    settings_store: Arc<dyn KeyValueStore>,
    anki_store: Arc<dyn KeyValueStore>,
    audio_store: Arc<dyn KeyValueStore>,
    word_audio: Arc<dyn WordRecordings>,
    history: Option<Arc<LookupHistory>>,
    comments: Option<Arc<WordComments>>,
    example_sentences: Arc<dyn Examples>,
    zone: Zone,
    /// Looks up in all the dictionaries turned on: for the text's furigana, which aren't the results'
    translator: Translator<Arc<DictionaryDb>>,
    /// The HTML itself is made on the lookup thread
    html: ResultsHtml,
    /// The term dictionaries lookups search, by title; None for all those turned on
    scope: RwLock<Option<HashSet<String>>>,
    on_tile_search: RwLock<Option<OnTileSearch>>,
    on_practise: RwLock<Option<OnPractise>>,
    on_tabs: RwLock<Option<OnTabs>>,
    on_card: RwLock<Option<OnCard>>,
    on_audio: RwLock<Option<OnAudio>>,
    /// Counts the lookups that replace the results (not those from a definition): Anki isn't asked about words whose results were replaced
    lookup_number: AtomicU64,
    generation: AtomicU64,
    main: Mutex<MainState>,
    /// The dictionaries' styles, read on the lookup thread the first time
    styles: OnceLock<IndexMap<String, String>>,
    /// The dictionaries whose styles the results page has, or are on their way to it
    page_styles: Mutex<HashSet<String>>,
    /// The screen whose words count counted, and those words: each counts once per screen
    counted: Mutex<(Option<u64>, HashSet<String>)>,
    /// Recordings already downloaded, by URL, so playing one again needs no download
    downloaded: Mutex<HashMap<String, Vec<u8>>>,
    /// The recordings and pictures of the examples shown, the only ones the page may have played or ask for
    example_audio: Mutex<HashSet<String>>,
    example_image_urls: Mutex<HashSet<String>>,
    /// The words' examples as the page shows them, by the sources asked and the word, the last few
    examples_shown: Mutex<Lru>,
    /// The words whose examples are being asked for, by the same key
    examples_asked: Mutex<HashSet<String>>,
    /// The last few pictures as the page shows them (data: URLs), by their address
    example_images: Mutex<Lru>,
    worker: Worker,
    /// Adds the cards, apart from the lookups: the cards it's adding when the results close are still added
    card_worker: Worker,
    /// Asks Anki about the words found, apart from the lookups
    anki_worker: Worker,
    audio_worker: Worker,
    /// Translates the sentence and asks Anki while a card's dialog is open
    edit_worker: Worker,
    /// Asks the example sources, a few words at once
    example_worker: Pool,
    /// Finds the kanji cards' "More words", apart from the lookups, which needn't wait for them
    more_words_worker: Pool,
    /// The kanji whose words were found last, the scope they were found in, and them all
    /// ([Translator::all_words_with]), for the next ones its card asks for
    more_words: Mutex<Option<(String, Option<HashSet<String>>, Arc<Vec<String>>)>>,
}

/// Looks words up in the dictionaries and fills a Yomitan-style results page with them, with
/// its "＋ Anki" and "Open in Anki" buttons, 🔊 and lookups from definitions. The page is the
/// host's: [LookupSession::handle] takes what the page sends ([ResultsHtml]'s hiroi() messages).
/// Its methods are called on the host's main thread. Lookups and cards added go into the
/// history, whose counts the results show. Each word's comment shows under it, its ✎ edits it,
/// and its card gets it as {comment}.
///
/// Its workers are tasks on the runtime of the `Handle` it's made with; [LookupSession::close]
/// (or dropping it) stops them. Closures the session gives the host (the card dialog's, the
/// callbacks) hold the session's state: a host shouldn't keep them past `close`.
pub struct LookupSession {
    inner: Arc<Inner>,
}

impl LookupSession {
    pub fn new(parts: SessionParts, handle: Handle) -> Self {
        let SessionParts {
            host,
            dictionaries,
            settings,
            anki,
            audio,
            word_audio,
            colors,
            history,
            comments,
            example_sentences,
            zone,
        } = parts;
        let translator = new_translator(dictionaries.clone(), &dictionaries, &settings);
        let commonest = new_translator(dictionaries.clone(), &dictionaries, &settings);
        let html = {
            let s = settings.clone();
            let aliases = move || DictionarySettings::new(&*s).aliases();
            let db = dictionaries.clone();
            let summaries = move || db.summaries();
            let s = settings.clone();
            let look = move || DictionarySettings::new(&*s).look();
            let a = anki.clone();
            let example_sources = move || AnkiSettings::new(&*a).example_sources();
            let s = settings.clone();
            let collapsible = move || DictionarySettings::new(&*s).definitions_collapsible();
            let s = settings.clone();
            let kanji_by_dictionary = move || DictionarySettings::new(&*s).kanji_by_dictionary();
            let h = host.clone();
            let deck_words = move |k: &str| h.deck_words(k);
            let h = host.clone();
            let kanji_rule = move |k: &str| h.kanji_rule(k);
            let h = host.clone();
            let word_rule = move |w: &str| h.word_rule(w);
            let (s, db) = (settings.clone(), dictionaries.clone());
            let headword_marks = move || {
                let titles: Vec<String> = db.enabled_dictionaries().into_iter().map(|d| d.title).collect();
                DictionarySettings::new(&*s).headword_marks(titles.iter().map(String::as_str))
            };
            let db = dictionaries.clone();
            let existing_forms = move |forms: &[&str]| db.existing_forms(forms);
            let (s, db) = (settings.clone(), dictionaries.clone());
            let languages = move || crate::result_brief::languages(&db, &DictionarySettings::new(&*s));
            ResultsHtml::new(colors)
                .with_aliases(aliases)
                .with_kanji_parts(|| Some(KanjiParts::app()))
                .with_kanji_strokes(|| Some(KanjiStrokes::app()))
                .with_summaries(summaries)
                .with_look(look)
                .with_example_sources(example_sources)
                .with_languages(languages)
                .with_collapsible(collapsible)
                .with_kanji_by_dictionary(kanji_by_dictionary)
                .with_deck_words(deck_words)
                .with_kanji_rule(kanji_rule)
                .with_word_rule(word_rule)
                .with_headword_marks(headword_marks)
                .with_existing_forms(existing_forms)
                .with_commonest_first(move |words: &[String]| commonest.commonest_first(words))
                .with_zone(zone.clone())
        };
        let inner = Inner {
            host,
            dictionaries,
            settings_store: settings,
            anki_store: anki,
            audio_store: audio,
            word_audio,
            history,
            comments,
            example_sentences,
            zone,
            translator,
            html,
            scope: RwLock::new(None),
            on_tile_search: RwLock::new(None),
            on_practise: RwLock::new(None),
            on_tabs: RwLock::new(None),
            on_card: RwLock::new(None),
            on_audio: RwLock::new(None),
            lookup_number: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            main: Mutex::new(MainState::default()),
            styles: OnceLock::new(),
            page_styles: Mutex::new(HashSet::new()),
            counted: Mutex::new((None, HashSet::new())),
            downloaded: Mutex::new(HashMap::new()),
            example_audio: Mutex::new(HashSet::new()),
            example_image_urls: Mutex::new(HashSet::new()),
            examples_shown: Mutex::new(Lru::new(EXAMPLES_KEPT)),
            examples_asked: Mutex::new(HashSet::new()),
            example_images: Mutex::new(Lru::new(IMAGES_KEPT)),
            worker: Worker::new(&handle),
            card_worker: Worker::new(&handle),
            anki_worker: Worker::new(&handle),
            audio_worker: Worker::new(&handle),
            edit_worker: Worker::new(&handle),
            example_worker: Pool {
                handle: handle.clone(),
                running: Arc::new(Semaphore::new(EXAMPLE_THREADS)),
                closed: Arc::new(AtomicBool::new(false)),
            },
            more_words_worker: Pool {
                handle: handle.clone(),
                running: Arc::new(Semaphore::new(1)),
                closed: Arc::new(AtomicBool::new(false)),
            },
            more_words: Mutex::new(None),
        };
        LookupSession { inner: Arc::new(inner) }
    }

    /// Looks up in all the dictionaries turned on (for the text's furigana, which aren't the results')
    pub fn translator(&self) -> &Translator<Arc<DictionaryDb>> {
        &self.inner.translator
    }

    /// The results' HTML ([ResultsHtml::shell] is the page to load)
    pub fn html(&self) -> &ResultsHtml {
        &self.inner.html
    }

    /// The term dictionaries lookups search, by title, as the search page's choice of
    /// dictionaries has them ([DictionaryDb::scoped]); None for all those turned on. The
    /// results, their tabs and their cards have only these dictionaries' words and definitions.
    pub fn scope(&self) -> Option<HashSet<String>> {
        read(&self.inner.scope)
    }

    pub fn set_scope(&self, scope: Option<HashSet<String>>) {
        write(&self.inner.scope, scope);
    }

    /// What a tile's tap does, with its word and reading: the search page searches the word; None to open the tile in place, as elsewhere
    pub fn set_on_tile_search(&self, on_tile_search: Option<impl Fn(&str, &str) + Send + Sync + 'static>) {
        write(&self.inner.on_tile_search, on_tile_search.map(|f| Arc::new(f) as OnTileSearch));
    }

    /// What a kanji card's practise pencil does with its kanji (the phone's writing practice); None
    /// for no such button, as on the desktop, which has no handwriting
    pub fn set_on_practise(&self, on_practise: Option<impl Fn(&str) + Send + Sync + 'static>) {
        write(&self.inner.on_practise, on_practise.map(|f| Arc::new(f) as OnPractise));
    }

    /// Told the results' tabs when they're chosen from outside the page (its bar hidden): each
    /// with how many results it has, All ("") first, and the one chosen; whenever results with
    /// more than one show, and when another is chosen ([LookupSession::select_tab]). Set before the first lookup.
    pub fn set_on_tabs(&self, on_tabs: Option<impl Fn(&[(String, i32)], &str) + Send + Sync + 'static>) {
        let shown = on_tabs.is_some();
        write(&self.inner.on_tabs, on_tabs.map(|f| Arc::new(f) as OnTabs));
        // Results without tabs say so too, rather than nothing
        self.inner.host.run_script(&format!("window.tabPicker = {shown};"));
    }

    /// Told what a result's card button says, whether it can be tapped, how it shows ([CARD_ADD],
    /// [CARD_IN_ANKI] or [CARD_TEXT]) and whether the word has notes in Anki (to open), whenever
    /// that changes (Anki asked, a card being added, added, a duplicate): for a button of the
    /// result's elsewhere, such as the panel's short preview.
    pub fn set_on_card(&self, on_card: Option<impl Fn(usize, &str, bool, &str, bool) + Send + Sync + 'static>) {
        write(&self.inner.on_card, on_card.map(|f| Arc::new(f) as OnCard));
    }

    /// Told how a result's 🔊 is, as the page's is: "loading", "speech" (no source has a recording,
    /// so text-to-speech says it), "none" (nor could that) or "", for a 🔊 of the result's elsewhere.
    pub fn set_on_audio(&self, on_audio: Option<impl Fn(usize, &str) + Send + Sync + 'static>) {
        write(&self.inner.on_audio, on_audio.map(|f| Arc::new(f) as OnAudio));
    }

    /// Looks up the word at `offset` (a char index) in `text` and calls `on_result` on the main
    /// thread, unless another lookup or [LookupSession::cancel] came in between ([LookUp] for the rest).
    pub fn look_up(&self, text: &str, offset: usize, options: LookUp, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        let LookUp { screen, page, until } = options;
        let t = text.to_string();
        let rubies = page.rubies.clone();
        let until = until.unwrap_or(usize::MAX);
        self.inner.find(
            format!("at {offset}"),
            text.to_string(),
            Arc::new(on_result),
            None,
            false,
            page,
            Box::new(move |inner, searching, _| {
                let result = searching.look_up(&t, offset, until)?.by_furigana(&t, &rubies);
                inner.count(screen, &result);
                Some(result)
            }),
        );
    }

    /// `found`'s word counted as looked up on `screen`, as a lookup with one counts it: for a
    /// word looked up without, as a finger slid over the text, that the finger stopped on.
    pub fn count_looked_up(&self, found: &Arc<Found>, screen: u64) {
        let found = found.clone();
        self.inner
            .blocking(&self.inner.worker, move |inner| inner.count(Some(screen), &found.result));
    }

    /// `text` in words with their readings, as Yomitan's scanning parser splits it, for
    /// `on_result` on the main thread; nothing if there are no dictionaries or it fails.
    pub fn parse(&self, text: &str, on_result: impl FnOnce(Vec<Vec<Segment>>) + Send + 'static) {
        let text = text.to_string();
        self.inner.blocking(&self.inner.worker, move |inner| {
            let started = Instant::now();
            let words = catch_unwind(AssertUnwindSafe(|| {
                if inner.dictionaries.enabled_dictionaries().is_empty() {
                    None
                } else {
                    Some(inner.words(&text))
                }
            }));
            let words = match words {
                Ok(Some(words)) => words,
                Ok(None) => return,
                Err(panic) => {
                    inner.host.log("Parsing the text failed", Some(&panic_message(&*panic)));
                    return;
                }
            };
            inner.host.log(
                &format!("Parsing {} characters took {} ms", text.chars().count(), millis(started)),
                None,
            );
            inner.host.on_main(Box::new(move || on_result(words)));
        });
    }

    /// The search page's lookup of the word at `offset` in `text`, as [LookupSession::look_up]:
    /// with the words the text from there may be the start of first, as tiles.
    pub fn look_up_completing(&self, text: &str, offset: usize, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        let t = text.to_string();
        self.inner.find(
            format!("at {offset}"),
            text.to_string(),
            Arc::new(on_result),
            None,
            false,
            PageMarkup::default(),
            Box::new(move |inner, searching, _| {
                let title = |typed: &str, itself: bool| {
                    let which = if itself {
                        LookupText::SectionTypedAndCompletions
                    } else {
                        LookupText::SectionCompletions
                    };
                    inner.text_with(which, typed)
                };
                searching.look_up_completing(&t, offset, &title)
            }),
        );
    }

    /// The word `expression` read `reading` (any reading if empty), as a link to it asks for
    /// (hiroi://word): its results without the other words a lookup of it finds.
    pub fn look_up_word(&self, expression: &str, reading: &str, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        let (e, r) = (expression.to_string(), reading.to_string());
        self.inner.find(
            format!("for {expression}"),
            expression.to_string(),
            Arc::new(on_result),
            None,
            false,
            PageMarkup::default(),
            Box::new(move |_, searching, _| searching.look_up_word(&e, (!r.is_empty()).then_some(r.as_str()))),
        );
    }

    /// A wildcard search ([Wildcard]), as [LookupSession::look_up]; the result spans its longest
    /// text, which is the text of [Found]. The first suffix search says first that it prepares
    /// for that, which takes a while once on big dictionaries.
    pub fn look_up_wildcard(&self, wildcard: Wildcard, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        self.inner.find(
            format!("for {}", wildcard.query),
            wildcard.literal().to_string(),
            Arc::new(on_result),
            None,
            false,
            PageMarkup::default(),
            Box::new(move |inner, searching, post| {
                if DictionaryDb::needs_suffix_keys(&wildcard) && !inner.dictionaries.suffix_search_ready(read(&inner.scope).as_ref()) {
                    post(Lookup::Message(inner.text(LookupText::SearchPreparingSuffix)));
                }
                Some(searching.look_up_wildcard(&wildcard))
            }),
        );
    }

    /// A search of `query` in Latin letters ([Translator::look_up_latin]), as [LookupSession::look_up]:
    /// in sections, the word `kana` is all of (the query typed as romaji), the words of its
    /// meaning (English, German…), and what it might have been meant as if neither finds
    /// anything; `correct_romaji`: romaji is searched as kana, so romaji one edit away counts too.
    pub fn look_up_latin(&self, query: &str, kana: Option<&str>, correct_romaji: bool, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        let q = query.to_string();
        let kana = kana.map(str::to_string);
        let has_kana = kana.is_some();
        self.inner.find(
            format!("for {query}"),
            query.to_string(),
            Arc::new(on_result),
            Some(Box::new(move |inner: &Inner| {
                let which = if has_kana || inner.dictionaries.meaning_search_available(read(&inner.scope).as_ref()) {
                    LookupText::NoMatch
                } else {
                    LookupText::SearchMeaningUnavailable
                };
                inner.text(which)
            })),
            false,
            PageMarkup::default(),
            Box::new(move |inner, searching, _| {
                let (h1, h2) = (inner.host.clone(), inner.host.clone());
                let titles = SectionTitles {
                    japanese: Box::new(move |s| h1.text(LookupText::SectionJapanese, &[s.into()])),
                    meaning: inner.text(LookupText::SectionMeaning),
                    did_you_mean: Box::new(move |s| h2.text(LookupText::SectionDidYouMean, &[s.into()])),
                };
                Some(searching.look_up_latin(&q, kana.as_deref(), correct_romaji, &titles))
            }),
        );
    }

    /// Kanji `character`'s card alone, as [LookupSession::look_up] (no words written with it): a
    /// kanji or radical written by hand. If no kanji dictionary has it, a card with what it's
    /// built from and what's built with it.
    pub fn look_up_kanji(&self, character: &str, on_result: impl Fn(Lookup) + Send + Sync + 'static) {
        let c = character.to_string();
        self.inner.find(
            format!("for kanji {character}"),
            character.to_string(),
            Arc::new(on_result),
            None,
            false,
            PageMarkup::default(),
            Box::new(move |_, searching, _| Some(kanji_card(searching, &c))),
        );
    }

    /// What `character`'s cue for writing practice says of it ([KanjiBrief]), for `on_result` on the
    /// main thread: empty without a kanji dictionary that has it
    pub fn kanji_brief(&self, character: &str, on_result: impl FnOnce(KanjiBrief) + Send + 'static) {
        let character = character.to_string();
        self.inner.blocking(&self.inner.worker, move |inner| {
            let brief = catch_unwind(AssertUnwindSafe(|| {
                inner.searching(|s| {
                    let infos: Vec<kanji_cards::Info> = s.look_up_kanji(&character).kanji.iter().map(kanji_cards::info).collect();
                    let combined = kanji_cards::combine(&infos, &character, false);
                    let texts = |readings: &[kanji_cards::Readings]| readings.iter().flat_map(|r| r.texts.iter().cloned()).collect();
                    KanjiBrief {
                        meanings: combined.meanings.into_iter().map(|(_, m)| m).find(|m| !m.is_empty()).unwrap_or_default(),
                        on: texts(&combined.on),
                        kun: texts(&combined.kun),
                    }
                })
            }))
            .unwrap_or_else(|panic| {
                inner
                    .host
                    .log(&format!("Finding what {character} means failed"), Some(&panic_message(&*panic)));
                KanjiBrief::default()
            });
            inner.host.on_main(Box::new(move || on_result(brief)));
        });
    }

    /// Common words written with `kanji`, as expression and reading, for `on_result` on the main
    /// thread: the commonest first, `limit` at most; not `kanji` itself.
    pub fn words_with(&self, kanji: &str, limit: usize, on_result: impl FnOnce(Vec<(String, String)>) + Send + 'static) {
        let kanji = kanji.to_string();
        self.inner.blocking(&self.inner.worker, move |inner| {
            let words = catch_unwind(AssertUnwindSafe(|| {
                inner.searching(|s| {
                    s.common_words_with(&kanji, limit)
                        .into_iter()
                        .map(|h| (h.expression, h.reading))
                        .collect::<Vec<_>>()
                })
            }))
            .unwrap_or_else(|panic| {
                inner
                    .host
                    .log(&format!("Finding words with {kanji} failed"), Some(&panic_message(&*panic)));
                Vec::new()
            });
            inner.host.on_main(Box::new(move || on_result(words)));
        });
    }

    /// The words with `kanji` for its cue for writing practice, for `on_result` on the main thread:
    /// the next `limit` of them from number `from` on, the commonest first, and the number to go
    /// on from, None after the last. They're found for the first ones, and kept for the next.
    pub fn example_words(&self, kanji: &str, from: usize, limit: usize, on_result: impl FnOnce(Vec<ExampleWord>, Option<usize>) + Send + 'static) {
        let (kanji, inner) = (kanji.to_string(), self.inner.clone());
        let job = move || {
            let (words, next) = inner.kept_words_with(&kanji, from == 0).map_or((Vec::new(), None), |all| {
                catch_unwind(AssertUnwindSafe(|| {
                    let (terms, next) = inner.searching(|s| s.next_of_words(&all, from, limit));
                    let languages = crate::result_brief::languages(&inner.dictionaries, &inner.settings());
                    let mut readings: HashMap<char, Vec<String>> = HashMap::new();
                    for c in terms.iter().flat_map(|t| t.expression.chars()).filter(|&c| crate::japanese::japanese::is_kanji(c)) {
                        readings
                            .entry(c)
                            .or_insert_with(|| crate::kanji_in_reading::readings(&inner.searching(|s| s.look_up_kanji(&c.to_string())).kanji));
                    }
                    let asked = kanji.chars().next().unwrap_or_default();
                    let words = terms
                        .into_iter()
                        .map(|t| ExampleWord {
                            read: crate::kanji_in_reading::find(&t.expression, &t.reading, asked, |c| readings.get(&c).cloned().unwrap_or_default()),
                            means: crate::result_brief::meanings_of(&t, &languages).into_iter().next().map(|m| m.text).unwrap_or_default(),
                            word: t.expression,
                            reading: t.reading,
                        })
                        .collect();
                    (words, (next < all.len()).then_some(next))
                }))
                .unwrap_or_else(|panic| {
                    inner
                        .host
                        .log(&format!("Finding example words with {kanji} failed"), Some(&panic_message(&*panic)));
                    (Vec::new(), None)
                })
            });
            inner.host.on_main(Box::new(move || on_result(words, next)));
        };
        self.inner.more_words_worker.execute(async move {
            let _ = tokio::task::spawn_blocking(job).await;
        });
    }

    /// Shows the results in `tab` ("" for All), from their top, and the next results too
    pub fn select_tab(&self, tab: &str) {
        self.inner.settings().set_last_tab(tab);
        self.inner
            .host
            .run_script(&format!("useTab({}); window.scrollTo(0, 0);", quote(tab)));
    }

    /// Drops the lookup in progress, and the shown results' buttons.
    pub fn cancel(&self) {
        let inner = &self.inner;
        inner.generation.fetch_add(1, Ordering::SeqCst);
        inner.lookup_number.fetch_add(1, Ordering::SeqCst);
        lock(&inner.main).shown = None;
        inner.clear_stack();
    }

    /// Back to the results a lookup from their definitions showed in place of; false if there are none.
    pub fn back(&self) -> bool {
        self.inner.back()
    }

    /// Shows `found` in the page
    pub fn show(&self, found: &Arc<Found>) {
        self.inner.show(found, None);
    }

    /// What the results page sends: a JSON object whose "type" says what was tapped (hiroi() in
    /// [ResultsHtml]'s script). Unknown ones are ignored.
    pub fn handle(&self, message: &str) {
        self.inner.handle(message);
    }

    /// Stops the lookups and audio in progress; cards being added are still added, and told of
    /// with [LookupHost::notice]. The session can't be used after.
    pub fn close(&self) {
        let inner = &self.inner;
        inner.worker.shutdown_now();
        inner.anki_worker.shutdown_now();
        inner.card_worker.shutdown();
        inner.audio_worker.shutdown_now();
        inner.example_worker.closed.store(true, Ordering::SeqCst);
        inner.more_words_worker.closed.store(true, Ordering::SeqCst);
        inner.edit_worker.shutdown_now();
    }

    /// Once what the workers had to do when this was called is done (lookups, then Anki's
    /// checks, cards, audio and the card dialog's requests), for tests and for apps that wait.
    /// The example sentences' jobs, which run side by side, and the kanji's "More words" aren't waited for.
    pub async fn idle(&self) {
        let inner = &self.inner;
        inner.worker.idle().await;
        inner.anki_worker.idle().await;
        inner.card_worker.idle().await;
        inner.audio_worker.idle().await;
        inner.edit_worker.idle().await;
    }
}

impl Drop for LookupSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// `character`'s kanji entries, or the card of its parts if there are none but the kanji parts have it
fn kanji_card(searching: &dyn Search, character: &str) -> LookupResult {
    let result = searching.look_up_kanji(character);
    if !result.kanji.is_empty() || !KanjiParts::app().has(character) {
        result
    } else {
        LookupResult {
            kanji: vec![KanjiEntry::new(character, "", "", "", Vec::new())],
            ..result
        }
    }
}

impl Inner {
    fn settings(&self) -> DictionarySettings<'_> {
        DictionarySettings::new(&*self.settings_store)
    }

    fn anki(&self) -> AnkiSettings<'_> {
        AnkiSettings::new(&*self.anki_store)
    }

    fn audio(&self) -> AudioSettings<'_> {
        AudioSettings::new(&*self.audio_store)
    }

    fn text(&self, text: LookupText) -> String {
        self.host.text(text, &[])
    }

    fn text_with(&self, text: LookupText, arg: impl Into<TextArg>) -> String {
        self.host.text(text, &[arg.into()])
    }

    fn log_error(&self, message: &str, error: &dyn fmt::Display) {
        self.host.log(message, Some(&error.to_string()));
    }

    fn on_card(&self) -> Option<OnCard> {
        read(&self.on_card)
    }

    fn is_shown(&self, found: &Arc<Found>) -> bool {
        lock(&self.main).shown.as_ref().is_some_and(|s| Arc::ptr_eq(s, found))
    }

    fn shown(&self) -> Option<Arc<Found>> {
        lock(&self.main).shown.clone()
    }

    /// Runs `f` on `worker`'s turn, off the async threads (CPU work)
    fn blocking(self: &Arc<Self>, worker: &Worker, f: impl FnOnce(&Arc<Inner>) + Send + 'static) {
        let inner = self.clone();
        worker.execute(async move {
            let _ = tokio::task::spawn_blocking(move || f(&inner)).await;
        });
    }

    /// `f` with what finds the results: the translator in the dictionaries of the scope
    fn searching<R>(&self, f: impl FnOnce(&dyn Search) -> R) -> R {
        match read(&self.scope) {
            None => f(&self.translator),
            Some(titles) => f(&new_translator(
                self.dictionaries.scoped(titles),
                &self.dictionaries,
                &self.settings_store,
            )),
        }
    }

    /// The results of `result` that are in the page with their card buttons, which Anki is asked
    /// about: not the tiles that search their word, which come after them.
    fn listed(&self, result: &LookupResult) -> Vec<TermGroup> {
        if read(&self.on_tile_search).is_none() {
            return result.terms.clone();
        }
        match result.sections.iter().filter(|s| s.tiles).map(|s| s.first).min() {
            Some(tiles) => result.terms.iter().take(tiles).cloned().collect(),
            None => result.terms.clone(),
        }
    }

    /// `result`'s first word into the history, if it has a `screen` and the word wasn't counted on it yet; on the lookup thread
    fn count(&self, screen: Option<u64>, result: &LookupResult) {
        let Some(history) = &self.history else { return };
        let Some(screen) = screen else { return };
        let Some(term) = result.terms.first() else { return };
        let counted = {
            let mut counted = lock(&self.counted);
            if counted.0 != Some(screen) {
                counted.0 = Some(screen);
                counted.1.clear();
            }
            counted.1.insert(term.expression.clone())
        };
        if counted {
            history.looked_up(&term.expression, &term.reading, now_millis());
        }
    }

    /// `text` in words with their readings ([furigana::for_text]), on the lookup thread
    fn words(&self, text: &str) -> Vec<Vec<Segment>> {
        furigana::for_text(text, |t, i| {
            let result = self.translator.look_up_with(t, i, false, usize::MAX)?;
            let first = result.terms.first()?;
            Some(TermGroupLike::new(
                first.source.clone(),
                first.expression.clone(),
                first.reading.clone(),
            ))
        })
    }

    /// Runs `search` on the worker, which can post something to show before its outcome.
    /// `no_match`: what to say if it finds nothing (None: NO_MATCH); `nested`: looked up from a
    /// definition of the results shown, which stay on the stack; `markup`: what the web page the
    /// text is from said about it.
    fn find(
        self: &Arc<Self>,
        what: String,
        text: String,
        on_result: OnResult,
        no_match: Option<NoMatch>,
        nested: bool,
        markup: PageMarkup,
        search: SearchJob,
    ) {
        if !nested {
            self.clear_stack();
            self.lookup_number.fetch_add(1, Ordering::SeqCst);
        }
        let lookup = self.lookup_number.load(Ordering::SeqCst);
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.blocking(&self.worker, move |inner| {
            inner.find_job(Find {
                what,
                text,
                on_result,
                no_match,
                markup,
                search,
                lookup,
                generation,
            });
        });
    }

    fn find_job(self: &Arc<Self>, job: Find) {
        let Find {
            what,
            text,
            on_result,
            no_match,
            markup,
            search,
            lookup,
            generation,
        } = job;
        let post = |outcome: Lookup| {
            let inner = self.clone();
            let on_result = on_result.clone();
            self.host.on_main(Box::new(move || {
                if inner.generation.load(Ordering::SeqCst) == generation {
                    on_result(outcome);
                }
            }));
        };
        let started = Instant::now();
        let mut searched = started;
        let mut posted = false;
        let took = |searched: Instant| {
            format!(
                "Lookup {what} took {} ms (search {} ms)",
                millis(started),
                (searched - started).as_millis()
            )
        };
        // Formatting big structured-content glossaries takes a while too, so it happens here as well.
        let run = catch_unwind(AssertUnwindSafe(|| {
            let found: Result<Arc<LookupResult>, String> = if !self.dictionaries.has_dictionaries() {
                Err(self.text(LookupText::NoDictionaries))
            } else if self.dictionaries.enabled_dictionaries().is_empty() {
                Err(self.text(LookupText::NoEnabledDictionaries))
            } else {
                let result = self.searching(|s| search(self, s, &post));
                searched = Instant::now();
                match result {
                    None => Err(self.text(LookupText::NotJapanese)),
                    Some(result) if result.terms.is_empty() && result.kanji.is_empty() => Err(match no_match {
                        Some(no_match) => no_match(self),
                        None => self.text(LookupText::NoMatch),
                    }),
                    Some(result) => Ok(Arc::new(result)),
                }
            };
            let result = match found {
                Ok(result) => result,
                Err(message) => {
                    self.host.log(&took(searched), None);
                    posted = true;
                    post(Lookup::Message(message));
                    return;
                }
            };
            let settings = self.settings();
            let anki = self.anki();
            let enabled = self.dictionaries.enabled_dictionaries();
            let frequencies = Frequencies {
                average: settings.average_frequencies(),
                occurrence_based: enabled
                    .iter()
                    .filter(|d| d.frequency_mode.as_deref() == Some("occurrence-based"))
                    .map(|d| d.title.clone())
                    .collect(),
            };
            // Anki is asked now, while the page is made; its Anki tags and card buttons wait for the answers, hidden
            let listed = self.listed(&result);
            let duplicate_check = self.check_duplicates(listed.clone(), lookup);
            let deck_check = self.check_deck(listed, lookup);
            let asking = AnkiStatus::asking();
            let styles = self.styles.get_or_init(|| self.dictionaries.styles());
            let db = &self.dictionaries;
            type Lookups<'p> = Box<dyn Fn(&str) -> Option<crate::stats::lookup_history::WordStats> + Send + Sync + 'p>;
            type Comments<'p> = Box<dyn Fn(&str, &str) -> Option<String> + Send + Sync + 'p>;
            let options = PageOptions {
                frequencies,
                media: Some(Box::new(|d: &str, p: &str| db.find_media(d, p))),
                audio: self.audio().enabled(),
                has_styles: Some(Box::new(|title: &str| lock(&self.page_styles).contains(title))),
                tabs: Some(self.tabs()),
                pitch_accents: settings.pitch_accents(),
                find_tags: Some(Box::new(|d: &str, names: &[String]| {
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    db.find_tags(d, &names)
                })),
                compact_tags: anki.compact_tags(),
                lookups: self.history.as_ref().map(|h| Box::new(move |w: &str| h.stats(w)) as Lookups<'_>),
                comments: self
                    .comments
                    .as_ref()
                    .map(|c| Box::new(move |w: &str, r: &str| c.get(w, r)) as Comments<'_>),
                checking_cards: duplicate_check.is_some(),
                tiles_search: read(&self.on_tile_search).is_some(),
                tab_picker: read(&self.on_tabs).is_some(),
            };
            let cards = anki.card_format().complete();
            let mut page = self.html.page(&result, anki.enabled().then_some(&asking), styles, cards, options);
            let script = page.show(FIRST_PART);
            let card_kanji = result
                .terms
                .first()
                .map(|term| kanji_cards::characters(term, Some(KanjiParts::app())))
                .unwrap_or_default();
            let rule = result.terms.first().and_then(|term| self.host.word_rule(&term.expression));
            let found = Arc::new(Found::new(
                result.clone(),
                text.clone(),
                script,
                page.styled_so_far(),
                markup.clone(),
                card_kanji,
                rule,
            ));
            {
                let mut state = found.state();
                state.duplicate_check = duplicate_check;
                state.deck_check = deck_check;
            }
            self.host.log(&took(searched), None);
            posted = true;
            post(Lookup::Found(found.clone()));
            // Then the results that didn't fit the first part, added to the page once it shows
            if generation != self.generation.load(Ordering::SeqCst) {
                return;
            }
            let made = Instant::now();
            let Some(rest) = page.rest() else { return };
            let styles = page.styled_so_far();
            self.host.log(
                &format!("The rest of the results took {} ms ({} KB)", millis(made), rest.len() / 1024),
                None,
            );
            let inner = self.clone();
            self.host.on_main(Box::new(move || {
                {
                    let mut state = found.state();
                    state.rest = Some(rest);
                    state.rest_styles = styles;
                }
                if inner.is_shown(&found) {
                    inner.show_rest(&found);
                }
            }));
        }));
        if let Err(panic) = run {
            let message = panic_message(&*panic);
            if posted {
                self.host.log("Making the rest of the results failed", Some(&message));
            } else {
                self.host.log("Lookup failed", Some(&message));
                self.host.log(&took(searched), None);
                post(Lookup::Message(self.text_with(LookupText::LookupFailed, message)));
            }
        }
    }

    /// The tabs results show in: each term dictionary's of the scope, in the dictionaries' order, and 漢字 if a kanji dictionary is on
    fn tabs(&self) -> Tabs {
        let by_dictionary = self.settings().tabs(&self.dictionaries);
        let scope = read(&self.scope);
        let enabled = self.dictionaries.enabled_dictionaries();
        let order: IndexSet<String> = enabled
            .iter()
            .filter(|d| scope.as_ref().is_none_or(|s| s.contains(&d.title)))
            .filter_map(|d| by_dictionary.get(&d.title).cloned())
            .collect();
        Tabs {
            order: order.into_iter().collect(),
            kanji: enabled.iter().any(|d| d.kanji > 0),
            by_dictionary,
        }
    }

    /// Shows the tab chosen last, or All if the results shown have none in it (keeping it for the next ones)
    fn use_last_tab(&self) {
        self.host.run_script(&format!("useTab({})", quote(&self.settings().last_tab())));
    }

    /// The rest of `found`'s results, into the page, once
    fn show_rest(self: &Arc<Self>, found: &Arc<Found>) {
        let (rest, styles, checked, deck) = {
            let mut state = found.state();
            let Some(rest) = state.rest.clone() else { return };
            if state.rest_shown {
                return;
            }
            state.rest_shown = true;
            (rest, state.rest_styles.clone(), state.cards_checked, state.deck_status.is_some())
        };
        lock(&self.page_styles).extend(styles);
        self.host.run_script(&rest);
        // Its Anki tags and card buttons, if Anki answered before it came
        if checked {
            self.show_card_checks(found, false);
        }
        if deck {
            self.show_deck_check(found);
        }
    }

    fn clear_stack(&self) {
        {
            let mut main = lock(&self.main);
            if main.stack.is_empty() {
                return;
            }
            main.stack.clear();
        }
        self.host.run_script("clearStack()");
    }

    /// Looks up the word at `offset` in `text`, a definition of the results shown (or the word a
    /// link in one goes to), as Yomitan's nested popups do: its results show in their place, with
    /// a bar back to them. Nothing happens if it finds nothing.
    fn look_up_in(self: &Arc<Self>, text: String, offset: usize) {
        let Some(parent) = self.shown() else { return };
        let t = text.clone();
        self.find(
            format!("in a definition at {offset}"),
            text,
            self.nested(parent),
            None,
            true,
            PageMarkup::default(),
            Box::new(move |_, searching, _| searching.look_up(&t, offset, usize::MAX)),
        );
    }

    /// Kanji `character`'s card alone, in place of the results shown: a part of a kanji, or one built with it, tapped on a card
    fn look_up_kanji_in(self: &Arc<Self>, character: String) {
        let Some(parent) = self.shown() else { return };
        let c = character.clone();
        self.find(
            format!("for kanji {character}"),
            character,
            self.nested(parent),
            None,
            true,
            PageMarkup::default(),
            Box::new(move |_, searching, _| Some(kanji_card(searching, &c))),
        );
    }

    /// A wildcard search from a result's "Words with" ("All ›"), shown as a word looked up in a
    /// definition is: in place of the results shown, with a bar back to them.
    fn look_up_wildcard_in(self: &Arc<Self>, query: &str) {
        let Some(parent) = self.shown() else { return };
        let Some(wildcard) = Wildcard::parse(query) else { return };
        self.find(
            format!("for {query}"),
            wildcard.literal().to_string(),
            self.nested(parent),
            None,
            true,
            PageMarkup::default(),
            Box::new(move |_, searching, _| Some(searching.look_up_wildcard(&wildcard))),
        );
    }

    /// What shows a nested lookup's outcome in place of `parent`
    fn nested(self: &Arc<Self>, parent: Arc<Found>) -> OnResult {
        let inner = self.clone();
        Arc::new(move |outcome| inner.show_nested(&parent, outcome))
    }

    /// `outcome` in place of `parent` (still shown), with a bar back to it; nothing if it found nothing
    fn show_nested(self: &Arc<Self>, parent: &Arc<Found>, outcome: Lookup) {
        let Lookup::Found(found) = outcome else { return };
        {
            let mut main = lock(&self.main);
            if !main.shown.as_ref().is_some_and(|s| Arc::ptr_eq(s, parent)) {
                return;
            }
            main.stack.push(parent.clone());
        }
        self.host.run_script("pushResults()");
        let back = parent
            .result
            .terms
            .first()
            .map_or_else(|| parent.text.clone(), |t| t.expression.clone());
        self.show(&found, Some(&back));
    }

    /// Puts the other words with `word` in them in its "Words with" rows, which the page asked for
    /// as one was opened; saying first that suffix search is being prepared, if it is.
    fn show_words_with(self: &Arc<Self>, word: String) {
        self.blocking(&self.worker, move |inner| {
            let set = |html: String| {
                let (main, word) = (inner.clone(), word.clone());
                inner.host.on_main(Box::new(move || {
                    main.host.run_script(&format!("setWordsWith({}, {})", quote(&word), quote(&html)));
                }));
            };
            if !inner.dictionaries.suffix_search_ready(read(&inner.scope).as_ref()) {
                set(html::escape(&inner.text(LookupText::SearchPreparingSuffix)));
            }
            let started = Instant::now();
            let words = catch_unwind(AssertUnwindSafe(|| {
                inner.searching(|s| inner.html.words_with(&word, &s.words_with(&word, WORDS_WITH), WORDS_WITH))
            }));
            match words {
                Ok(words) => {
                    inner
                        .host
                        .log(&format!("Finding words with {word} took {} ms", millis(started)), None);
                    set(words);
                }
                Err(panic) => inner
                    .host
                    .log(&format!("Finding words with {word} failed"), Some(&panic_message(&*panic))),
            }
        });
    }

    /// The words with kanji `character` in them, the commonest first ([Translator::all_words_with]):
    /// those kept from before, unless they're to be found `anew`. None if it failed.
    fn kept_words_with(&self, character: &str, anew: bool) -> Option<Arc<Vec<String>>> {
        let scope = read(&self.scope);
        let mut kept = lock(&self.more_words);
        if !anew
            && let Some((k, s, words)) = &*kept
            && *k == character
            && *s == scope
        {
            return Some(words.clone());
        }
        let started = Instant::now();
        match catch_unwind(AssertUnwindSafe(|| self.searching(|s| s.all_words_with(character)))) {
            Ok(words) => {
                self.host
                    .log(&format!("Finding the {} words with {character} took {} ms", words.len(), millis(started)), None);
                let words = Arc::new(words);
                *kept = Some((character.to_string(), scope, words.clone()));
                Some(words)
            }
            Err(panic) => {
                self.host
                    .log(&format!("Finding the words with {character} failed"), Some(&panic_message(&*panic)));
                None
            }
        }
    }

    /// Puts the words with kanji `character` in them in its "More words" rows, which the page asked
    /// for as one showed or its button was tapped: those after the first `from`, without those
    /// `listed` above them. The words are found for the first ones, and kept for the next.
    fn show_more_words(self: &Arc<Self>, character: String, listed: HashSet<String>, from: usize) {
        let inner = self.clone();
        let job = move || {
            let Some(words) = inner.kept_words_with(&character, from == 0) else { return };
            let words: Vec<&str> = words.iter().map(String::as_str).filter(|w| !listed.contains(*w)).collect();
            let html = inner.html.more_words(&character, &words, from);
            let main = inner.clone();
            inner.host.on_main(Box::new(move || {
                main.host.run_script(&format!("setMoreWords({}, {from}, {})", quote(&character), quote(&html)));
            }));
        };
        self.more_words_worker.execute(async move {
            let _ = tokio::task::spawn_blocking(job).await;
        });
    }

    /// Puts kanji `character`'s stroke order and tree in its "Strokes" rows, which the page asked for as one was
    /// opened or showed, with the pencil where they can be practised (on_practise)
    fn show_strokes(self: &Arc<Self>, character: String) {
        self.blocking(&self.worker, move |inner| {
            let strokes = match catch_unwind(AssertUnwindSafe(|| inner.html.kanji_strokes(&character))) {
                Ok(Some(strokes)) => strokes,
                Ok(None) => return,
                Err(panic) => {
                    inner
                        .host
                        .log(&format!("Drawing the strokes of {character} failed"), Some(&panic_message(&*panic)));
                    return;
                }
            };
            let practise = read(&inner.on_practise).is_some();
            let main = inner.clone();
            inner.host.on_main(Box::new(move || {
                main.host
                    .run_script(&format!("setStrokes({}, {}, {practise})", quote(&character), quote(&strokes)));
            }));
        });
    }

    /// Back to the results a lookup from their definitions showed in place of; false if there are none.
    fn back(self: &Arc<Self>) -> bool {
        let parent = {
            let mut main = lock(&self.main);
            let Some(parent) = main.stack.pop() else { return false };
            main.shown = Some(parent.clone());
            parent
        };
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.host.run_script("popResults()");
        self.use_last_tab();
        self.show_rest(&parent);
        // Anki's answers that came while they weren't shown (or changed by cards added since), and comments changed since
        self.show_comments(&parent);
        let terms = self.listed(&parent.result);
        let lookup = self.lookup_number.load(Ordering::SeqCst);
        let duplicate_check = self.check_duplicates(terms.clone(), lookup);
        let deck_check = self.check_deck(terms, lookup);
        {
            let mut state = parent.state();
            state.duplicate_check = duplicate_check;
            state.deck_check = deck_check;
        }
        self.show_anki(&parent);
        true
    }

    /// `back`: the word of the results it's looked up from, for the bar back to them
    fn show(self: &Arc<Self>, found: &Arc<Found>, back: Option<&str>) {
        lock(&self.main).shown = Some(found.clone());
        lock(&self.page_styles).extend(found.styles.iter().cloned());
        self.host.run_script(&found.script);
        self.use_last_tab();
        if let Some(back) = back {
            self.host.run_script(&format!("backBar({})", quote(back)));
        }
        self.show_anki(found);
        // Without a duplicate check, the card buttons add as they are; with one, once it's answered (show_card_checks)
        let unchecked = found.state().duplicate_check.is_none();
        if self.anki().card_format().complete() && unchecked {
            self.tell_addable(found);
        }
        let audio = self.audio();
        if audio.enabled() && audio.auto_play() && !found.result.terms.is_empty() {
            self.play_audio(0, false);
        }
    }

    fn handle(self: &Arc<Self>, message: &str) {
        let Ok(m @ Value::Object(_)) = serde_json::from_str::<Value>(message) else {
            return;
        };
        let index = || usize::try_from(opt_int(&m, "index", -1)).ok();
        let string = |key: &str| opt_string(&m, key);
        match string("type").as_str() {
            "addCard" => {
                if let Some(i) = index() {
                    self.add_card(i, Mark::list(m.get("marks")), CardEdits::default());
                }
            }
            "editCard" => {
                if let Some(i) = index() {
                    self.edit_card(i, Mark::list(m.get("marks")));
                }
            }
            "openNote" => {
                if let Some(i) = index() {
                    self.open_note(i);
                }
            }
            "playAudio" => {
                if let Some(i) = index() {
                    self.play_audio(i, true);
                }
            }
            "audioMenu" => {
                if let Some(i) = index() {
                    self.audio_menu(i);
                }
            }
            "lookUpIn" => {
                let text = string("text");
                // The page's offset counts UTF-16 units
                let offset = utf16_to_char(&text, usize::try_from(opt_int(&m, "offset", 0)).unwrap_or(0));
                self.look_up_in(text, offset);
            }
            "lookUpKanji" => self.look_up_kanji_in(string("character")),
            "kanjiStrokes" => self.show_strokes(string("character")),
            "moreWords" => {
                let listed = match m.get("listed") {
                    Some(Value::Array(words)) => (0..words.len()).map(|i| array_string(words, i)).collect(),
                    _ => HashSet::new(),
                };
                let from = usize::try_from(opt_int(&m, "from", 0)).unwrap_or(0);
                self.show_more_words(string("character"), listed, from);
            }
            "practise" => {
                if let Some(on_practise) = read(&self.on_practise) {
                    on_practise(&string("character"));
                }
            }
            "wordsWith" => self.show_words_with(string("word")),
            "wildcardIn" => self.look_up_wildcard_in(&string("query")),
            "examples" => self.show_examples(string("word"), string("reading")),
            "examplePage" => {
                let particle = Some(string("particle")).filter(|p| !p.is_empty());
                let from = usize::try_from(opt_int(&m, "from", 0)).unwrap_or(0);
                self.show_example_page(string("word"), string("reading"), particle, opt_bool(&m, "before", false), from);
            }
            "playExample" => self.play_example(string("url")),
            "exampleImage" => self.show_example_image(string("url")),
            // A tab was chosen: the next results show in it too
            "selectTab" => self.settings().set_last_tab(&string("tab")),
            "tabs" => {
                if let Some(Value::Array(tabs)) = m.get("tabs") {
                    let counts: Vec<(String, i32)> = tabs
                        .iter()
                        .filter_map(|tab| match tab {
                            Value::Array(t) => Some((array_string(t, 0), coerce_int(t.get(1), 0) as i32)),
                            _ => None,
                        })
                        .collect();
                    if let Some(on_tabs) = read(&self.on_tabs) {
                        on_tabs(&counts, &string("selected"));
                    }
                }
            }
            "back" => {
                self.back();
            }
            "searchTile" => {
                let term = index().and_then(|i| self.shown().and_then(|f| f.result.terms.get(i).cloned()));
                if let (Some(term), Some(on_tile_search)) = (term, read(&self.on_tile_search)) {
                    on_tile_search(&term.expression, &term.reading);
                }
            }
            "comment" => {
                if let Some(i) = index() {
                    self.edit_comment(i);
                }
            }
            _ => {}
        }
    }

    // ---- Comments -------------------------------------------------------------------------------

    /// Lets the user write or change result `index`'s comment; the results of the same word show it
    fn edit_comment(self: &Arc<Self>, index: usize) {
        let Some(comments) = self.comments.clone() else { return };
        let Some(found) = self.shown() else { return };
        let Some(term) = found.result.terms.get(index) else { return };
        let (expression, reading) = (term.expression.clone(), term.reading.clone());
        let old = comments.get(&expression, &reading).unwrap_or_default();
        let inner = self.clone();
        let title = self.text_with(LookupText::CommentTitle, expression.as_str());
        let hint = self.text(LookupText::CommentHint);
        self.host.edit_text(
            &title,
            &old,
            &hint,
            Box::new(move |text| {
                comments.set(&expression, &reading, &text);
                lock(&inner.main).changed_comments.insert((expression, reading));
                if inner.is_shown(&found) {
                    inner.show_comments(&found);
                }
            }),
        );
    }

    /// The comments of `found`'s words whose comments changed, into the page
    fn show_comments(&self, found: &Found) {
        let Some(comments) = &self.comments else { return };
        let changed = lock(&self.main).changed_comments.clone();
        for (i, term) in found.result.terms.iter().enumerate() {
            if !changed.contains(&(term.expression.clone(), term.reading.clone())) {
                continue;
            }
            let comment = comments.get(&term.expression, &term.reading).unwrap_or_default();
            self.host.run_script(&format!("setComment({i}, {})", quote(&comment)));
        }
    }

    // ---- Audio ----------------------------------------------------------------------------------

    /// Shows result `index`'s 🔊 as `state` says ([LookupSession::set_on_audio]), on the page and elsewhere
    fn audio_state(&self, index: usize, state: &str) {
        self.host.run_script(&format!("audioState({index}, '{state}')"));
        let on_audio = read(&self.on_audio);
        if let Some(on_audio) = on_audio {
            on_audio(index, state);
        }
    }

    async fn download(&self, info: &AudioInfo) -> Option<Vec<u8>> {
        let url = info.url.as_ref()?;
        let kept = lock(&self.downloaded).get(url).cloned();
        if kept.is_some() {
            return kept;
        }
        let bytes = self.word_audio.download(info).await?;
        lock(&self.downloaded).insert(url.clone(), bytes.clone());
        Some(bytes)
    }

    /// Plays result `index`'s word: the recording chosen in its menu, else the first one the
    /// sources have, in their order, as Yomitan's 🔊 button does. If none has one, text-to-speech
    /// says its reading, the button marked for it (audio_state's "speech"), and if that can't, the
    /// fallback sound plays. `asked`: the user tapped 🔊, so they're told of a missing voice, which
    /// auto-play is quiet about.
    fn play_audio(self: &Arc<Self>, index: usize, asked: bool) {
        let Some(found) = self.shown() else { return };
        let Some(term) = found.result.terms.get(index).cloned() else {
            return;
        };
        let chosen = found.state().audio.get(&index).cloned();
        self.audio_state(index, "loading");
        let inner = self.clone();
        self.audio_worker.execute(async move {
            let audio: Option<(AudioInfo, Option<Vec<u8>>)> = match chosen {
                Some(chosen) if chosen.speak.is_some() => Some((chosen, None)),
                Some(chosen) => inner.download(&chosen).await.map(|bytes| (chosen, Some(bytes))),
                None => 'found: {
                    for source in inner.audio().sources() {
                        for info in inner.word_audio.infos(&source, &term.expression, &term.reading).await {
                            if info.speak.is_some() {
                                break 'found Some((info, None));
                            }
                            if let Some(bytes) = inner.download(&info).await {
                                break 'found Some((info, Some(bytes)));
                            }
                        }
                    }
                    None
                }
            };
            // No recording: its reading, which says a word with several as this result has it
            let missing = audio.is_none();
            let audio = match audio {
                Some(audio) => Some(audio),
                None => {
                    let speech = AudioSource::new("text-to-speech-reading");
                    let infos = inner.word_audio.infos(&speech, &term.expression, &term.reading).await;
                    infos.into_iter().next().map(|info| (info, None))
                }
            };
            let main = inner.clone();
            inner.host.on_main(Box::new(move || {
                let inner = main;
                if !inner.is_shown(&found) {
                    return;
                }
                let state = match &audio {
                    None => "none",
                    Some(_) if missing => "speech",
                    Some(_) => "",
                };
                inner.audio_state(index, state);
                let what = match &audio {
                    Some((info, bytes)) => format!(
                        "{} {} {} bytes",
                        info.source.type_,
                        info.url.as_deref().unwrap_or("(speech)"),
                        bytes.as_ref().map_or(0, Vec::len)
                    ),
                    None => "none".to_string(),
                };
                inner.host.log(&format!("Audio for {}: {what}", term.expression), None);
                let volume = inner.audio().volume();
                let fallback = inner.audio().fallback_sound();
                match audio {
                    None => inner.host.play_fallback(&fallback, volume),
                    Some((_, Some(bytes))) => inner.host.play(bytes, volume),
                    Some((info, None)) => {
                        let failed = inner.clone();
                        inner.host.speak(
                            info.speak.as_deref().unwrap_or(""),
                            volume,
                            Box::new(move || {
                                // The results may be another word's by now
                                if !failed.is_shown(&found) {
                                    return;
                                }
                                failed.audio_state(index, "none");
                                if asked || !missing {
                                    failed.host.toast(&failed.text(LookupText::AudioNoTts));
                                }
                                failed.host.play_fallback(&fallback, volume);
                            }),
                        );
                    }
                }
            }));
        });
    }

    /// Yomitan's audio menu: every recording each source has for result `index`, to play one; the
    /// one picked is also what the result's card gets for {audio}.
    fn audio_menu(self: &Arc<Self>, index: usize) {
        let Some(found) = self.shown() else { return };
        let Some(term) = found.result.terms.get(index).cloned() else {
            return;
        };
        let sources = self.audio().sources();
        self.audio_state(index, "loading");
        let inner = self.clone();
        self.audio_worker.execute(async move {
            let mut choices: Vec<(AudioSource, Option<AudioInfo>)> = Vec::new();
            for source in sources {
                let infos = inner.word_audio.infos(&source, &term.expression, &term.reading).await;
                if infos.is_empty() {
                    choices.push((source, None));
                    continue;
                }
                for info in infos {
                    let playable = info.speak.is_some() || inner.download(&info).await.is_some();
                    choices.push((source.clone(), playable.then_some(info)));
                }
            }
            let main = inner.clone();
            inner.host.on_main(Box::new(move || {
                let inner = main;
                if !inner.is_shown(&found) {
                    return;
                }
                inner.audio_state(index, "");
                let labels: Vec<String> = choices
                    .iter()
                    .map(|(source, info)| {
                        let name = inner.host.audio_source_label(source)
                            + &info
                                .as_ref()
                                .and_then(|i| i.name.as_ref())
                                .map(|n| format!(" · {n}"))
                                .unwrap_or_default();
                        if info.is_none() {
                            inner.text_with(LookupText::AudioMenuNone, name)
                        } else {
                            name
                        }
                    })
                    .collect();
                let chooser = inner.clone();
                inner.host.choose(
                    &inner.text_with(LookupText::AudioMenuTitle, term.expression.as_str()),
                    labels,
                    Box::new(move |which| {
                        let Some(info) = choices.get(which).and_then(|c| c.1.clone()) else {
                            return;
                        };
                        found.state().audio.insert(index, info);
                        chooser.play_audio(index, true);
                    }),
                );
            }));
        });
    }

    // ---- Anki -----------------------------------------------------------------------------------

    /// Looks for notes each of `terms` would duplicate, on the Anki worker, as soon as they're
    /// found, and which of them aren't studied yet if a card may replace those: their card
    /// buttons wait for it. None if duplicates aren't checked; the answer is None if the check
    /// failed, or was dropped as lookup `lookup` was replaced by then.
    fn check_duplicates(self: &Arc<Self>, terms: Vec<TermGroup>, lookup: u64) -> Option<Arc<Pending<Option<Duplicates>>>> {
        let format = self.anki().card_format();
        if !format.complete() || !format.check_for_duplicates || terms.is_empty() {
            return None;
        }
        let pending = Pending::new();
        let answer = pending.clone();
        let inner = self.clone();
        self.anki_worker.execute(async move {
            let duplicates = if lookup != inner.lookup_number.load(Ordering::SeqCst) {
                None
            } else {
                match inner.duplicates(&terms, format.replaces_new(), format.context().is_some()).await {
                    Ok(duplicates) => Some(duplicates),
                    Err(e) => {
                        inner.log_error("Duplicate check failed", &e);
                        None
                    }
                }
            };
            answer.complete(duplicates);
        });
        Some(pending)
    }

    async fn duplicates(&self, terms: &[TermGroup], replaces_new: bool, contexts: bool) -> io::Result<Duplicates> {
        let creator = self.host.card_creator(None)?;
        let all = creator.notes_of(terms).await?;
        // A card's button adds one without a context
        let notes: Vec<Vec<i64>> = all
            .iter()
            .map(|n| n.iter().filter(|(_, c)| c.is_empty()).map(|(id, _)| *id).collect())
            .collect();
        let ids: Vec<i64> = notes.iter().flatten().copied().collect::<IndexSet<_>>().into_iter().collect();
        let unstudied = if !replaces_new || ids.is_empty() {
            HashSet::new()
        } else {
            match creator.studied(&ids).await {
                Ok(studied) => ids.iter().copied().filter(|id| !studied.contains(id)).collect(),
                Err(e) => {
                    self.log_error("Asking which notes are studied failed", &e);
                    HashSet::new()
                }
            }
        };
        Ok(Duplicates {
            notes,
            unstudied,
            contexts: if contexts { all } else { Vec::new() },
        })
    }

    /// Asks Anki which of `terms` have a note in the deck, on the Anki worker after the duplicate check, as it does
    fn check_deck(self: &Arc<Self>, terms: Vec<TermGroup>, lookup: u64) -> Option<Arc<Pending<Option<AnkiStatus>>>> {
        if !self.anki().enabled() || terms.is_empty() {
            return None;
        }
        let pending = Pending::new();
        let answer = pending.clone();
        let inner = self.clone();
        self.anki_worker.execute(async move {
            let status = if lookup != inner.lookup_number.load(Ordering::SeqCst) {
                None
            } else {
                inner.anki_status(&terms).await
            };
            answer.complete(status);
        });
        Some(pending)
    }

    /// Asks Anki which of the headwords already have a note, if a deck is set up.
    async fn anki_status(&self, terms: &[TermGroup]) -> Option<AnkiStatus> {
        let (enabled, deck, field) = {
            let anki = self.anki();
            (anki.enabled(), anki.deck(), anki.field())
        };
        if !enabled || terms.is_empty() {
            return None;
        }
        // The words' other headwords too, for their ⚠ (show_other_forms)
        let words: Vec<String> = terms
            .iter()
            .flat_map(|t| {
                t.headwords
                    .iter()
                    .map(|h| h.expression.clone())
                    .chain(std::iter::once(t.expression.clone()))
            })
            .collect::<IndexSet<_>>()
            .into_iter()
            .collect();
        let asked = async {
            let client = self.host.anki_client()?;
            client.notes_in_deck(&deck, &field, &words).await
        };
        Some(match asked.await {
            Ok(notes) => AnkiStatus::new(notes.into_iter().collect()),
            Err(e) => {
                self.log_error("Anki check failed", &e);
                AnkiStatus::with_error(HashMap::new(), self.text_with(LookupText::AnkiUnreachable, e.to_string()))
            }
        })
    }

    /// Shows Anki's answers about `found`'s words in the page once they come (at once if they have), while it's shown
    fn show_anki(self: &Arc<Self>, found: &Arc<Found>) {
        let (duplicate_check, deck_check) = {
            let state = found.state();
            (state.duplicate_check.clone(), state.deck_check.clone())
        };
        if let Some(check) = duplicate_check {
            let (inner, found) = (self.clone(), found.clone());
            check.then(move |duplicates| {
                let (main, duplicates) = (inner.clone(), duplicates.clone());
                inner.host.on_main(Box::new(move || {
                    if main.is_shown(&found) {
                        main.duplicates_checked(&found, duplicates);
                    }
                }));
            });
        }
        if let Some(check) = deck_check {
            let (inner, found) = (self.clone(), found.clone());
            check.then(move |status| {
                let (main, status) = (inner.clone(), status.clone());
                inner.host.on_main(Box::new(move || {
                    if let Some(status) = status
                        && main.is_shown(&found)
                    {
                        main.deck_checked(&found, status);
                    }
                }));
            });
        }
    }

    /// Changes the buttons of `found`'s results that would duplicate a note as Yomitan does:
    /// "Already in Anki" (prevent), "Overwrite" or "＋ Anki again" (add another), or "Replace" if
    /// that note isn't studied yet, with "Open in Anki" on the existing notes; the other card
    /// buttons show. They show too if the check failed (`duplicates` None), as a card is checked
    /// again as it's added.
    fn duplicates_checked(&self, found: &Found, duplicates: Option<Duplicates>) {
        {
            let mut state = found.state();
            let duplicates = duplicates.unwrap_or_default();
            state.unstudied = duplicates.unstudied;
            for (i, ids) in duplicates.notes.into_iter().enumerate() {
                if ids.is_empty() {
                    continue;
                }
                add_notes(state.notes.entry(i).or_default(), &ids);
                state.duplicates.insert(i, ids);
            }
            // Open in Anki opens all of the word's notes, whatever their contexts
            for (i, contexts) in duplicates.contexts.into_iter().enumerate() {
                if contexts.is_empty() {
                    continue;
                }
                let ids: Vec<i64> = contexts.keys().copied().collect();
                add_notes(state.notes.entry(i).or_default(), &ids);
                state.contexts.insert(i, contexts);
            }
            state.cards_checked = true;
        }
        self.show_card_checks(found, true);
    }

    /// The duplicate check's answer on `found`'s card buttons: with `all`, on each one (but those
    /// of cards being added), else only on those still waiting for it (the rest of the results,
    /// added to the page after it came).
    fn show_card_checks(&self, found: &Found, all: bool) {
        let state = found.snapshot();
        let format = self.anki().card_format();
        let on_card = self.on_card();
        let in_deck = quote(&self.text(LookupText::AnkiInDeck));
        let mut buttons: Vec<String> = Vec::new();
        for &i in state.duplicates.keys() {
            let label = card_label(&state, i, &format);
            let enabled = label != LookupText::AnkiDuplicate;
            let open = self.open_label(&state, i);
            let kind = card_kind(Some(&state), i, label);
            let count = state.notes.get(&i).map_or(0, Vec::len);
            let label = self.text(label);
            buttons.push(format!(
                "{}:[{},{enabled},{},{},{count}]",
                quote(&i.to_string()),
                quote(&label),
                quote(&open),
                quote(kind)
            ));
            if let Some(on_card) = &on_card {
                on_card(i, &label, enabled, kind, count > 0);
            }
            self.host.run_script(&format!("inAnki({i}, {in_deck})"));
            if all && !state.adding.contains_key(&i) {
                self.host.run_script(&format!(
                    "duplicate({i}, {}, {enabled}, {}, '{kind}', {count})",
                    quote(&label),
                    quote(&open)
                ));
            }
        }
        // Words whose notes all have a context: the button adds one without, but they're in Anki
        for &i in state.contexts.keys() {
            if !state.duplicates.contains_key(&i) {
                let count = state.notes.get(&i).map_or(0, Vec::len);
                self.host.run_script(&format!("inAnki({i}, {in_deck})"));
                self.host
                    .run_script(&format!("openNotes({i}, {}, {count})", quote(&self.open_label(&state, i))));
                // In Anki, if only with a context: the word in short opens its note too
                let label = card_label(&state, i, &format);
                if let Some(on_card) = &on_card {
                    on_card(
                        i,
                        &self.text(label),
                        label != LookupText::AnkiDuplicate,
                        card_kind(Some(&state), i, label),
                        count > 0,
                    );
                }
            }
            self.show_contexts(&state, i);
        }
        self.show_other_forms(found, &state);
        self.host.run_script(&format!("cardsChecked({{{}}})", buttons.join(",")));
        if all {
            self.tell_addable(found);
        }
    }

    /// The card buttons of `found` that add a card as they are, told to on_card: those that would duplicate nothing (or aren't checked)
    fn tell_addable(&self, found: &Found) {
        let Some(on_card) = self.on_card() else { return };
        let state = found.snapshot();
        for i in 0..found.result.terms.len() {
            if state.duplicates.contains_key(&i) || state.contexts.contains_key(&i) || state.adding.contains_key(&i) {
                continue;
            }
            let in_anki = state.notes.get(&i).is_some_and(|n| !n.is_empty());
            on_card(i, &self.text(LookupText::AnkiAdd), true, CARD_ADD, in_anki);
        }
    }

    /// What result `index`'s Open in Anki says: with how many notes, if there are several
    fn open_label(&self, state: &FoundState, index: usize) -> String {
        let notes = state.notes.get(&index).map_or(0, Vec::len);
        if notes > 1 {
            self.text_with(LookupText::AnkiOpenNotes, notes)
        } else {
            self.text(LookupText::AnkiOpen)
        }
    }

    /// The tag after the word's Anki tag that says how many contexts its notes have ("2 contexts"),
    /// tapped which: when it has more than one note, or one with a context.
    fn show_contexts(&self, state: &FoundState, index: usize) {
        let Some(contexts) = state.contexts.get(&index) else { return };
        let mut contexts: Vec<&String> = contexts.values().collect::<IndexSet<_>>().into_iter().collect();
        if contexts.len() < 2 && contexts.iter().all(|c| c.is_empty()) {
            return;
        }
        let label = if contexts.len() == 1 {
            self.text(LookupText::AnkiContextOne)
        } else {
            self.text_with(LookupText::AnkiContexts, contexts.len())
        };
        contexts.sort_by_key(|c| c.is_empty());
        let lines: Vec<String> = contexts
            .iter()
            .map(|c| {
                if c.is_empty() {
                    self.text(LookupText::AnkiNoContext)
                } else {
                    format!("“{c}”")
                }
            })
            .collect();
        let details = self.text_with(LookupText::AnkiContextsDetails, lines.join("\n"));
        self.host
            .run_script(&format!("contextsTag({index}, {}, {})", quote(&label), quote(&details)));
    }

    /// The ⚠ by the card buttons of `found`'s words with another form in Anki ([LookupResult::other_forms]):
    /// a result of its own with notes, or a headword with a note in the deck. Not for a word in Anki itself.
    fn show_other_forms(&self, found: &Found, state: &FoundState) {
        let terms = &found.result.terms;
        let has_notes = |i: usize| state.notes.get(&i).is_some_and(|n| !n.is_empty());
        let in_anki = |form: &str| {
            state
                .deck_status
                .as_ref()
                .and_then(|s| s.notes.get(form))
                .is_some_and(|n| !n.is_empty())
                || terms.iter().enumerate().any(|(i, t)| t.expression == form && has_notes(i))
        };
        for (i, term) in terms.iter().enumerate() {
            if has_notes(i) || in_anki(&term.expression) {
                continue;
            }
            let forms: Vec<String> = found.result.other_forms(i).into_iter().filter(|f| in_anki(f)).collect();
            if !forms.is_empty() {
                let text = self.text_with(LookupText::AnkiOtherForms, forms.join("、"));
                self.host.run_script(&format!("otherForms({i}, {})", quote(&text)));
            }
        }
    }

    /// Tags `found`'s words that have a note in the deck by `status`, and shows the others' tags (or none and why)
    fn deck_checked(&self, found: &Found, status: AnkiStatus) {
        {
            let mut state = found.state();
            for (i, term) in found.result.terms.iter().enumerate() {
                let Some(ids) = status.notes.get(&term.expression).filter(|ids| !ids.is_empty()) else {
                    continue;
                };
                add_notes(state.notes.entry(i).or_default(), ids);
            }
            state.deck_status = Some(status);
        }
        self.show_deck_check(found);
    }

    /// The deck check's answer on `found`'s Anki tags, those of the rest of the results too once they're in the page
    fn show_deck_check(&self, found: &Found) {
        let state = found.snapshot();
        let in_deck = quote(&self.text(LookupText::AnkiInDeck));
        for (i, notes) in &state.notes {
            if !notes.is_empty() {
                self.host.run_script(&format!("inAnki({i}, {in_deck})"));
            }
        }
        self.show_other_forms(found, &state);
        let error = state
            .deck_status
            .as_ref()
            .and_then(|s| s.error.as_deref())
            .map_or_else(|| "null".to_string(), quote);
        self.host.run_script(&format!("ankiChecked({error})"));
    }

    /// What a card from result `index` is made of; `marks`: what's marked of its definitions, for
    /// {marked-glossary}; `edits` what was chosen by hand for it.
    fn card_data(self: &Arc<Self>, found: &Found, index: usize, marks: &[Mark], edits: CardEdits) -> CardData<'static> {
        // Found by meaning, the card has the whole entry, as for the word looked up
        let term = found.result.terms[index].full();
        let start = found.result.start;
        let end = start + term.source.chars().count();
        let settings = self.settings();
        let anki = self.anki();
        let page_url = self.host.page_url();
        let (words, downloads, host) = (self.clone(), self.clone(), self.host.clone());
        let zone = self.zone.clone();
        let comment = self
            .comments
            .as_ref()
            .and_then(|c| c.get(&term.expression, &term.reading))
            .unwrap_or_default();
        CardData {
            document_title: self.host.document_title(),
            section_url: Some(page_address::section(&page_url, found.page.anchor.as_deref())),
            url: page_url,
            link_url: found.page.link_at(start, end).unwrap_or("").to_string(),
            parse: Arc::new(move |text: &str| words.words(text)),
            rubies: found.page.rubies.clone(),
            selection: self.host.selection(),
            marked: marked_glossary::term(&found.result.terms[index], marks),
            comment,
            audio: found.state().audio.get(&index).cloned(),
            // The recordings played are kept, so the card needn't download them again
            download_audio: Some(Arc::new(move |info: AudioInfo| {
                let inner = downloads.clone();
                Box::pin(async move { inner.download(&info).await }) as BoxFuture<'static, Option<Vec<u8>>>
            })),
            translate: Arc::new(move |sentence: String| host.translate(sentence)),
            frequency_sort: settings.frequency_sort(&self.dictionaries),
            kanji_parts: Some(KanjiParts::app()),
            kanji_strokes: Some(KanjiStrokes::app()),
            aliases: settings.aliases(),
            playback_time: self.host.playback_time(),
            hiroi_version: self.host.hiroi_version(),
            now: Arc::new(move || LocalDateTime::of_millis(now_millis(), &zone)),
            // Its answers kept, so the card needn't ask again for the examples on screen
            examples: self.example_sentences.clone(),
            example_sources: anki.example_sources(),
            examples_per_source: usize::try_from(anki.examples_per_source()).unwrap_or(0),
            sentence_parsing: settings.sentence_parsing(),
            edits,
            conjugation_rows: anki.conjugation_card_rows(),
            ..CardData::new(term, found.text.clone(), start, end)
        }
    }

    /// Lets the user choose what result `index`'s card gets (its button long-pressed): its
    /// sentence, starting from the one around the word, and what More offers; and makes the card
    /// with it ([Inner::add_card]).
    fn edit_card(self: &Arc<Self>, index: usize, marks: Vec<Mark>) {
        let Some(found) = self.shown() else { return };
        if found.state().adding.contains_key(&index) {
            return;
        }
        let Some(term) = found.result.terms.get(index).map(TermGroup::full) else {
            return;
        };
        let text = found.text.clone();
        let start = found.result.start;
        let word = (start, (start + term.source.chars().count()).min(text.chars().count()));
        if word.0 >= word.1 {
            return;
        }
        let sentence = yomitan_note_data::sentence(&text, word.0, word.1, &self.settings().sentence_parsing());
        let (translating, decks, notes) = (self.clone(), self.clone(), self.clone());
        let editing = CardEditing::new(
            text,
            sentence,
            word,
            self.anki().card_format(),
            move |what: String, done| {
                let inner = translating.clone();
                translating.edit_worker.execute(async move {
                    let result = inner.host.translate(what).await;
                    inner.host.on_main(Box::new(move || done(result)));
                });
            },
            move |done| {
                let inner = decks.clone();
                decks.edit_worker.execute(async move {
                    let result = async { inner.host.anki_client()?.deck_names().await }
                        .await
                        .map_err(|e| e.to_string());
                    inner.host.on_main(Box::new(move || done(result)));
                });
            },
        )
        .with_notes(move |done| {
            let (inner, term) = (notes.clone(), term.clone());
            notes.edit_worker.execute(async move {
                let result = async { inner.host.card_creator(None)?.word_notes(&term).await }
                    .await
                    .map_err(|e| e.to_string());
                inner.host.on_main(Box::new(move || done(result)));
            });
        });
        let inner = self.clone();
        self.host.edit_card(
            editing,
            Box::new(move |edits| {
                if inner.is_shown(&found) {
                    inner.add_card(index, marks, edits);
                }
            }),
        );
    }

    /// Makes a note from result `index` with the card format, or overwrites the note it
    /// duplicates if the format says so, or replaces it if it isn't studied yet; its button then
    /// shows how it went. `marks`: what's marked of its definitions, for {marked-glossary};
    /// `edits` what was chosen by hand for it (＋ Anki long-pressed): its sentence, the picture and
    /// the rest. With a context typed there or what to do about duplicates chosen, the duplicates
    /// the button was made for don't count: Anki is asked for those with that context as the card
    /// is made, and they're replaced, overwritten or added to as chosen, else as the format says.
    /// While it's being made its button cancels it: the note isn't added unless it's on its way
    /// to Anki by then.
    fn add_card(self: &Arc<Self>, index: usize, marks: Vec<Mark>, edits: CardEdits) {
        let Some(found) = self.shown() else { return };
        if index >= found.result.terms.len() {
            return;
        }
        let format = self.anki().card_format();
        let context = Some(context_key(&edits.context)).filter(|c| format.context().is_some() && !c.is_empty());
        let chosen = edits.duplicate;
        // Anki asked again as it's made, for the duplicates of what the dialog chose
        let fresh = context.is_some() || chosen.is_some();
        let adding = {
            let mut state = found.state();
            let replace = !fresh && replaceable(&state, index, &format);
            let overwrite = state
                .duplicates
                .get(&index)
                .and_then(|d| d.first().copied())
                .filter(|_| !fresh && (format.overwrites() || replace));
            match state.adding.remove(&index) {
                Some(cancelled) => Err(cancelled),
                None => {
                    let cancelled = Arc::new(AtomicBool::new(false));
                    state.adding.insert(index, cancelled.clone());
                    Ok((cancelled, replace, overwrite))
                }
            }
        };
        let (cancelled, replace, overwrite) = match adding {
            Err(cancelled) => {
                cancelled.store(true, Ordering::SeqCst);
                self.reset_card(&found, index);
                return;
            }
            Ok(adding) => adding,
        };
        let making = if replace || chosen == Some(Duplicate::Replace) {
            LookupText::AnkiReplacing
        } else if overwrite.is_some() || chosen == Some(Duplicate::Overwrite) {
            LookupText::AnkiOverwriting
        } else {
            LookupText::AnkiAdding
        };
        self.set_card(index, making, true);
        let picture_choice = edits.picture;
        let mut data = self.card_data(&found, index, &marks, edits);
        // {screenshot} is the whole screen, {screenshot-region} just the box or region, {screenshot-box} where that is
        let screenshots = self.host.screenshots().chosen(picture_choice);
        data.screenshot_box = screenshots.box_;
        // On no picture (text that isn't on one), the whole screen, with the box where it is on that
        data.screenshot_picture_box = if screenshots.picture.is_some() {
            screenshots.picture_box
        } else {
            screenshots.box_
        };
        let picture = screenshots.picture.clone().or_else(|| screenshots.full.clone());
        let screenshots = Screenshots { picture, ..screenshots };
        // Read now, while the results are on screen: they may be closed before the card is made
        let clipboard = if format.fields.values().any(|v| v.contains("{clipboard-text}")) {
            self.host.clipboard_text()
        } else {
            None
        };
        let inner = self.clone();
        self.card_worker.execute(async move {
            let mut made = Made {
                replacing: replace,
                target: overwrite,
                another: false,
            };
            let making = Making {
                screenshots: &screenshots,
                cancelled: &cancelled,
                clipboard,
                context: context.as_deref(),
                chosen,
                format: &format,
            };
            let result = inner.make_card(&mut made, &mut data, making).await;
            if matches!(result, Err(card_creator::Error::Cancelled)) {
                return;
            }
            if let Err(e) = &result
                && !matches!(e, card_creator::Error::Duplicate)
            {
                inner.log_error("Adding a card failed", e);
            }
            let word = data.term.expression.clone();
            let done = if made.replacing {
                LookupText::AnkiReplaced
            } else if made.target.is_some() {
                LookupText::AnkiOverwritten
            } else {
                LookupText::AnkiAdded
            };
            let note_context = format.context().map(|_| context.clone().unwrap_or_default());
            let result = Arc::new(result);
            let (main, gone) = (inner.clone(), inner.clone());
            let (told, word_gone) = (result.clone(), word.clone());
            inner.host.on_main_or(
                Box::new(move || main.card_made(&found, index, &word, done, &result, &cancelled, note_context)),
                Box::new(move || gone.tell_card(&word_gone, done, &told, &|text| gone.host.notice(text))),
            );
        });
    }

    /// The card's making: its own duplicates (with a context or a choice of the dialog's)
    /// replaced, overwritten or added to as chosen, else as the format says; then added or written over the target
    async fn make_card(&self, made: &mut Made, data: &mut CardData<'static>, making: Making<'_>) -> Result<AddResult, card_creator::Error> {
        let Making {
            screenshots,
            cancelled,
            clipboard,
            context,
            chosen,
            format,
        } = making;
        let creator = self.host.card_creator(clipboard)?;
        // Its own duplicates: replaced, overwritten or added to as chosen, else as the format says; prevented, add refuses it
        if context.is_some() || chosen.is_some() {
            let notes = creator
                .duplicates(std::slice::from_ref(&data.term), context.unwrap_or(""))
                .await?
                .into_iter()
                .next()
                .unwrap_or_default();
            if !notes.is_empty() {
                let choice = match chosen {
                    Some(chosen) => Some(chosen),
                    None => {
                        // Asked only where the format's choice depends on it
                        let studied = !format.overwrites() && format.replaces_new() && !creator.studied(&notes).await?.is_empty();
                        format.duplicate_choice(|| studied)
                    }
                };
                match choice {
                    Some(Duplicate::Replace) => {
                        made.replacing = true;
                        made.target = notes.first().copied();
                    }
                    Some(Duplicate::Overwrite) => made.target = notes.first().copied(),
                    Some(Duplicate::New) => made.another = true,
                    None => {}
                }
            }
        }
        let is_cancelled = || cancelled.load(Ordering::SeqCst);
        match made.target {
            Some(id) => creator.overwrite(id, data, screenshots, &is_cancelled, made.replacing).await,
            None => {
                let added = creator.add(data, screenshots, &is_cancelled, made.another).await;
                if added.is_ok()
                    && let Some(history) = &self.history
                {
                    history.card_added(&data.term.expression, &data.term.reading, now_millis());
                }
                added
            }
        }
    }

    /// Result `index`'s card button: `label`, and whether it can be tapped
    fn set_card(&self, index: usize, label: LookupText, enabled: bool) {
        let state = self.shown().map(|f| f.snapshot());
        let kind = card_kind(state.as_ref(), index, label);
        let text = self.text(label);
        self.host
            .run_script(&format!("setCard({index}, {}, {enabled}, '{kind}')", quote(&text)));
        if let Some(on_card) = self.on_card() {
            let in_anki = state.as_ref().and_then(|s| s.notes.get(&index)).is_some_and(|n| !n.is_empty());
            on_card(index, &text, enabled, kind, in_anki);
        }
    }

    /// `found`'s result `index`'s card button as it was before it was tapped
    fn reset_card(&self, found: &Found, index: usize) {
        let label = card_label(&found.snapshot(), index, &self.anki().card_format());
        self.set_card(index, label, label != LookupText::AnkiDuplicate);
    }

    /// Shows how adding `found`'s result `index`'s card went: on its button and over the results,
    /// or, if other results are shown by then, briefly with its `word`. One `cancelled` too late
    /// is told of all the same, unless the card is being added again by then.
    fn card_made(
        &self,
        found: &Arc<Found>,
        index: usize,
        word: &str,
        done: LookupText,
        result: &Result<AddResult, card_creator::Error>,
        cancelled: &Arc<AtomicBool>,
        context: Option<String>,
    ) {
        let adding = {
            let mut state = found.state();
            if state.adding.get(&index).is_some_and(|a| Arc::ptr_eq(a, cancelled)) {
                state.adding.remove(&index);
            }
            if let Ok(added) = result {
                add_notes(state.notes.entry(index).or_default(), &[added.note_id]);
                if let Some(context) = context {
                    state.contexts.entry(index).or_default().insert(added.note_id, context);
                }
            }
            state.adding.contains_key(&index)
        };
        if !self.is_shown(found) {
            return self.tell_card(word, done, result, &|text| self.host.toast(text));
        }
        if adding {
            return;
        }
        match result {
            Ok(added) => {
                // Fields whose templates failed show {marker-render-error}, as in Yomitan; say which.
                if !added.errors.is_empty() {
                    self.host
                        .message(&self.text_with(LookupText::AnkiTemplateErrors, added.errors.join("\n")));
                }
                if let Some(news) = self.note_type_news(added) {
                    self.host.toast(&news);
                }
                self.set_card(index, done, false);
                let state = found.snapshot();
                self.host
                    .run_script(&format!("inAnki({index}, {})", quote(&self.text(LookupText::AnkiInDeck))));
                let count = state.notes.get(&index).map_or(0, Vec::len);
                self.host
                    .run_script(&format!("openNotes({index}, {}, {count})", quote(&self.open_label(&state, index))));
                self.show_contexts(&state, index);
                self.show_other_forms(found, &state);
            }
            Err(card_creator::Error::Duplicate) => self.set_card(index, LookupText::AnkiDuplicate, false),
            Err(e) => {
                self.reset_card(found, index);
                self.host.message(&self.text_with(LookupText::AnkiAddFailed, e.to_string()));
            }
        }
    }

    /// How adding `word`'s card went, with `tell` (a toast), as the results it's from aren't shown any more: each with the word, on one line
    fn tell_card(&self, word: &str, done: LookupText, result: &Result<AddResult, card_creator::Error>, tell: &dyn Fn(&str)) {
        let say = |text: &str| {
            let line = LINE_BREAKS.replace_all(text, " ");
            tell(&self.host.text(LookupText::AnkiCardOf, &[word.into(), line.as_ref().into()]));
        };
        match result {
            Ok(added) => {
                say(&if added.errors.is_empty() {
                    self.text(done)
                } else {
                    self.text_with(LookupText::AnkiTemplateErrors, added.errors.join("; "))
                });
                if let Some(news) = self.note_type_news(added) {
                    say(&news);
                }
            }
            Err(card_creator::Error::Duplicate) => say(&self.text(LookupText::AnkiDuplicate)),
            Err(e) => say(&self.text_with(LookupText::AnkiAddFailed, e.to_string())),
        }
    }

    /// What `added` did to the stylesheets kept for the note type, if it matters: the note type needs them to show the card as before
    fn note_type_news(&self, added: &AddResult) -> Option<String> {
        if let Some(error) = &added.note_type_error {
            Some(self.text_with(LookupText::DedupUpdateFailedToast, error.as_str()))
        } else if added.note_type_updated {
            Some(self.text_with(LookupText::DedupUpdatedToast, self.anki().card_format().model))
        } else if added.styles_changed && !self.anki().update_note_type_css() {
            Some(self.text(LookupText::DedupChangedToast))
        } else {
            None
        }
    }

    /// Shows result `index`'s notes in Anki's card browser: Anki's own when it's on this device
    /// and reached directly or at this device's address ([LookupHost::browse_in_local_anki]),
    /// AnkiConnect's guiBrowse otherwise.
    fn open_note(self: &Arc<Self>, index: usize) {
        let ids = self.shown().and_then(|f| f.state().notes.get(&index).cloned()).unwrap_or_default();
        let Some(&first) = ids.first() else { return };
        let query = format!("nid:{}", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","));
        let anki = self.anki();
        let local = anki.anki_droid() || uri_host(&anki.url()).is_some_and(|h| h == "127.0.0.1" || h == "localhost");
        let inner = self.clone();
        self.worker.execute(async move {
            if local {
                let (browsing, q) = (inner.clone(), query.clone());
                if tokio::task::spawn_blocking(move || browsing.host.browse_in_local_anki(&q, first))
                    .await
                    .unwrap_or(false)
                {
                    return;
                }
            }
            let result = async { inner.host.anki_client()?.gui_browse(&query).await }.await;
            if let Err(error) = result {
                let main = inner.clone();
                inner.host.on_main(Box::new(move || {
                    main.host.toast(&main.text_with(LookupText::AnkiUnreachable, error.to_string()));
                }));
            }
        });
    }

    // ---- Example sentences ----------------------------------------------------------------------

    /// Puts `word`'s example sentences (with it, or it as its `reading`) in its results'
    /// "Examples" rows, which the page asked for as one was on screen: Immersion Kit's first, and
    /// the rest of each example source's, in the order the cards take them, up to
    /// [OVERLAY_EXAMPLES] of each, one by one with "More examples"; none if they have none or
    /// can't be reached. Tatoeba's, if the phone has its sentences ([example_corpus]), are all of
    /// them, in groups by the particle right after the word, or switched, before it.
    fn show_examples(self: &Arc<Self>, word: String, reading: String) {
        let sources = self.anki().example_sources();
        let corpus = example_corpus::installed().filter(|_| sources.iter().any(|s| s == example_sentences::TATOEBA));
        let key = format!("{}\n{word}\n{reading}\n{}", sources.join(","), corpus.is_some());
        let show = {
            let (inner, word) = (self.clone(), word.clone());
            move |examples: String| {
                let (main, word) = (inner.clone(), word.clone());
                inner.host.on_main(Box::new(move || {
                    main.host
                        .run_script(&format!("setExamples({}, {})", quote(&word), quote(&examples)));
                }));
            }
        };
        let kept = lock(&self.examples_shown).get(&key);
        if let Some(examples) = kept {
            show(examples);
            return;
        }
        if !lock(&self.examples_asked).insert(key.clone()) {
            return;
        }
        let inner = self.clone();
        self.example_worker.execute(async move {
            /// Kotlin's `finally`: the key isn't being asked for any more, however the job ends
            struct Asked(Arc<Inner>, String);
            impl Drop for Asked {
                fn drop(&mut self) {
                    lock(&self.0.examples_asked).remove(&self.1);
                }
            }
            let _asked = Asked(inner.clone(), key.clone());
            let r = Some(reading.clone()).filter(|r| !r.is_empty());
            let sides: Vec<CorpusSide> = match &corpus {
                Some(corpus) => {
                    let (c, w, r, i) = (corpus.clone(), word.clone(), r.clone(), inner.clone());
                    let sides = tokio::task::spawn_blocking(move || {
                        [false, true]
                            .into_iter()
                            .map(|before| {
                                let groups = c.groups(&w, r.as_deref(), before);
                                let firsts = groups
                                    .iter()
                                    .map(|g| {
                                        let examples = c.page(&w, r.as_deref(), g.particle.as_deref(), 0, FIRST_IN_GROUP, before);
                                        lock(&i.example_audio).extend(examples.iter().filter_map(|e| e.audio.clone()));
                                        (g.particle.clone(), examples)
                                    })
                                    .collect();
                                CorpusSide { before, groups, firsts }
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                    sides.unwrap_or_else(|e| {
                        inner.log_error(&format!("Example sentences of {word} on the phone failed"), &e);
                        Vec::new()
                    })
                }
                None => Vec::new(),
            };
            let has_groups = sides.first().is_some_and(|s| !s.groups.is_empty());
            // Tatoeba's website only for a word the phone has no sentences of
            let mut results: Vec<(String, Result<Vec<Example>, example_sentences::Error>)> = Vec::new();
            for source in sources.iter().filter(|s| *s != example_sentences::TATOEBA || !has_groups) {
                let found = inner
                    .example_sentences
                    .find_all(source, &word, OVERLAY_EXAMPLES, r.as_deref())
                    .await;
                let found = found.map(|mut e| {
                    e.truncate(OVERLAY_EXAMPLES);
                    e
                });
                if let Err(e) = &found {
                    inner.log_error(&format!("Example sentences of {word} from {source} failed"), e);
                }
                results.push((source.clone(), found));
            }
            for (_, result) in &results {
                for example in result.iter().flatten() {
                    if let Some(audio) = &example.audio {
                        lock(&inner.example_audio).insert(audio.clone());
                    }
                    if let Some(image) = &example.image {
                        lock(&inner.example_image_urls).insert(image.clone());
                    }
                }
            }
            // Open when it's all there is, as the first example of the others is
            let corpus_html = if has_groups {
                inner.html.corpus_examples(&sides, !results.iter().any(|(_, r)| r.as_ref().is_ok_and(|l| !l.is_empty())))
            } else {
                String::new()
            };
            let examples = inner.html.examples(&results, &corpus_html);
            // Not kept if a source couldn't be reached: it may answer next time
            if results.iter().all(|(_, r)| r.is_ok()) {
                lock(&inner.examples_shown).put(key.clone(), examples.clone());
            }
            show(examples);
        });
    }

    /// The next [PAGE_IN_GROUP] examples of `word` (read `reading`) on the phone with `particle`
    /// right after it (or `before` it; None: none), from the `from`th, into its groups on the page (addExamples).
    fn show_example_page(self: &Arc<Self>, word: String, reading: String, particle: Option<String>, before: bool, from: usize) {
        let Some(corpus) = example_corpus::installed() else { return };
        let inner = self.clone();
        self.example_worker.execute(async move {
            let made = inner.clone();
            let page = tokio::task::spawn_blocking(move || {
                let inner = made;
                let r = Some(reading.as_str()).filter(|r| !r.is_empty());
                let examples = corpus.page(&word, r, particle.as_deref(), from, PAGE_IN_GROUP, before);
                lock(&inner.example_audio).extend(examples.iter().filter_map(|e| e.audio.clone()));
                let count = corpus
                    .groups(&word, r, before)
                    .into_iter()
                    .find(|g| g.particle == particle)
                    .map_or(0, |g| g.count);
                let left = count as i64 - from as i64 - examples.len() as i64;
                let page = inner.html.example_page(&examples);
                let side = if before { "before" } else { "after" };
                format!(
                    "addExamples({}, {}, '{side}', {}, {from}, {}, {})",
                    quote(&word),
                    quote(&reading),
                    quote(particle.as_deref().unwrap_or("")),
                    quote(&page),
                    left.max(0)
                )
            })
            .await;
            let Ok(script) = page else { return };
            let main = inner.clone();
            inner.host.on_main(Box::new(move || main.host.run_script(&script)));
        });
    }

    /// Puts an example's picture, one of those shown, in its thumbnails; removes them if it can't be had
    fn show_example_image(self: &Arc<Self>, url: String) {
        if !lock(&self.example_image_urls).contains(&url) {
            return;
        }
        let inner = self.clone();
        self.example_worker.execute(async move {
            let kept = lock(&inner.example_images).get(&url);
            let src = match kept {
                Some(src) => src,
                None => {
                    let kind = dictionary_images::media_type(&uri_path(&url))
                        .filter(|t| *t != "image/svg+xml")
                        .unwrap_or("image/jpeg");
                    match inner.example_sentences.download(&url).await {
                        Some(bytes) => {
                            let src = format!("data:{kind};base64,{}", base64(&bytes));
                            lock(&inner.example_images).put(url.clone(), src.clone());
                            src
                        }
                        None => String::new(),
                    }
                }
            };
            let main = inner.clone();
            inner.host.on_main(Box::new(move || {
                let src = if src.is_empty() { "null".to_string() } else { quote(&src) };
                main.host.run_script(&format!("setExampleImage({}, {src})", quote(&url)));
            }));
        });
    }

    /// Plays an example's recording, one of those shown
    fn play_example(self: &Arc<Self>, url: String) {
        if !lock(&self.example_audio).contains(&url) {
            return;
        }
        let inner = self.clone();
        self.audio_worker.execute(async move {
            let kept = lock(&inner.downloaded).get(&url).cloned();
            let bytes = match kept {
                Some(bytes) => Some(bytes),
                None => {
                    let bytes = inner.example_sentences.download(&url).await;
                    if let Some(bytes) = &bytes {
                        lock(&inner.downloaded).insert(url.clone(), bytes.clone());
                    }
                    bytes
                }
            };
            let main = inner.clone();
            inner.host.on_main(Box::new(move || {
                let audio = main.audio();
                let volume = audio.volume();
                match bytes {
                    Some(bytes) => main.host.play(bytes, volume),
                    None => main.host.play_fallback(&audio.fallback_sound(), volume),
                }
            }));
        });
    }
}

/// A lookup for the lookup thread ([Inner::find]'s arguments, and its lookup and generation)
struct Find {
    what: String,
    text: String,
    on_result: OnResult,
    no_match: Option<NoMatch>,
    markup: PageMarkup,
    search: SearchJob,
    lookup: u64,
    generation: u64,
}

/// What a card being made does to the notes it duplicates, as it turns out
struct Made {
    replacing: bool,
    target: Option<i64>,
    another: bool,
}

/// What a card is made with besides its data ([Inner::make_card])
struct Making<'m> {
    screenshots: &'m Screenshots,
    cancelled: &'m AtomicBool,
    clipboard: Option<String>,
    context: Option<&'m str>,
    chosen: Option<Duplicate>,
    format: &'m CardFormat,
}

/// `ids` added to `notes`, those not in it yet
fn add_notes(notes: &mut Vec<i64>, ids: &[i64]) {
    for id in ids {
        if !notes.contains(id) {
            notes.push(*id);
        }
    }
}

/// org.json's `JSONArray.optString(i)`: "" if there's none (or null), any other value as text
fn array_string(array: &[Value], i: usize) -> String {
    match array.get(i) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

/// How a card button with `label` shows: [CARD_ADD] its icon (＋ and Anki's card), [CARD_IN_ANKI]
/// not at all, the word having notes, whose Open in Anki shows instead (adding it again,
/// replacing or overwriting them is its long press); else [CARD_TEXT], `label` itself (adding, added).
fn card_kind(state: Option<&FoundState>, index: usize, label: LookupText) -> &'static str {
    let has_notes = state.and_then(|s| s.notes.get(&index)).is_some_and(|n| !n.is_empty());
    match label {
        LookupText::AnkiAdd => CARD_ADD,
        LookupText::AnkiAddAgain | LookupText::AnkiReplace | LookupText::AnkiOverwrite | LookupText::AnkiDuplicate if has_notes => {
            CARD_IN_ANKI
        }
        _ => CARD_TEXT,
    }
}

/// What result `index`'s card button says before it's tapped
fn card_label(state: &FoundState, index: usize, format: &CardFormat) -> LookupText {
    if state.duplicates.get(&index).is_none_or(|d| d.is_empty()) || !format.check_for_duplicates {
        LookupText::AnkiAdd
    } else if replaceable(state, index, format) {
        LookupText::AnkiReplace
    } else if format.overwrites() {
        LookupText::AnkiOverwrite
    } else if format.duplicate_behavior == "prevent" {
        LookupText::AnkiDuplicate
    } else {
        LookupText::AnkiAddAgain
    }
}

/// Whether result `index`'s card replaces the notes it duplicates, none of them studied yet
fn replaceable(state: &FoundState, index: usize, format: &CardFormat) -> bool {
    let notes = state.duplicates.get(&index);
    format.replaces_new() && notes.is_some_and(|n| !n.is_empty() && n.iter().all(|id| state.unstudied.contains(id)))
}

#[cfg(test)]
#[path = "lookup_session_tests.rs"]
mod tests;
