//! Port of the Kotlin core's `anki/CardEdits.kt`.
//!
//! CardEditing's callbacks (Kotlin's `(…, done: (Result<…>) -> Unit) -> Unit`, done on the main
//! thread) take boxed `FnOnce`s with a `Result<_, String>` (the failure's message).

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::anki::card_creator::{CardSentence, Screenshots};
use crate::anki::card_format::CardFormat;
use crate::anki::furigana::html;

/// What was chosen by hand for one card, in the dialog of a long-pressed ＋ Anki: the `sentence`
/// (None: the one around the word; empty: none), its `translation` for {sentence-translation} (None: translated
/// when the card is made), the `hint` for {hint}, the `picture` the screenshot markers get, `tags`
/// besides the format's, another `deck` (None: the format's), `fields` whose text replaces
/// what the format puts in them, by field name, the note's `context` for the format's
/// [CardFormat::context_field] ("": none), and what to do about the notes it duplicates
/// (`duplicate`; None: what the format says).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CardEdits {
    pub sentence: Option<CardSentence>,
    pub translation: Option<String>,
    pub hint: String,
    pub picture: Picture,
    pub tags: Vec<String>,
    pub deck: Option<String>,
    pub fields: IndexMap<String, String>,
    pub context: String,
    pub duplicate: Option<Duplicate>,
}

impl CardEdits {
    /// Only the sentence chosen (Kotlin's `CardEdits(sentence)`)
    pub fn with_sentence(sentence: Option<CardSentence>) -> Self {
        CardEdits {
            sentence,
            ..Default::default()
        }
    }
}

impl Screenshots {
    /// These screenshots as `choice` says: each marker its own, or all the same one. Where the one asked
    /// for is missing (no box or region, or no picture under the text), the whole screen.
    pub fn chosen(&self, choice: Picture) -> Screenshots {
        let screen = || Screenshots::new(self.full.clone(), self.full.clone(), self.full.clone(), self.box_, self.box_);
        match choice {
            Picture::Format => self.clone(),
            Picture::None => Screenshots::default(),
            Picture::Screen => screen(),
            // The box is all of the region, so there's no box to show on it
            Picture::Region => match &self.region {
                Some(region) => Screenshots::new(Some(region.clone()), Some(region.clone()), Some(region.clone()), None, None),
                None => screen(),
            },
            Picture::Picture => match &self.picture {
                Some(picture) => Screenshots::new(
                    Some(picture.clone()),
                    Some(picture.clone()),
                    Some(picture.clone()),
                    self.picture_box,
                    self.picture_box,
                ),
                None => screen(),
            },
        }
    }
}

/// What a card does to the notes it duplicates: takes the place of one not studied yet, is another note, or overwrites one by the fields' overwrite modes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Duplicate {
    Replace,
    New,
    Overwrite,
}

/// Which screenshot every screenshot marker gets ({screenshot}, {screenshot-region},
/// {screenshot-picture} and the boxes on them): each its own (`Format`), the whole `Screen`,
/// the box or `Region`, the `Picture` the text is on, or `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Picture {
    #[default]
    Format,
    Screen,
    Region,
    Picture,
    None,
}

/// A field's text as typed in the dialog, as HTML for the field: its line breaks kept
pub fn field_html(text: &str) -> String {
    html::escape(text).replace('\n', "<br>")
}

/// A callback's answer, on the main thread
pub type Done<T> = Box<dyn FnOnce(Result<T, String>) + Send>;

/// What the dialog of a long-pressed ＋ Anki starts from: the `text` the word was found in, the
/// `sentence` around the `word` in it (each a start and end in `text`, char indices), and the card
/// `format`, whose [CardFormat::edits] say what More offers. `translate` translates a sentence,
/// `decks` asks Anki for its decks and `notes` for the word's notes, all away from the main
/// thread, calling back on it.
pub struct CardEditing {
    pub text: String,
    pub sentence: (usize, usize),
    pub word: (usize, usize),
    pub format: CardFormat,
    pub translate: Box<dyn Fn(String, Done<String>) + Send + Sync>,
    pub decks: Box<dyn Fn(Done<Vec<String>>) + Send + Sync>,
    pub notes: Box<dyn Fn(Done<Vec<WordNote>>) + Send + Sync>,
}

impl CardEditing {
    /// With Kotlin's default `notes`: none
    pub fn new(
        text: impl Into<String>,
        sentence: (usize, usize),
        word: (usize, usize),
        format: CardFormat,
        translate: impl Fn(String, Done<String>) + Send + Sync + 'static,
        decks: impl Fn(Done<Vec<String>>) + Send + Sync + 'static,
    ) -> Self {
        CardEditing {
            text: text.into(),
            sentence,
            word,
            format,
            translate: Box::new(translate),
            decks: Box::new(decks),
            notes: Box::new(|done| done(Ok(Vec::new()))),
        }
    }

    pub fn with_notes(mut self, notes: impl Fn(Done<Vec<WordNote>>) + Send + Sync + 'static) -> Self {
        self.notes = Box::new(notes);
        self
    }

    pub fn word_text(&self) -> String {
        self.text
            .chars()
            .skip(self.word.0)
            .take(self.word.1.saturating_sub(self.word.0))
            .collect()
    }
}

/// A note in Anki with the card's first field, as the card's dialog shows it: its `context` (""
/// for none, and without a [CardFormat::context]) and whether one of its cards is `studied`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WordNote {
    pub id: i64,
    pub context: String,
    pub studied: bool,
}

/// Those of `notes` a card with `context` would duplicate: with that context ("" for none)
pub fn duplicates_of(notes: &[WordNote], context: &str) -> Vec<WordNote> {
    let key = context_key(context);
    notes.iter().filter(|n| n.context == key).cloned().collect()
}

// Java's \s: ASCII whitespace
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\n\x0B\f\r]+").unwrap());

/// A context as contexts are compared: its spaces one, none around it
pub fn context_key(text: &str) -> String {
    SPACES.replace_all(text, " ").trim().to_string()
}
