//! Port of the Kotlin core's `anki/CardCreator.kt`.
//!
//! Async where it waits on Anki, the network or the renderer (a web view): [CardCreator]'s adding
//! and overwriting, [hiroi_markers] (the sentence's translation, the example sentences),
//! [NoteRenderer::render]. What Kotlin runs on a thread of its own meanwhile (the word audio's
//! download) runs as a future polled alongside; the screenshot is encoded where it's needed, on the
//! task that adds the card (Kotlin: on a thread of its own), so an app whose [Screenshot] is slow to
//! encode runs the adding off its UI's executor. Positions in text are char indices.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::future::{Future, poll_fn};
use std::io;
use std::ops::Deref;
use std::pin::{Pin, pin};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::task::Poll;

use indexmap::{IndexMap, IndexSet};
use serde_json::{Map, Value, json};

use crate::anki::anki_backend::{self, AnkiBackend, NewNote};
use crate::anki::anki_connect::AnkiException;
use crate::anki::anki_markers;
use crate::anki::anki_settings::{EXAMPLES_PER_SOURCE, LOSSY_SCREENSHOT_FORMATS};
use crate::anki::card_edits::{self, CardEdits, WordNote, context_key};
use crate::anki::card_format::{self, CardFormat};
use crate::anki::example_sentences::{self, Example, ExampleSentences, Fetch, SOURCES};
use crate::anki::furigana::{self, Segment, html};
use crate::anki::hiroi_styles;
use crate::anki::note_type_styles::NoteTypeStyles;
use crate::anki::style_dedup;
use crate::anki::yomitan_note_data;
use crate::audio::word_audio::{AudioInfo, AudioSource, Found, WordAudio};
use crate::conjugation_table;
use crate::dictionary::dictionary_images::DictionaryMedia;
use crate::dictionary::translator::{FrequencySort, TermGroup};
use crate::dictionary::yomitan::KanjiEntry;
use crate::japanese::deinflector;
use crate::japanese::kanji_parts::KanjiParts;
use crate::japanese::kanji_strokes::{Kanji, KanjiStrokes};
use crate::kanji_cards::{self, Info};
use crate::result_brief;
use crate::kanji_drawings::{self, java_fixed};
use crate::ruby::Ruby;
use crate::sentence_parsing::SentenceParsing;
use crate::share::share_target;
use crate::stats::lookup_history::{LocalDate, Zone, now_millis};
use crate::translation::online_translation::Http;

/// How many examples of a source a card asks for beyond those it has, to take the place of those whose files can't be downloaded
const SPARE_EXAMPLES: usize = 3;

const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "ogg", "opus", "m4a", "aac", "wav", "flac", "webm"];

/// A boxed future that can go to another thread
pub type BoxFuture<'f, T> = Pin<Box<dyn Future<Output = T> + Send + 'f>>;

/// Translates a text, for {sentence-translation}; the reason when it can't
pub type Translate = Arc<dyn Fn(String) -> BoxFuture<'static, Result<String, String>> + Send + Sync>;

/// Downloads a recording for {audio}: the panel's, which keeps those it played
pub type DownloadAudio = Arc<dyn Fn(AudioInfo) -> BoxFuture<'static, Option<Vec<u8>>> + Send + Sync>;

/// Splits a text into words with readings ([furigana::for_text])
pub type Parse = Arc<dyn Fn(&str) -> Vec<Vec<Segment>> + Send + Sync>;

/// A [Translate] of a function that answers at once
pub fn translate_now(translate: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static) -> Translate {
    Arc::new(move |text: String| {
        let answer = translate(&text);
        Box::pin(std::future::ready(answer))
    })
}

/// The time on the clock, as Java's `LocalDateTime` (to the second)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalDateTime {
    pub date: LocalDate,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl LocalDateTime {
    pub fn new(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Self {
        LocalDateTime {
            date: LocalDate::new(year, month, day),
            hour,
            minute,
            second,
        }
    }

    /// `time` (milliseconds since 1970) on the clock in `zone`
    pub fn of_millis(time: i64, zone: &Zone) -> Self {
        let seconds = time.div_euclid(1000) + i64::from(zone.offset_at(time));
        let of_day = seconds.rem_euclid(86_400);
        LocalDateTime {
            date: LocalDate::of_epoch_day(seconds.div_euclid(86_400)),
            hour: (of_day / 3600) as u32,
            minute: (of_day / 60 % 60) as u32,
            second: (of_day % 60) as u32,
        }
    }

    /// {local-time}'s "yyyy-MM-dd HH:mm"
    fn local_time(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            self.date.year, self.date.month, self.date.day, self.hour, self.minute
        )
    }
}

/// Finds example sentences for a card (Kotlin's `ExampleSentences` in [CardData]): any
/// [ExampleSentences] is one, shared with the results so that a card needn't ask again
pub trait Examples: Send + Sync {
    /// [ExampleSentences::find_all]
    fn find_all<'s>(
        &'s self,
        source: &'s str,
        word: &'s str,
        count: usize,
        reading: Option<&'s str>,
    ) -> BoxFuture<'s, Result<Vec<Example>, example_sentences::Error>>;

    /// [ExampleSentences::download]
    fn download<'s>(&'s self, url: &'s str) -> BoxFuture<'s, Option<Vec<u8>>>;
}

impl<F: Fetch> Examples for ExampleSentences<F> {
    fn find_all<'s>(
        &'s self,
        source: &'s str,
        word: &'s str,
        count: usize,
        reading: Option<&'s str>,
    ) -> BoxFuture<'s, Result<Vec<Example>, example_sentences::Error>> {
        Box::pin(ExampleSentences::find_all(self, source, word, count, reading))
    }

    fn download<'s>(&'s self, url: &'s str) -> BoxFuture<'s, Option<Vec<u8>>> {
        Box::pin(ExampleSentences::download(self, url))
    }
}

/// Kotlin's default `ExampleSentences()`: over the network (with `net`), with the sentences on the phone
pub static DEFAULT_EXAMPLES: LazyLock<Arc<dyn Examples>> = LazyLock::new(|| {
    #[cfg(feature = "net")]
    {
        Arc::new(ExampleSentences::new(example_sentences::HttpFetch(
            crate::audio::word_audio::audio_http(),
        )))
    }
    #[cfg(not(feature = "net"))]
    {
        Arc::new(ExampleSentences::new(|_: &str| -> Option<Vec<u8>> { None }))
    }
});

/// What a card is made from: the looked-up `term` and the `text` it was found in, where
/// `start`..`end` is the matched word (char indices). `parse` splits any text (the sentence) into words with
/// readings, for {sentence-furigana}, where `rubies` (the furigana a web page wrote over `text`)
/// don't say ([CardData::furigana]); `selection` is the text selected in the panel.
///
/// Its fields are public, so that one is made with `CardData { …, ..CardData::new(term, text, start, end) }`;
/// what's worked out once for both passes is in [CardData::cache].
pub struct CardData<'a> {
    pub term: TermGroup,
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub document_title: String,
    /// The address of the page the text is from, for {url}; empty outside a browser
    pub url: String,
    /// That address pointing at the section the text is in, for {section-url}: None for `url` (no heading above it has an id)
    pub section_url: Option<String>,
    /// The address of the web page's link the word is in, for {link-url}; empty if it's in none
    pub link_url: String,
    pub parse: Parse,
    pub rubies: Vec<Ruby>,
    pub selection: String,
    /// The result with only the definitions marked in it, and only what's marked of them, for {marked-glossary}; None if none is (`marked_glossary`)
    pub marked: Option<TermGroup>,
    /// The comment written on the word in the results, for {comment}; empty without one
    pub comment: String,
    /// The recording picked in the result's audio menu, for {audio}; else the sources' first
    pub audio: Option<AudioInfo>,
    /// Downloads a recording for {audio}: the panel's, which keeps those it played; None for [WordAudio::download]
    pub download_audio: Option<DownloadAudio>,
    /// Translates a text, for {sentence-translation}; the reason when it can't
    pub translate: Translate,
    /// The frequency dictionary results are sorted by, for {frequency-sort-rank}
    pub frequency_sort: Option<FrequencySort>,
    /// What kanji are built from, for {kanji-parts} and {kanji-glossary}
    pub kanji_parts: Option<&'a KanjiParts>,
    /// Kanji's strokes and trees of parts, for {kanji-strokes} and {kanji-tree}
    pub kanji_strokes: Option<&'a KanjiStrokes>,
    /// The names dictionaries were given (Rename…) by title, for {kanji-glossary}
    pub aliases: IndexMap<String, String>,
    /// Where a video was, as its player showed it ("12:34"), for {playback-time}; empty without one
    pub playback_time: String,
    /// The version of Hiroi and the commit it was built from ("1.0.0 (7e3b759)"), for {hiroi-version}
    pub hiroi_version: String,
    /// The time now, for {local-time}. By default UTC's: core has no time zones, the platform gives its clock's
    pub now: Arc<dyn Fn() -> LocalDateTime + Send + Sync>,
    /// Finds example sentences, for {tatoeba-sentence}, {immersion-kit-sentence} and {example-sentence}
    pub examples: Arc<dyn Examples>,
    /// The sources {example-sentence} takes the first example of, in this order; {example-sentences} theirs, in this order
    pub example_sources: Vec<String>,
    /// How many examples of each source {tatoeba-sentences}, {immersion-kit-sentences} and {example-sentences} have, at most
    pub examples_per_source: usize,
    /// How the sentence is cut out of `text` around the word, for {sentence} and the rest
    pub sentence_parsing: SentenceParsing,
    /// What was chosen by hand for the card (＋ Anki long-pressed): its sentence, translation, hint, tags, fields…
    pub edits: CardEdits,
    /// The rows {conjugations} has (`conjugation_table::CARD_ROWS`'s keys)
    pub conjugation_rows: HashSet<String>,
    /// The screenshot of the box or region as stored in Anki, for {screenshot-region}; set by [CardCreator]
    pub screenshot_region: Option<String>,
    /// The picture the text is on, cut out of the screenshot, as stored in Anki, for {screenshot-picture}; set by [CardCreator]
    pub screenshot_picture: Option<String>,
    /// Where the box or region is in the whole screenshot, for {screenshot-box}; None without one
    pub screenshot_box: Option<ScreenshotBox>,
    /// Where the box or region is in the picture the text is on, for {screenshot-picture-box}; None without one
    pub screenshot_picture_box: Option<ScreenshotBox>,
    /// Whether {kanji-glossary} and {conjugations} are styled inline; false when their styles go
    /// into the note type with the dictionaries' ([hiroi_styles]); set by [CardCreator]
    pub inline_styles: bool,
    /// The examples (their [Example::media]) whose audio or image a field has but couldn't be downloaded; set by [CardCreator]
    pub unusable_examples: HashSet<String>,
    /// The examples' files as stored in Anki, by example and kind ("hiroi_tatoeba_3699447-audio"); set by [CardCreator]
    pub example_media: HashMap<String, String>,
    /// Why an example's file isn't on the card, by example and kind; set by [CardCreator]
    pub example_media_errors: IndexMap<String, String>,
    /// What's worked out once for the card, as both passes need it
    pub cache: CardCache,
}

/// What a [CardData] works out once for both passes: when it's made, its sentence, the
/// sentence's translation and each source's examples ([SPARE_EXAMPLES] more than
/// [CardData::examples_per_source], to take the place of those whose files can't be downloaded)
#[derive(Default)]
pub struct CardCache {
    time: OnceLock<LocalDateTime>,
    sentence: OnceLock<CardSentence>,
    translation: Mutex<Option<Result<String, String>>>,
    examples: Mutex<HashMap<String, Result<Vec<Example>, example_sentences::Error>>>,
}

impl<'a> CardData<'a> {
    /// Kotlin's defaults for the rest: each text one word without a reading, no translation, the
    /// example sources in their order with [EXAMPLES_PER_SOURCE] of each, the default
    /// conjugation rows
    pub fn new(term: TermGroup, text: impl Into<String>, start: usize, end: usize) -> Self {
        CardData {
            term,
            text: text.into(),
            start,
            end,
            document_title: String::new(),
            url: String::new(),
            section_url: None,
            link_url: String::new(),
            parse: Arc::new(|text: &str| vec![vec![Segment::kana(text)]]),
            rubies: Vec::new(),
            selection: String::new(),
            marked: None,
            comment: String::new(),
            audio: None,
            download_audio: None,
            translate: translate_now(|_| Err("No translation here".to_string())),
            frequency_sort: None,
            kanji_parts: None,
            kanji_strokes: None,
            aliases: IndexMap::new(),
            playback_time: String::new(),
            hiroi_version: String::new(),
            now: Arc::new(|| LocalDateTime::of_millis(now_millis(), &Zone::UTC)),
            examples: DEFAULT_EXAMPLES.clone(),
            example_sources: SOURCES.iter().map(|s| s.to_string()).collect(),
            examples_per_source: EXAMPLES_PER_SOURCE as usize,
            sentence_parsing: SentenceParsing::default(),
            edits: CardEdits::default(),
            conjugation_rows: conjugation_table::CARD_DEFAULT.clone(),
            screenshot_region: None,
            screenshot_picture: None,
            screenshot_box: None,
            screenshot_picture_box: None,
            inline_styles: true,
            unusable_examples: HashSet::new(),
            example_media: HashMap::new(),
            example_media_errors: IndexMap::new(),
            cache: CardCache::default(),
        }
    }

    /// {section-url}: the section's address, else the page's
    pub fn section_url(&self) -> &str {
        self.section_url.as_deref().unwrap_or(&self.url)
    }

    /// When the card is made, for {local-time}: once, so both passes have the same
    pub fn time(&self) -> LocalDateTime {
        *self.cache.time.get_or_init(|| (self.now)())
    }

    async fn candidates(&self, source: &str) -> Result<Vec<Example>, example_sentences::Error> {
        if let Some(found) = self.cache.examples.lock().unwrap_or_else(|e| e.into_inner()).get(source) {
            return found.clone();
        }
        let count = self.examples_per_source + SPARE_EXAMPLES;
        let found = self
            .examples
            .find_all(source, &self.term.expression, count, Some(&self.term.reading))
            .await
            .map(|all| all.into_iter().take(count).collect::<Vec<_>>());
        let mut cache = self.cache.examples.lock().unwrap_or_else(|e| e.into_inner());
        cache.entry(source.to_string()).or_insert(found).clone()
    }

    /// `source`'s examples of the word (its dictionary form), [CardData::examples_per_source] at most, without
    /// the [CardData::unusable_examples] (the next take their place), unless all are: none if it has none, an
    /// error if it couldn't be asked
    pub async fn examples_of(&self, source: &str) -> Result<Vec<Example>, example_sentences::Error> {
        let all = self.candidates(source).await?;
        let usable: Vec<Example> = all.iter().filter(|e| !self.unusable_examples.contains(&e.media)).cloned().collect();
        let list = if usable.is_empty() { all } else { usable };
        Ok(list.into_iter().take(self.examples_per_source).collect())
    }

    /// `source`'s example of the word (its dictionary form): None if it has none, an error if it couldn't be asked
    pub async fn example(&self, source: &str) -> Result<Option<Example>, example_sentences::Error> {
        Ok(self.examples_of(source).await?.into_iter().next())
    }

    /// The first example [CardData::example_sources] have, for {example-sentence}, not one of the
    /// [CardData::unusable_examples] unless all are; an error if none has one and one couldn't be asked
    pub async fn first_example(&self) -> Result<Option<Example>, example_sentences::Error> {
        let mut unusable: Option<Example> = None;
        let mut failure: Option<example_sentences::Error> = None;
        for source in &self.example_sources {
            let all = match self.candidates(source).await {
                Ok(all) => all,
                Err(e) => {
                    failure.get_or_insert(e);
                    Vec::new()
                }
            };
            if let Some(usable) = all.iter().find(|e| !self.unusable_examples.contains(&e.media)) {
                return Ok(Some(usable.clone()));
            }
            if unusable.is_none() {
                unusable = all.into_iter().next();
            }
        }
        match (unusable, failure) {
            (Some(e), _) => Ok(Some(e)),
            (None, Some(failure)) => Err(failure),
            (None, None) => Ok(None),
        }
    }

    /// The card's sentence, for {sentence}, {cloze-prefix} and the rest: the one chosen by hand, else the one around the word in `text`
    pub fn sentence(&self) -> &CardSentence {
        self.cache.sentence.get_or_init(|| {
            self.edits.sentence.clone().unwrap_or_else(|| {
                let (from, to) = yomitan_note_data::sentence(&self.text, self.start, self.end, &self.sentence_parsing);
                let text: String = self.text.chars().skip(from).take(to.saturating_sub(from)).collect();
                CardSentence::new(text, self.start.saturating_sub(from))
            })
        })
    }

    /// `part` of the card (its sentence) in words with readings: `parse`'s, with the page's
    /// furigana (`rubies`) over it where it's from `text` ([furigana::with_rubies]).
    pub fn furigana(&self, part: &str) -> Vec<Vec<Segment>> {
        let words = (self.parse)(part);
        let Some(at) = self.place(part) else { return words };
        let length = part.chars().count();
        let over: Vec<Ruby> = self
            .rubies
            .iter()
            .filter(|r| r.start >= at && r.end <= at + length)
            .map(|r| Ruby::new(r.start - at, r.end - at, r.reading.clone()))
            .collect();
        furigana::with_rubies(part, &words, &over)
    }

    /// Where `part` is in `text`: where the sentence was cut out if it's there, else where it is nearest the word; None if it isn't, or there are no `rubies`
    fn place(&self, part: &str) -> Option<usize> {
        if self.rubies.is_empty() || part.is_empty() {
            return None;
        }
        let text: Vec<char> = self.text.chars().collect();
        let part: Vec<char> = part.chars().collect();
        let at = |i: usize| text.get(i..i + part.len()) == Some(&part[..]);
        if let Some(sentence_at) = self.start.checked_sub(self.sentence().offset)
            && at(sentence_at)
        {
            return Some(sentence_at);
        }
        (0..text.len()).filter(|&i| at(i)).min_by_key(|&i| i.abs_diff(self.start))
    }

    /// The sentence's translation, made once for the card (both passes need it), unless it was written for it; none for a card without a sentence
    pub async fn sentence_translation(&self) -> Result<String, String> {
        if let Some(translation) = &self.edits.translation {
            return Ok(translation.clone());
        }
        if let Some(done) = self.cache.translation.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return done.clone();
        }
        let text = self.sentence().text.clone();
        let translation = if text.trim().is_empty() {
            Ok(String::new())
        } else {
            (self.translate)(text.trim().to_string()).await
        };
        self.cache
            .translation
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(translation)
            .clone()
    }
}

/// A card's sentence: its `text`, with the word looked up starting at `offset` (a char index); empty for a card without one
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct CardSentence {
    pub text: String,
    pub offset: usize,
}

impl CardSentence {
    pub fn new(text: impl Into<String>, offset: usize) -> Self {
        CardSentence { text: text.into(), offset }
    }
}

/// A screenshot for a card, which can be stored in any of `anki_settings::SCREENSHOT_FORMATS`; `quality` (0–100) is for the lossy ones
pub trait Screenshot: Send + Sync {
    /// Its bytes in `format`; an error fails the card (Kotlin's encode threw)
    fn encode(&self, format: &str, quality: i32) -> io::Result<Vec<u8>>;
}

impl<F: Fn(&str, i32) -> Vec<u8> + Send + Sync> Screenshot for F {
    fn encode(&self, format: &str, quality: i32) -> io::Result<Vec<u8>> {
        Ok(self(format, quality))
    }
}

/// The screenshots a card can have: the `full` screen, its `region` with the text (the box or
/// region) for {screenshot-region}, and the `picture` the text is on for {screenshot-picture};
/// and where the `box_` or region is in the full one, for {screenshot-box}, and in the picture
/// (`picture_box`), for {screenshot-picture-box}.
#[derive(Clone, Default)]
pub struct Screenshots {
    pub full: Option<Arc<dyn Screenshot>>,
    pub region: Option<Arc<dyn Screenshot>>,
    pub picture: Option<Arc<dyn Screenshot>>,
    pub box_: Option<ScreenshotBox>,
    pub picture_box: Option<ScreenshotBox>,
}

impl Screenshots {
    pub fn new(
        full: Option<Arc<dyn Screenshot>>,
        region: Option<Arc<dyn Screenshot>>,
        picture: Option<Arc<dyn Screenshot>>,
        box_: Option<ScreenshotBox>,
        picture_box: Option<ScreenshotBox>,
    ) -> Self {
        Screenshots {
            full,
            region,
            picture,
            box_,
            picture_box,
        }
    }

    /// Just the whole screen (Kotlin's `add(data, screenshot)`)
    pub fn full(full: Option<Arc<dyn Screenshot>>) -> Self {
        Screenshots {
            full,
            ..Default::default()
        }
    }
}

impl fmt::Debug for Screenshots {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Screenshots")
            .field("full", &self.full.is_some())
            .field("region", &self.region.is_some())
            .field("picture", &self.picture.is_some())
            .field("box_", &self.box_)
            .field("picture_box", &self.picture_box)
            .finish()
    }
}

/// Where the box tapped (around the boxes joined to it) is in a screenshot (the whole one, {screenshot},
/// or the picture cut out of it, {screenshot-picture}), in its pixels: from `left`, `top` to
/// `right`, `bottom` of a screenshot `width` × `height` (the part on it, if it reaches beyond).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScreenshotBox {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub width: i32,
    pub height: i32,
}

impl ScreenshotBox {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32, width: i32, height: i32) -> Self {
        ScreenshotBox {
            left,
            top,
            right,
            bottom,
            width,
            height,
        }
    }

    /// As CSS that puts an absolutely positioned element over the screenshot on it, in percent
    /// of the screenshot, so whatever size the card shows it at: "left: 4.17%; top: 61.5%;
    /// width: 91.67%; height: 6.25%;" (more CSS can follow it)
    pub fn css(&self) -> String {
        let percent = |part: i32, whole: i32| {
            let s = java_fixed(100.0 * part as f64 / whole as f64, 2);
            format!("{}%", s.trim_end_matches('0').trim_end_matches('.'))
        };
        format!(
            "left: {}; top: {}; width: {}; height: {};",
            percent(self.left, self.width),
            percent(self.top, self.height),
            percent(self.right - self.left, self.width),
            percent(self.bottom - self.top, self.height)
        )
    }
}

/// A card format's fields filled for a card: `errors` are templates that failed (their field
/// shows {marker-render-error}, as in Yomitan); `requirements` the media the fields need (Yomitan's requirement objects).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RenderedNote {
    pub fields: IndexMap<String, String>,
    pub errors: Vec<String>,
    pub requirements: Vec<Value>,
}

impl RenderedNote {
    pub fn new(fields: IndexMap<String, String>, errors: Vec<String>, requirements: Vec<Value>) -> Self {
        RenderedNote {
            fields,
            errors,
            requirements,
        }
    }
}

/// Fills a card format's fields: Yomitan's templates ([YomitanRenderer](crate::anki::yomitan_renderer::YomitanRenderer)) in the app. Without
/// `media` it's the first pass, which also tells which media are needed; with it, the fields
/// get those media's names. Async: Yomitan's templates run in a web view, which answers later.
/// Any `Fn(&CardData, Option<&[Value]>, Option<&Value>) -> RenderedNote` is one.
pub trait NoteRenderer: Send + Sync {
    fn render(
        &self,
        data: &CardData<'_>,
        requirements: Option<&[Value]>,
        media: Option<&Value>,
    ) -> impl Future<Output = io::Result<RenderedNote>> + Send;
}

impl<F: Fn(&CardData<'_>, Option<&[Value]>, Option<&Value>) -> RenderedNote + Send + Sync> NoteRenderer for F {
    fn render(
        &self,
        data: &CardData<'_>,
        requirements: Option<&[Value]>,
        media: Option<&Value>,
    ) -> impl Future<Output = io::Result<RenderedNote>> + Send {
        std::future::ready(Ok(self(data, requirements, media)))
    }
}

/// `fields`' text with each `{marker}` of `values` replaced, in their order
fn replaced(text: &str, values: &[(String, String)]) -> String {
    values.iter().fold(text.to_string(), |t, (marker, html)| t.replace(marker, html))
}

/// Fills Hiroi's own markers ([anki_markers::HIROI_MARKERS]) in `fields` before Yomitan's templates
/// fill theirs, each only if a field has it (the sentence is translated only then). Also says why
/// {sentence-translation} is empty, if it is.
pub async fn hiroi_markers(fields: &IndexMap<String, String>, data: &CardData<'_>) -> (IndexMap<String, String>, Option<String>) {
    hiroi_markers_with(fields, data, &IndexMap::new()).await
}

/// [hiroi_markers] with `languages`: the dictionaries' languages, for {glossary-summary}
/// ([result_brief::languages]).
pub async fn hiroi_markers_with(
    fields: &IndexMap<String, String>,
    data: &CardData<'_>,
    languages: &IndexMap<String, String>,
) -> (IndexMap<String, String>, Option<String>) {
    let used: Vec<&String> = anki_markers::HIROI_MARKERS
        .iter()
        .filter(|marker| {
            let braced = format!("{{{marker}}}");
            fields.values().any(|v| v.contains(&braced))
        })
        .collect();
    if used.is_empty() {
        return (fields.clone(), None);
    }
    let mut errors: IndexSet<String> = IndexSet::new();
    let mut values: Vec<(String, String)> = Vec::new();
    for marker in used {
        let value = match marker.as_str() {
            "sentence-translation" => match data.sentence_translation().await {
                Ok(translation) => marker_html(&translation),
                Err(e) => {
                    errors.insert(format!("sentence-translation: {e}"));
                    String::new()
                }
            },
            "kanji-meanings" => kanji_lines(&data.term, |kanji| {
                let meanings = kanji_cards::info(kanji).meanings;
                (!meanings.is_empty()).then(|| meanings.join(", "))
            }),
            // On and kun readings, else the readings in words of a dictionary that has only those (JPDB's)
            "kanji-readings" => {
                let lines = kanji_lines(&data.term, |kanji| readings_line(kanji, false));
                if lines.is_empty() {
                    kanji_lines(&data.term, |kanji| readings_line(kanji, true))
                } else {
                    lines
                }
            }
            "kanji-parts" => match data.kanji_parts {
                // Every kanji of the word, whether a kanji dictionary has it or not
                Some(parts) => distinct_characters(&data.term.expression)
                    .iter()
                    .filter_map(|kanji| parts.line(kanji).map(|line| marker_html(&format!("{kanji}: {line}"))))
                    .collect::<Vec<_>>()
                    .join("<br>"),
                None => String::new(),
            },
            "kanji-glossary" => kanji_glossary(data),
            // Each kanji of the word drawn: its strokes in order, numbered; its tree of parts (none for one without parts)
            "kanji-strokes" => kanji_drawings(data, |k| Some(kanji_drawings::stroke_order(k, false))),
            "kanji-tree" => kanji_drawings(data, |k| (!k.tree.parts.is_empty()).then(|| kanji_drawings::tree(k, false))),
            "conjugation-description" => data
                .term
                .inflections
                .iter()
                .map(|name| {
                    marker_html(&match deinflector::description(name) {
                        Some(description) => format!("{name}: {}", description.replace('\n', " ")),
                        None => name.clone(),
                    })
                })
                .collect::<Vec<_>>()
                .join("<br>"),
            // The word's conjugation table, the form looked up in bold, and its intransitive or transitive partner; empty for a word that doesn't conjugate
            "conjugations" => {
                let tables = conjugation_table::of(&data.term);
                let bold: Vec<String> = conjugation_table::find(&tables, &data.term).map(|f| f.text).into_iter().collect();
                let pairs = conjugation_table::pairs(&data.term, &tables);
                conjugation_table::html_with(&tables, &bold, true, &pairs, &data.conjugation_rows, data.inline_styles)
            }
            "text-block" => marker_html(data.text.trim()),
            // The text block around the word ({cloze-body} is the word as it is there), as {cloze-prefix} and {cloze-suffix} are the sentence around it
            "text-block-prefix" => {
                let before: String = data.text.chars().take(data.start).collect();
                marker_html(before.trim_start())
            }
            "text-block-suffix" => {
                let after: String = data.text.chars().skip(data.end).collect();
                marker_html(after.trim_end())
            }
            "local-time" => data.time().local_time(),
            "frequency-sort-rank" => frequency_sort_rank(data).map(|r| r.to_string()).unwrap_or_default(),
            "screenshot-region" => data.screenshot_region.as_ref().map(|s| image_html(s)).unwrap_or_default(),
            "screenshot-picture" => data.screenshot_picture.as_ref().map(|s| image_html(s)).unwrap_or_default(),
            "screenshot-box" => data.screenshot_box.map(|b| b.css()).unwrap_or_default(),
            "screenshot-picture-box" => data.screenshot_picture_box.map(|b| b.css()).unwrap_or_default(),
            "playback-time" => marker_html(&data.playback_time),
            "section-url" => link_html(data.section_url()),
            "section-url-plain" => marker_html(data.section_url()),
            "link-url" => link_html(&data.link_url),
            "link-url-plain" => marker_html(&data.link_url),
            "hiroi-version" => marker_html(&data.hiroi_version),
            "comment" => marker_html(&data.comment),
            "hint" => marker_html(&data.edits.hint),
            "word-link" => html::escape(&word_link(&data.term.expression, &data.term.reading)),
            "glossary-summary" => glossary_summary(data, languages, false),
            "glossary-summary-plain" => glossary_summary(data, languages, true),
            m if anki_markers::EXAMPLE_LIST_MARKERS.iter().any(|l| l == m) => {
                example_list(data, m.strip_suffix("-sentences").unwrap_or(m), &mut errors).await
            }
            m => match anki_markers::example_marker(m) {
                Some((source, part)) => example_field(data, &source, &part, &mut errors).await,
                None => String::new(),
            },
        };
        values.push((format!("{{{marker}}}"), value));
    }
    let error = (!errors.is_empty()).then(|| errors.iter().cloned().collect::<Vec<_>>().join("\n"));
    (
        fields
            .iter()
            .map(|(name, value)| (name.clone(), replaced(value, &values)))
            .collect(),
        error,
    )
}

/// An example sentence's field (`part`: "sentence", "furigana", "translation", "audio", "image" or
/// "source") from `source`'s example, or for "example" the first one the sources have. A source
/// that failed goes to `errors`, once for each source; none found is no error, the field is just empty.
async fn example_field(data: &CardData<'_>, source: &str, part: &str, errors: &mut IndexSet<String>) -> String {
    let name = format!("{source}-sentence");
    let result = if source == "example" {
        data.first_example().await
    } else {
        data.example(source).await
    };
    let example = match result {
        Ok(Some(example)) => example,
        Ok(None) => return String::new(),
        Err(e) => {
            errors.insert(format!("{name}: {e}"));
            return String::new();
        }
    };
    let mut media = |kind: &str| example_media(data, &example, kind, &format!("{name}-{kind}"), errors);
    match part {
        // The word in bold, as {cloze-body} would be
        "sentence" => bold_sentence(&example),
        "furigana" => marker_html(&example.furigana),
        "translation" => marker_html(&example.translation),
        "audio" => media("audio").map(|m| format!("[sound:{m}]")).unwrap_or_default(),
        "image" => media("image").map(|m| image_html(&m)).unwrap_or_default(),
        "source" => example.credit.replace('{', "&#123;"),
        _ => String::new(),
    }
}

/// {glossary-summary}: the word's meanings as the word in short has them ([result_brief::meanings_of]),
/// of the definitions marked if some are: a line for each language, English without a label and
/// others with their code (DE), not a flag, which Windows doesn't draw. In classes a note type's
/// Styling can hide or style: hiroi-summary round it, hiroi-summary-line for each line (with its
/// lang), hiroi-summary-language for the code. `plain`: the lines as text, a <br> between them.
/// Empty without meanings.
fn glossary_summary(data: &CardData<'_>, languages: &IndexMap<String, String>, plain: bool) -> String {
    let meanings = result_brief::meanings_of(data.marked.as_ref().unwrap_or(&data.term), languages);
    if meanings.is_empty() {
        return String::new();
    }
    if plain {
        return meanings
            .iter()
            .map(|m| marker_html(&m.label(false).into_iter().chain([m.text.clone()]).collect::<Vec<_>>().join(" ")))
            .collect::<Vec<_>>()
            .join("<br>");
    }
    let lines: String = meanings
        .iter()
        .map(|m| {
            let lang = m.language.as_ref().map(|l| format!(" lang=\"{}\"", html::escape(l))).unwrap_or_default();
            let label = m
                .label(false)
                .map(|l| format!("<span class=\"hiroi-summary-language\">{}</span> ", marker_html(&l)))
                .unwrap_or_default();
            format!("<div class=\"hiroi-summary-line\"{lang}>{label}{}</div>", marker_html(&m.text))
        })
        .collect();
    format!("<div class=\"hiroi-summary\">{lines}</div>")
}

/// {word-link}: hiroi://word?term=…&reading=…, which opens the search page on just that word
/// (Hiroi's manifest has it), as Akebi's akebi://word links do.
pub fn word_link(expression: &str, reading: &str) -> String {
    let reading = if reading.is_empty() || reading == expression {
        String::new()
    } else {
        format!("&reading={}", share_target::encode(reading))
    };
    format!("hiroi://word?term={}{reading}", share_target::encode(expression))
}

/// `text` as HTML, and with no { left that Yomitan would take for a marker
fn marker_html(text: &str) -> String {
    html::escape(text).replace('\n', "<br>").replace('{', "&#123;")
}

fn image_html(file: &str) -> String {
    format!("<img src=\"{}\">", html::escape(file))
}

/// A link to `url` that shows it, as {url} is; empty without one
fn link_html(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let url = marker_html(url);
    format!("<a href=\"{url}\">{url}</a>")
}

/// `example`'s sentence with the word in bold, as {cloze-body} would be
fn bold_sentence(example: &Example) -> String {
    let Some(word) = &example.word else {
        return marker_html(&example.sentence);
    };
    let chars: Vec<char> = example.sentence.chars().collect();
    let part = |from: usize, to: usize| -> String { chars[from.min(chars.len())..to.min(chars.len())].iter().collect() };
    format!(
        "{}<b>{}</b>{}",
        marker_html(&part(0, word.start)),
        marker_html(&part(word.start, word.end)),
        marker_html(&part(word.end, chars.len()))
    )
}

/// `example`'s `kind` of file ("audio", "image") as stored in Anki; why it isn't goes to `errors` as `name`'s
fn example_media(data: &CardData<'_>, example: &Example, kind: &str, name: &str, errors: &mut IndexSet<String>) -> Option<String> {
    let key = format!("{}-{kind}", example.media);
    if let Some(error) = data.example_media_errors.get(&key) {
        errors.insert(format!("{name}: {error}"));
    }
    data.example_media.get(&key).cloned()
}

/// The examples of `source` ("tatoeba", "immersion-kit"; "example": each of the sources in their
/// order), [CardData::examples_per_source] of each at most, as boxes laid out as Hiroi's note types
/// lay out one example: its picture, the sentence (with furigana where there's some, the word in
/// bold in a template for a script to mark it, and its audio), the translation and where it's
/// from. A source that failed goes to `errors`; none found is no error.
async fn example_list(data: &CardData<'_>, source: &str, errors: &mut IndexSet<String>) -> String {
    let name = format!("{source}-sentences");
    let sources: Vec<String> = if source == "example" {
        data.example_sources.clone()
    } else {
        vec![source.to_string()]
    };
    let mut examples: Vec<Example> = Vec::new();
    for s in &sources {
        match data.examples_of(s).await {
            Ok(list) => examples.extend(list),
            Err(e) => {
                errors.insert(format!("{name}: {}: {e}", example_sentences::label(s)));
            }
        }
    }
    let mut out = String::new();
    for example in &examples {
        out.push_str("<div class=\"hiroi-example\" data-source=\"");
        out.push_str(&example.source);
        out.push_str("\">");
        if let Some(image) = example_media(data, example, "image", &format!("{name}-image"), errors) {
            out.push_str("<div class=\"hiroi-example-image image tappable\"><img src=\"");
            out.push_str(&html::escape(&image));
            out.push_str("\"></div>");
        }
        out.push_str("<div class=\"hiroi-example-sentence\" lang=\"ja\">");
        out.push_str(&if example.furigana.is_empty() {
            bold_sentence(example)
        } else {
            example_sentences::ruby_html(&marker_html(&example.furigana))
        });
        out.push_str("<template class=\"hiroi-example-plain\">");
        out.push_str(&bold_sentence(example));
        out.push_str("</template>");
        if let Some(audio) = example_media(data, example, "audio", &format!("{name}-audio"), errors) {
            out.push_str("[sound:");
            out.push_str(&audio);
            out.push(']');
        }
        out.push_str("</div>");
        if !example.translation.is_empty() {
            out.push_str("<div class=\"hiroi-example-translation\">");
            out.push_str(&marker_html(&example.translation));
            out.push_str("</div>");
        }
        out.push_str("<div class=\"hiroi-example-source\">");
        out.push_str(&example.credit.replace('{', "&#123;"));
        out.push_str("</div></div>");
    }
    out
}

/// `kanji`'s on and kun readings ("On ショク、ジキ · Kun く.う"), or with `usage` its readings in words ("Readings そん(68%)、そこ(29%)")
fn readings_line(kanji: &KanjiEntry, usage: bool) -> Option<String> {
    let readings = kanji_cards::info(kanji).readings;
    let groups: Vec<(&str, &str)> = if usage {
        vec![("Readings", kanji_cards::USAGE)]
    } else {
        vec![("On", kanji_cards::ON), ("Kun", kanji_cards::KUN)]
    };
    let lines: Vec<String> = groups
        .into_iter()
        .filter_map(|(label, kind)| {
            let of_kind: Vec<String> = readings
                .iter()
                .filter(|r| r.kind == kind)
                .map(|r| format!("{}{}", r.text, r.share_text().map(|s| format!("({s})")).unwrap_or_default()))
                .collect();
            (!of_kind.is_empty()).then(|| format!("{label} {}", of_kind.join("、")))
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join(" · "))
}

/// A line per kanji of `term`'s word ("食: eat, food"), from the first kanji dictionary (in their
/// order) that `line` has something for; kanji none has anything for are left out.
fn kanji_lines(term: &TermGroup, line: impl Fn(&KanjiEntry) -> Option<String>) -> String {
    let mut by_character: IndexMap<&str, Vec<&KanjiEntry>> = IndexMap::new();
    for kanji in &term.kanji {
        by_character.entry(kanji.character.as_str()).or_default().push(kanji);
    }
    by_character
        .iter()
        .filter_map(|(character, entries)| {
            entries
                .iter()
                .find_map(|e| line(e))
                .map(|l| marker_html(&format!("{character}: {l}")))
        })
        .collect::<Vec<_>>()
        .join("<br>")
}

/// The characters of `text`, each once, in their order
fn distinct_characters(text: &str) -> Vec<String> {
    text.chars().map(String::from).collect::<IndexSet<_>>().into_iter().collect()
}

/// {kanji-glossary}: the kanji of the word, a box each: every kanji dictionary's part on its own
/// (its meanings, readings, numbers, the words written with the kanji and its notes), then the
/// frequency dictionaries' ranks, its parts and the kanji built with it. Each item says what it is,
/// so that a note type's script can combine the dictionaries as the results' Kanji ▸ tag does: its
/// class, and a reading its data-kind (on, kun, usage: a reading in words), data-key (the same
/// reading's in any dictionary, [kanji_cards::Reading::key]) and data-share (its share of words in
/// percent), a number its data-stat. Styled inline, so it needs nothing from the note type, unless
/// its styles go there ([CardData::inline_styles], [hiroi_styles]).
fn kanji_glossary(data: &CardData<'_>) -> String {
    let mut out = String::new();
    let inline = data.inline_styles;
    for character in kanji_cards::characters(&data.term, data.kanji_parts) {
        out.push_str("<div class=\"kanji-card\" data-character=\"");
        out.push_str(&attribute(&character));
        out.push('"');
        out.push_str(&hiroi_styles::KANJI_CARD.attribute(inline));
        out.push('>');
        out.push_str("<div class=\"kanji-character\" lang=\"ja\"");
        out.push_str(&hiroi_styles::KANJI_CHARACTER.attribute(inline));
        out.push('>');
        out.push_str(&marker_html(&character));
        out.push_str("</div><div class=\"kanji-info\">");
        let entries: Vec<&KanjiEntry> = data.term.kanji.iter().filter(|k| k.character == character).collect();
        for kanji in &entries {
            kanji_dictionary(&mut out, &kanji_cards::info(kanji), &data.aliases, inline);
        }
        // Each kanji dictionary's entry has the frequency dictionaries' ranks: once
        let mut seen = HashSet::new();
        let ranks: Vec<_> = entries
            .iter()
            .flat_map(|e| &e.frequencies)
            .filter(|(d, _)| seen.insert(d.clone()))
            .collect();
        if !ranks.is_empty() {
            out.push_str("<div class=\"kanji-frequencies\"");
            out.push_str(&hiroi_styles::KANJI_FREQUENCIES.attribute(inline));
            out.push('>');
            out.push_str(
                &ranks
                    .iter()
                    .map(|(dictionary, f)| {
                        let name = data.aliases.get(dictionary).unwrap_or(dictionary);
                        format!(
                            "<span class=\"kanji-frequency\" data-dictionary=\"{}\">{}</span>",
                            attribute(dictionary),
                            marker_html(&format!("{name} {}", f.display))
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · "),
            );
            out.push_str("</div>");
        }
        if let Some(parts) = data.kanji_parts {
            kanji_parts_html(&mut out, parts, &character, inline);
        }
        out.push_str("</div></div>");
    }
    out
}

/// What one kanji dictionary (`info`) says of a kanji, in {kanji-glossary}: its name, meanings, readings, numbers, words and notes
fn kanji_dictionary(out: &mut String, info: &Info, aliases: &IndexMap<String, String>, inline: bool) {
    out.push_str("<div class=\"kanji-dictionary\" data-dictionary=\"");
    out.push_str(&attribute(&info.dictionary));
    out.push('"');
    out.push_str(&hiroi_styles::KANJI_DICTIONARY.attribute(inline));
    out.push('>');
    out.push_str("<div class=\"kanji-meanings\"");
    out.push_str(&hiroi_styles::KANJI_MEANINGS.attribute(inline));
    out.push('>');
    out.push_str("<span class=\"kanji-source\"");
    out.push_str(&hiroi_styles::KANJI_SOURCE.attribute(inline));
    out.push('>');
    out.push_str(&marker_html(aliases.get(&info.dictionary).unwrap_or(&info.dictionary)));
    out.push_str("</span>");
    if !info.meanings.is_empty() {
        out.push(' ');
        out.push_str(
            &info
                .meanings
                .iter()
                .map(|m| format!("<span class=\"kanji-meaning\">{}</span>", marker_html(m)))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    out.push_str("</div>");
    let readings: Vec<(&str, Vec<&kanji_cards::Reading>)> =
        [("On", kanji_cards::ON), ("Kun", kanji_cards::KUN), ("Readings", kanji_cards::USAGE)]
            .into_iter()
            .map(|(label, kind)| (label, info.readings.iter().filter(|r| r.kind == kind).collect::<Vec<_>>()))
            .filter(|(_, list)| !list.is_empty())
            .collect();
    if !readings.is_empty() {
        out.push_str(&format!("<div class=\"kanji-readings\" lang=\"ja\"{}>", hiroi_styles::KANJI_READINGS.attribute(inline)));
        out.push_str(
            &readings
                .iter()
                .map(|(label, list)| {
                    let items: Vec<String> = list
                        .iter()
                        .map(|reading| {
                            let share = reading.share_text();
                            format!(
                                "<span class=\"kanji-reading\" data-kind=\"{}\" data-key=\"{}\"{}>{}</span>{}",
                                reading.kind,
                                attribute(&reading.key()),
                                share
                                    .as_ref()
                                    .map(|s| format!(" data-share=\"{}\"", attribute(s.strip_suffix('%').unwrap_or(s))))
                                    .unwrap_or_default(),
                                marker_html(&reading.text),
                                share
                                    .as_ref()
                                    .map(|s| format!(" <span class=\"kanji-share\">{}</span>", marker_html(s)))
                                    .unwrap_or_default()
                            )
                        })
                        .collect();
                    format!("<b>{label}</b> {}", items.join("、"))
                })
                .collect::<Vec<_>>()
                .join(" · "),
        );
        out.push_str("</div>");
    }
    if !info.stats.is_empty() {
        out.push_str(&format!("<div class=\"kanji-numbers\"{}>", hiroi_styles::KANJI_NUMBERS.attribute(inline)));
        out.push_str(
            &info
                .stats
                .iter()
                .map(|(stat, text)| {
                    format!(
                        "<span class=\"kanji-number\" data-stat=\"{}\">{}</span>",
                        attribute(stat),
                        marker_html(text)
                    )
                })
                .collect::<Vec<_>>()
                .join(" · "),
        );
        out.push_str("</div>");
    }
    if !info.words.is_empty() {
        out.push_str(&format!("<div class=\"kanji-words\" lang=\"ja\"{}><b>Words</b> ", hiroi_styles::KANJI_WORDS.attribute(inline)));
        out.push_str(
            &info
                .words
                .iter()
                .map(|w| format!("<span class=\"kanji-word\">{}</span>", marker_html(w)))
                .collect::<Vec<_>>()
                .join("、"),
        );
        out.push_str("</div>");
    }
    for (label, text) in &info.notes {
        out.push_str("<div class=\"kanji-note\" data-label=\"");
        out.push_str(&attribute(label));
        out.push_str(&format!("\" lang=\"ja\"{}><b>", hiroi_styles::KANJI_NOTE.attribute(inline)));
        out.push_str(&marker_html(label));
        out.push_str("</b> ");
        out.push_str(&marker_html(text));
        out.push_str("</div>");
    }
    out.push_str("</div>");
}

/// `text` in an attribute, with no { left that Yomitan would take for a marker
fn attribute(text: &str) -> String {
    html::escape(text).replace('{', "&#123;")
}

/// What `draw` makes of each kanji of `data`'s word whose strokes are known, whether a kanji
/// dictionary has it or not, side by side; empty without them.
fn kanji_drawings(data: &CardData<'_>, draw: impl Fn(&Kanji) -> Option<String>) -> String {
    let Some(strokes) = data.kanji_strokes else { return String::new() };
    distinct_characters(&data.term.expression)
        .iter()
        .filter_map(|c| strokes.get(c).and_then(|k| draw(&k)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What `character` is built from ("Parts 亻(人) + 動") and the kanji built with it ("Used in", the commonest first, the rest folded)
fn kanji_parts_html(out: &mut String, data: &KanjiParts, character: &str, inline: bool) {
    let parts = data.parts(character);
    let used_in = data.used_in(character);
    if parts.is_empty() && used_in.is_empty() {
        return;
    }
    let label = hiroi_styles::KANJI_PARTS_LABEL.attribute(inline);
    out.push_str("<div class=\"kanji-parts\" lang=\"ja\"");
    out.push_str(&hiroi_styles::KANJI_PARTS.attribute(inline));
    out.push('>');
    if !parts.is_empty() {
        out.push_str(&format!("<div><b{label}>Parts</b> "));
        out.push_str(&marker_html(&parts.iter().map(|p| p.label()).collect::<Vec<_>>().join(" + ")));
        out.push_str("</div>");
    }
    if !used_in.is_empty() {
        out.push_str(&format!("<div><b{label}>Used in</b> "));
        out.push_str(&marker_html(
            &used_in.iter().take(kanji_cards::USED_IN).cloned().collect::<Vec<_>>().join(" "),
        ));
        if used_in.len() > kanji_cards::USED_IN {
            out.push_str(&format!(
                " <details{}><summary{}>+",
                hiroi_styles::KANJI_PARTS_MORE.attribute(inline),
                hiroi_styles::KANJI_PARTS_MORE_SUMMARY.attribute(inline)
            ));
            out.push_str(&(used_in.len() - kanji_cards::USED_IN).to_string());
            out.push_str("</summary>");
            out.push_str(&marker_html(&used_in[kanji_cards::USED_IN..].join(" ")));
            out.push_str("</details>");
        }
        out.push_str("</div>");
    }
    out.push_str("</div>");
}

/// The word's number as results are sorted ([FrequencySort::rank]): one dictionary's lowest for ranks, its highest for
/// occurrence counts, or the lists' average rank; by its spelling's only if the text had kanji ([FrequencySort::written])
fn frequency_sort_rank(data: &CardData<'_>) -> Option<i32> {
    data.frequency_sort
        .as_ref()?
        .rank(&data.term.meta, Some(&data.term.reading), FrequencySort::written(&data.term.source))
}

/// Why a card wasn't added or overwritten
#[derive(Debug)]
pub enum Error {
    /// Duplicates are prevented, and it would be one (Kotlin's DuplicateNoteException)
    Duplicate,
    /// It was cancelled before it went to Anki (Kotlin's CancellationException)
    Cancelled,
    /// Anki, the renderer or a file failed (Kotlin's IOException; AnkiConnect's own errors are [AnkiException]s in it)
    Io(io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Duplicate => f.write_str("Already in Anki"),
            Error::Cancelled => f.write_str("Cancelled"),
            Error::Io(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// An added or overwritten note, and the templates that failed on it; `styles_changed`: its
/// dictionary stylesheets went to [NoteTypeStyles] and changed them (the note type needs them).
/// With the note type updated by Hiroi: `note_type_updated` if its Styling changed, or
/// `note_type_error` if that failed (the note is there all the same). (Kotlin's `CardCreator.Result`)
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddResult {
    pub note_id: i64,
    pub errors: Vec<String>,
    pub styles_changed: bool,
    pub note_type_updated: bool,
    pub note_type_error: Option<String>,
}

/// A future run while the main work waits, as Kotlin's background thread: polled alongside it
/// ([meanwhile]) and awaited when its result is needed
struct Background<'f, T> {
    future: Option<BoxFuture<'f, T>>,
    result: Option<T>,
}

impl<'f, T> Background<'f, T> {
    fn new(future: Option<BoxFuture<'f, T>>) -> Self {
        Background { future, result: None }
    }

    /// What it made, waiting for it if it isn't done; None if there was none
    async fn take(&mut self) -> Option<T> {
        match self.future.take() {
            Some(future) => Some(future.await),
            None => self.result.take(),
        }
    }
}

/// `main`'s result, `side` run meanwhile as far as it gets
async fn meanwhile<T, M: Future>(main: M, side: &mut Background<'_, T>) -> M::Output {
    let mut main = pin!(main);
    poll_fn(|cx| {
        if let Some(future) = side.future.as_mut()
            && let Poll::Ready(result) = future.as_mut().poll(cx)
        {
            side.result = Some(result);
            side.future = None;
        }
        main.as_mut().poll(cx)
    })
    .await
}

/// A recording's bytes: by the panel's `download` if there's one, else by `audio`
async fn download_with<H: Http>(audio: &WordAudio<H>, download: Option<&DownloadAudio>, info: &AudioInfo) -> Option<Vec<u8>> {
    match download {
        Some(download) => download(info.clone()).await,
        None => audio.download(info).await,
    }
}

/// Never cancelled (Kotlin's default `cancelled`)
pub fn never_cancelled() -> bool {
    false
}

/// Makes an Anki note from a lookup, with the user's card format, and finds the notes it would
/// duplicate. Fields are filled as Yomitan fills them, in two passes: the first tells which
/// media the fields need (word audio, screenshot, clipboard, sentence furigana, ...), which are
/// stored in Anki before the second. `anki` is Anki as anything that derefs to an [AnkiBackend]:
/// borrowed (`&B`), or held for as long as the creator lives (`Arc<B>`, a creator the app keeps).
pub struct CardCreator<'a, A, R, H> {
    format: CardFormat,
    anki: A,
    renderer: R,
    word_audio: bool,
    clipboard: Box<dyn Fn() -> Option<String> + Send + Sync + 'a>,
    /// A dictionary's image by its path, for glossaries that show one
    dictionary_media: Box<dyn Fn(&str, &str) -> Option<DictionaryMedia> + Send + Sync + 'a>,
    /// Where {audio} comes from: the audio sources, in their order
    audio_sources: Vec<AudioSource>,
    audio: WordAudio<H>,
    /// How {screenshot} is stored: one of `anki_settings::SCREENSHOT_FORMATS`, the lossy ones with `screenshot_quality`
    screenshot_format: String,
    screenshot_quality: i32,
    /// Where the dictionaries' stylesheets go when they're taken out of the cards; None keeps them in ([style_dedup])
    styles: Option<Arc<NoteTypeStyles>>,
    /// Also put `styles` into the note type's Styling when it lacks the latest ([NoteTypeStyles::apply])
    update_note_type: bool,
}

impl<'a, A: Deref<Target: AnkiBackend> + Send + Sync, R: NoteRenderer, H: Http> CardCreator<'a, A, R, H> {
    /// With Kotlin's defaults: word audio from JapanesePod101 by `audio`, no clipboard nor
    /// dictionary images, screenshots as WebP of quality 92, stylesheets kept in the cards
    pub fn new(format: CardFormat, anki: A, renderer: R, audio: WordAudio<H>) -> Self {
        CardCreator {
            format,
            anki,
            renderer,
            word_audio: true,
            clipboard: Box::new(|| None),
            dictionary_media: Box::new(|_, _| None),
            audio_sources: vec![AudioSource::new("jpod101")],
            audio,
            screenshot_format: "webp".to_string(),
            screenshot_quality: 92,
            styles: None,
            update_note_type: false,
        }
    }

    pub fn with_word_audio(mut self, word_audio: bool) -> Self {
        self.word_audio = word_audio;
        self
    }

    pub fn with_clipboard(mut self, clipboard: impl Fn() -> Option<String> + Send + Sync + 'a) -> Self {
        self.clipboard = Box::new(clipboard);
        self
    }

    pub fn with_dictionary_media(mut self, media: impl Fn(&str, &str) -> Option<DictionaryMedia> + Send + Sync + 'a) -> Self {
        self.dictionary_media = Box::new(media);
        self
    }

    pub fn with_audio_sources(mut self, sources: Vec<AudioSource>) -> Self {
        self.audio_sources = sources;
        self
    }

    pub fn with_screenshot_format(mut self, format: &str, quality: i32) -> Self {
        self.screenshot_format = format.to_string();
        self.screenshot_quality = quality;
        self
    }

    pub fn with_styles(mut self, styles: Option<Arc<NoteTypeStyles>>, update_note_type: bool) -> Self {
        self.styles = styles;
        self.update_note_type = update_note_type;
        self
    }

    /// [CardCreator::add_with], never cancelled, duplicates as the format says
    pub async fn add(&self, data: &mut CardData<'_>, screenshots: &Screenshots) -> Result<AddResult, Error> {
        self.add_with(data, screenshots, &never_cancelled, false).await
    }

    /// Adds the note; [Error::Duplicate] if duplicates are prevented (with a
    /// [CardFormat::context], a note with its context is one), unless `allow_duplicate` (another
    /// note chosen in the card's dialog). `screenshots`' `full` is {screenshot}, its `region`
    /// the screenshot of just the box or region, for {screenshot-region}, its `picture` the
    /// picture the text is on, for {screenshot-picture}. [Error::Cancelled] if `cancelled` says so
    /// before the note goes to Anki (media stored by then stays, unused).
    pub async fn add_with(
        &self,
        data: &mut CardData<'_>,
        screenshots: &Screenshots,
        cancelled: &(dyn Fn() -> bool + Sync),
        allow_duplicate: bool,
    ) -> Result<AddResult, Error> {
        if self.format.prevent_duplicates() && !allow_duplicate && self.is_duplicate(data).await? {
            return Err(Error::Duplicate);
        }
        let note = self.render(data, screenshots, cancelled).await?;
        let (fields, styles_changed) = self.without_styles(self.edited(&note.fields, &data.edits))?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        // Anki only knows the first field: with a context, Hiroi has checked by then
        let mut new_note = self.note(&self.format, fields, &data.edits);
        if allow_duplicate || self.format.context().is_some() {
            new_note.allow_duplicate = true;
        }
        let note_id = self.anki.add_note(&new_note).await?;
        Ok(self
            .with_note_type(AddResult {
                note_id,
                errors: note.errors,
                styles_changed,
                ..Default::default()
            })
            .await)
    }

    /// [CardCreator::overwrite_with], never cancelled, not replacing it
    pub async fn overwrite(&self, id: i64, data: &mut CardData<'_>, screenshots: &Screenshots) -> Result<AddResult, Error> {
        self.overwrite_with(id, data, screenshots, &never_cancelled, false).await
    }

    /// Overwrites note `id` with the note `data` makes, as Yomitan does with duplicates: each field
    /// by its overwrite mode (by default only where the existing note's field is empty), fields
    /// written by hand too. The note keeps its deck and tags. A sentence left off in the card's
    /// dialog is taken off the note too: the fields made only of the sentence get the new value,
    /// unless they're skipped. `cancelled` as for [CardCreator::add_with]. To `replace` it ([CardFormat::replace_new]),
    /// if none of its cards is studied by then, it becomes the note [CardCreator::add] would add: every field
    /// the new value, empty ones too, whatever the modes, and the card's tags and deck where Anki
    /// can change those (AnkiConnect Android can't). It keeps its id.
    pub async fn overwrite_with(
        &self,
        id: i64,
        data: &mut CardData<'_>,
        screenshots: &Screenshots,
        cancelled: &(dyn Fn() -> bool + Sync),
        replace: bool,
    ) -> Result<AddResult, Error> {
        let mut found = self.anki.notes_info(&[id]).await?;
        if found.len() != 1 {
            return Err(AnkiException(format!("Note {id} is gone")).into_io().into());
        }
        let old = found.remove(0);
        let existing = &old.fields;
        if replace && !self.studied(&[id]).await?.is_empty() {
            return Err(AnkiException(format!("Note {id} was studied since, so it isn't replaced"))
                .into_io()
                .into());
        }
        let note = self.render(data, screenshots, cancelled).await?;
        let (new_fields, styles_changed) = self.without_styles(self.edited(&note.fields, &data.edits))?;
        // Empty, a field would keep the old sentence in every mode but overwrite
        let sentence_off = data.edits.sentence.as_ref().is_some_and(|s| s.text.is_empty());
        let mode = |name: &str| -> String {
            let mode = self.format.overwrite_mode(name);
            if sentence_off && mode != "skip" && self.only_sentence(name, &data.edits) {
                "overwrite".to_string()
            } else {
                mode.to_string()
            }
        };
        // Replaced, those the format leaves out are emptied too, as on a note added
        let candidates: Vec<(String, String)> = if replace {
            existing
                .keys()
                .map(|name| (name.clone(), new_fields.get(name).cloned().unwrap_or_default()))
                .collect()
        } else {
            new_fields
                .iter()
                .filter_map(|(name, value)| {
                    let old_value = existing.get(name)?;
                    Some((name.clone(), card_format::overwrite(&mode(name), old_value, value)))
                })
                .collect()
        };
        let fields: IndexMap<String, String> = candidates
            .into_iter()
            .filter(|(name, value)| existing.get(name) != Some(value))
            .collect();
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if !fields.is_empty() {
            self.anki.update_note_fields(id, &fields).await?;
        }
        if replace {
            let added = self.note(&self.format, new_fields, &data.edits);
            let new_tags: HashSet<&String> = added.tags.iter().collect();
            let old_tags: HashSet<&String> = old.tags.iter().collect();
            if new_tags != old_tags {
                self.anki.replace_note_tags(id, &added.tags).await?;
            }
            self.anki.change_deck(id, &added.deck).await?;
        }
        Ok(self
            .with_note_type(AddResult {
                note_id: id,
                errors: note.errors,
                styles_changed,
                ..Default::default()
            })
            .await)
    }

    /// Whether `data`'s note would duplicate one: by its first field, and with a [CardFormat::context] by its context too
    async fn is_duplicate(&self, data: &CardData<'_>) -> io::Result<bool> {
        if self.format.context().is_none() {
            Ok(!self.anki.can_add_note(&self.duplicate_check_note(&data.term)).await?)
        } else {
            let duplicates = self.duplicates(std::slice::from_ref(&data.term), &data.edits.context).await?;
            Ok(duplicates.first().is_some_and(|d| !d.is_empty()))
        }
    }

    /// `result`, after putting the stylesheets into the note type if it's on and lacks them.
    async fn with_note_type(&self, mut result: AddResult) -> AddResult {
        let Some(styles) = &self.styles else { return result };
        if !self.update_note_type || !styles.needs_applying(&self.format.model) {
            return result;
        }
        match styles.apply(&*self.anki, &self.format.model).await {
            Ok(updated) => result.note_type_updated = updated == Some(true),
            Err(e) => result.note_type_error = Some(e.to_string()),
        }
        result
    }

    /// Those of notes `ids` with a card that's been studied (isn't new)
    pub async fn studied(&self, ids: &[i64]) -> io::Result<IndexSet<i64>> {
        if ids.is_empty() {
            return Ok(IndexSet::new());
        }
        let ids: Vec<String> = ids.iter().map(i64::to_string).collect();
        Ok(self
            .anki
            .find_notes(&format!("nid:{} -is:new", ids.join(",")))
            .await?
            .into_iter()
            .collect())
    }

    /// For each term, the notes a card of it would duplicate (none if duplicates aren't checked),
    /// as Yomitan checks them before showing its add buttons: a note with the headword in the first
    /// field, canAddNotes for all at once, then a search for each one that can't be added. With a
    /// [CardFormat::context], only those of them with `context` too ("" for those without one).
    pub async fn duplicates(&self, terms: &[TermGroup], context: &str) -> io::Result<Vec<Vec<i64>>> {
        let key = if self.format.context().is_none() {
            String::new()
        } else {
            context_key(context)
        };
        Ok(self
            .notes_of(terms)
            .await?
            .into_iter()
            .map(|notes| notes.into_iter().filter(|(_, c)| *c == key).map(|(id, _)| id).collect())
            .collect())
    }

    /// For each term, the notes with its headword in the first field, as [CardCreator::duplicates] finds them,
    /// in their order, each with its context ([CardFormat::context]; "" for none, and for all of
    /// them without one): one notesInfo for all of them, with a context field.
    pub async fn notes_of(&self, terms: &[TermGroup]) -> io::Result<Vec<IndexMap<i64, String>>> {
        let Some(first) = self
            .format
            .fields
            .keys()
            .next()
            .filter(|_| self.format.complete() && self.format.check_for_duplicates)
        else {
            return Ok(vec![IndexMap::new(); terms.len()]);
        };
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let checks: Vec<NewNote> = terms.iter().map(|t| self.duplicate_check_note(t)).collect();
        let notes = self
            .anki
            .duplicate_notes(&checks, |note: &NewNote| {
                self.duplicate_query(first, note.fields.get(first).map_or("", String::as_str))
            })
            .await?;
        let Some(field) = self.format.context() else {
            return Ok(notes
                .into_iter()
                .map(|ids| ids.into_iter().map(|id| (id, String::new())).collect())
                .collect());
        };
        let ids: Vec<i64> = notes.iter().flatten().copied().collect::<IndexSet<_>>().into_iter().collect();
        if ids.is_empty() {
            return Ok(vec![IndexMap::new(); notes.len()]);
        }
        let contexts: HashMap<i64, String> = self
            .anki
            .notes_info(&ids)
            .await?
            .into_iter()
            .map(|n| (n.id, context_text(n.fields.get(field).map_or("", String::as_str))))
            .collect();
        Ok(notes
            .into_iter()
            .map(|ids| {
                ids.into_iter()
                    .map(|id| (id, contexts.get(&id).cloned().unwrap_or_default()))
                    .collect()
            })
            .collect())
    }

    /// `term`'s notes in Anki: those with its headword in the first field, in the duplicate scope,
    /// each with its context ([CardFormat::context]) and whether it's studied. What the long-pressed
    /// ＋ Anki's dialog shows and chooses from.
    pub async fn word_notes(&self, term: &TermGroup) -> io::Result<Vec<WordNote>> {
        let Some(first) = self.format.fields.keys().next().filter(|_| self.format.complete()) else {
            return Ok(Vec::new());
        };
        let ids = self.anki.find_notes(&self.duplicate_query(first, &term.expression)).await?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let contexts: HashMap<i64, String> = match self.format.context() {
            None => HashMap::new(),
            Some(field) => self
                .anki
                .notes_info(&ids)
                .await?
                .into_iter()
                .map(|n| (n.id, context_text(n.fields.get(field).map_or("", String::as_str))))
                .collect(),
        };
        let studied = self.studied(&ids).await?;
        Ok(ids
            .iter()
            .map(|id| WordNote {
                id: *id,
                context: contexts.get(id).cloned().unwrap_or_default(),
                studied: studied.contains(id),
            })
            .collect())
    }

    /// What the duplicate check compares: the headword in the first field, as Yomitan does.
    fn duplicate_check_note(&self, term: &TermGroup) -> NewNote {
        let format = CardFormat {
            duplicate_behavior: "prevent".to_string(),
            ..self.format.clone()
        };
        let first = self.format.fields.keys().next().cloned().unwrap_or_default();
        self.note(&format, IndexMap::from([(first, term.expression.clone())]), &CardEdits::default())
    }

    /// Notes whose first field is `value`, in the duplicate scope.
    fn duplicate_query(&self, field: &str, value: &str) -> String {
        let mut query = String::new();
        match self.format.duplicate_scope.as_str() {
            "deck" => {
                query.push_str(&anki_backend::deck_query(&self.format.deck));
                query.push(' ');
            }
            "deck-root" => {
                query.push_str(&anki_backend::deck_query(root_deck(&self.format.deck)));
                query.push(' ');
            }
            _ => {}
        }
        if !self.format.check_all_models {
            query.push_str(&format!("\"note:{}\" ", anki_backend::escape(&self.format.model)));
        }
        query.push_str(&format!("\"{}:{}\"", anki_backend::escape(field), anki_backend::escape(value)));
        query
    }

    /// `fields` with the text written by hand for some of them ([CardEdits::fields]) in place of the
    /// format's, and the context ([CardEdits::context]) in its field, empty without one, as it's compared.
    fn edited(&self, fields: &IndexMap<String, String>, edits: &CardEdits) -> IndexMap<String, String> {
        let context = self.format.context();
        fields
            .iter()
            .map(|(name, value)| {
                let value = if Some(name.as_str()) == context {
                    card_edits::field_html(edits.context.trim())
                } else {
                    edits
                        .fields
                        .get(name)
                        .map_or_else(|| value.clone(), |text| card_edits::field_html(text))
                };
                (name.clone(), value)
            })
            .collect()
    }

    /// Whether field `name` is made of the card's sentence alone: all its markers are the sentence's ([anki_markers::SENTENCE_MARKERS]), and it wasn't written by hand
    fn only_sentence(&self, name: &str, edits: &CardEdits) -> bool {
        if Some(name) == self.format.context() || edits.fields.contains_key(name) {
            return false;
        }
        let template = self.format.fields.get(name).map_or("", String::as_str);
        let markers: Vec<&str> = anki_markers::MARKER
            .captures_iter(template)
            .map(|m| m.get(1).map_or("", |g| g.as_str()))
            .collect();
        !markers.is_empty() && markers.iter().all(|m| anki_markers::SENTENCE_MARKERS.contains(m))
    }

    /// `fields` without the dictionaries' stylesheets, which go to `styles`, if that's on, with
    /// Hiroi's own ([hiroi_styles]) if the format has a marker they style; and whether they changed it.
    fn without_styles(&self, fields: IndexMap<String, String>) -> io::Result<(IndexMap<String, String>, bool)> {
        let Some(styles) = &self.styles else { return Ok((fields, false)) };
        let mut moved = Vec::new();
        let out = fields
            .into_iter()
            .map(|(name, value)| {
                let field = style_dedup::field(&value);
                moved.extend(field.moved);
                (name, field.text)
            })
            .collect();
        let own: Vec<(&str, &str)> =
            if hiroi_styles::used(self.format.fields.values()) { vec![(hiroi_styles::KEY, hiroi_styles::SHEET.as_str())] } else { Vec::new() };
        let changed = styles.add_with(&moved, &own)?;
        Ok((out, changed))
    }

    /// {audio}'s recording, made meanwhile: what [CardCreator::recording] finds, of what `data` says now
    fn recording_job<'s>(&'s self, data: &CardData<'_>) -> BoxFuture<'s, Option<Found>> {
        let download = data.download_audio.clone();
        let picked = data.audio.clone();
        let expression = data.term.expression.clone();
        let reading = data.term.reading.clone();
        Box::pin(async move { self.recording(download.as_ref(), picked, &expression, &reading).await })
    }

    /// Both passes: the fields, and, if they need media, the fields again with the media stored.
    /// {screenshot-region} and {screenshot-picture}, Hiroi's own, are stored first, if a field has them.
    /// The word audio, the slow media, is downloaded meanwhile if a field has its marker.
    /// Stops ([Error::Cancelled]) between the steps if `cancelled`.
    async fn render(
        &self,
        data: &mut CardData<'_>,
        screenshots: &Screenshots,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<RenderedNote, Error> {
        // Hiroi's own styles go into the note type with the dictionaries' ([Self::without_styles])
        data.inline_styles = self.styles.is_none();
        let wants_audio = self.word_audio && self.format.fields.values().any(|v| v.contains("{audio}"));
        let mut recording = Background::new(wants_audio.then(|| self.recording_job(data)));
        let first = meanwhile(self.first_pass(data, screenshots, cancelled), &mut recording).await?;
        if first.requirements.is_empty() {
            return Ok(first);
        }
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let media = self
            .media(&first.requirements, data, screenshots.full.as_deref(), &mut recording)
            .await?;
        Ok(self.renderer.render(data, Some(&first.requirements), Some(&media)).await?)
    }

    /// The media stored before the first pass, and the first pass
    async fn first_pass(
        &self,
        data: &mut CardData<'_>,
        screenshots: &Screenshots,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<RenderedNote, Error> {
        if data.screenshot_region.is_none() {
            data.screenshot_region = self
                .stored(
                    screenshots.region.as_deref(),
                    anki_markers::SCREENSHOT_REGION,
                    "hiroi_screenshot_region",
                )
                .await?;
        }
        if data.screenshot_picture.is_none() {
            data.screenshot_picture = self
                .stored(
                    screenshots.picture.as_deref(),
                    anki_markers::SCREENSHOT_PICTURE,
                    "hiroi_screenshot_picture",
                )
                .await?;
        }
        if cancelled() {
            return Err(Error::Cancelled);
        }
        self.store_example_media(data, cancelled).await?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(self.renderer.render(data, None, None).await?)
    }

    /// The examples' audio and images the fields have, stored in Anki before the fields are filled:
    /// a source's own ({tatoeba-sentence-audio}), the first example's ({example-sentence-audio}),
    /// and each of the examples a list has ({tatoeba-sentences}, {example-sentences}). Each file
    /// is stored once, under the example's name. An example whose file can't be downloaded (even
    /// asked again, `example_sentences::HttpFetch`) is left out ([CardData::unusable_examples]) for the
    /// next of its source, or the next source's for {example-sentence}, whose files are then
    /// downloaded; if all fail, the card has the first, without the file.
    async fn store_example_media(&self, data: &mut CardData<'_>, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<(), Error> {
        let has = |marker: &str| {
            let braced = format!("{{{marker}}}");
            self.format.fields.values().any(|v| v.contains(&braced))
        };
        let examples = data.examples.clone();
        loop {
            let mut left_out = false;
            for kind in ["audio", "image"] {
                let mut needed: IndexMap<String, Example> = IndexMap::new();
                if has(&format!("example-sentence-{kind}"))
                    && let Ok(Some(example)) = data.first_example().await
                {
                    needed.insert(example.media.clone(), example);
                }
                for source in SOURCES {
                    if has(&format!("{source}-sentence-{kind}"))
                        && let Ok(Some(example)) = data.example(source).await
                    {
                        needed.insert(example.media.clone(), example);
                    }
                    if (has(&format!("{source}-sentences")) || has("example-sentences") && data.example_sources.iter().any(|s| s == source))
                        && let Ok(list) = data.examples_of(source).await
                    {
                        for example in list {
                            needed.insert(example.media.clone(), example);
                        }
                    }
                }
                for example in needed.values() {
                    let key = format!("{}-{kind}", example.media);
                    if data.example_media.contains_key(&key) || data.example_media_errors.contains_key(&key) {
                        continue;
                    }
                    let Some(url) = (if kind == "audio" { &example.audio } else { &example.image }) else {
                        continue;
                    };
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let Some(bytes) = examples.download(url).await else {
                        data.example_media_errors.insert(key, format!("couldn't download {url}"));
                        if data.unusable_examples.insert(example.media.clone()) {
                            left_out = true;
                        }
                        continue;
                    };
                    let file = url.split('?').next().unwrap_or("");
                    let file = file.rsplit('/').next().unwrap_or(file);
                    let extension = file.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase();
                    let length = extension.chars().count();
                    let extension = if (2..=4).contains(&length) {
                        extension
                    } else if kind == "audio" {
                        "mp3".to_string()
                    } else {
                        "jpg".to_string()
                    };
                    let name = self
                        .anki
                        .store_media_file(&format!("{}.{extension}", example.media), &bytes)
                        .await?;
                    data.example_media.insert(key, name);
                }
            }
            if !left_out {
                return Ok(());
            }
        }
    }

    /// `screenshot` stored in Anki under a name starting with `name`, if a field has `marker`; its file name
    async fn stored(&self, screenshot: Option<&dyn Screenshot>, marker: &str, name: &str) -> io::Result<Option<String>> {
        let Some(screenshot) = screenshot else { return Ok(None) };
        if !self.format.fields.values().any(|v| v.contains(marker)) {
            return Ok(None);
        }
        let (bytes, extension) = self.image(screenshot)?;
        Ok(Some(
            self.anki
                .store_media_file(&format!("{name}_{}.{extension}", now_millis()), &bytes)
                .await?,
        ))
    }

    /// What Yomitan's background page would inject for `requirements`: file names of media stored
    /// in Anki, texts, and parsed text for sentence furigana. Dictionary images aren't kept by Hiroi.
    async fn media(
        &self,
        requirements: &[Value],
        data: &CardData<'_>,
        screenshot: Option<&dyn Screenshot>,
        recording: &mut Background<'_, Option<Found>>,
    ) -> io::Result<Value> {
        let mut media = Map::new();
        let mut parsed = Map::new();
        let mut images: Vec<Value> = Vec::new();
        for requirement in requirements {
            match crate::org_json::opt_string(requirement, "type").as_str() {
                "audio" if self.word_audio => {
                    let found = match recording.take().await.flatten() {
                        Some(found) => Some(found),
                        None => {
                            self.recording(
                                data.download_audio.as_ref(),
                                data.audio.clone(),
                                &data.term.expression,
                                &data.term.reading,
                            )
                            .await
                        }
                    };
                    if let Some(found) = found
                        && let Some(bytes) = &found.bytes
                    {
                        let extension = found
                            .info
                            .url
                            .as_deref()
                            .map(|url| {
                                let path = url.split('?').next().unwrap_or("");
                                path.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase()
                            })
                            .filter(|e| AUDIO_EXTENSIONS.contains(&e.as_str()))
                            .unwrap_or_else(|| "mp3".to_string());
                        let name = format!("hiroi_audio_{}_{}.{extension}", data.term.expression, data.term.reading);
                        media.insert("audio".into(), json!(self.anki.store_media_file(&name, bytes).await?));
                    }
                }
                "screenshot" => {
                    if let Some(screenshot) = screenshot {
                        let (bytes, extension) = self.image(screenshot)?;
                        let name = format!("hiroi_screenshot_{}.{extension}", now_millis());
                        media.insert("screenshot".into(), json!(self.anki.store_media_file(&name, &bytes).await?));
                    }
                }
                "clipboardText" => {
                    if let Some(text) = (self.clipboard)() {
                        media.insert("clipboardText".into(), json!(text));
                    }
                }
                "popupSelectionText" => {
                    media.insert("selectionText".into(), json!(data.selection));
                }
                "textFurigana" => {
                    let text = crate::org_json::opt_string(requirement, "text");
                    let value = yomitan_note_data::parsed_text(&data.furigana(&text));
                    parsed.insert(text, value);
                }
                // An image in a glossary: stored in Anki under a name of its own, as Yomitan does
                "dictionaryMedia" => {
                    let dictionary = crate::org_json::opt_string(requirement, "dictionary");
                    let path = crate::org_json::opt_string(requirement, "path");
                    let Some(image) = (self.dictionary_media)(&dictionary, &path) else {
                        continue;
                    };
                    let extension = match path.rsplit_once('.') {
                        Some((_, e)) if !e.is_empty() => format!(".{e}"),
                        _ => String::new(),
                    };
                    let name = format!("hiroi_dictionary_media_{}_{}{extension}", images.len() + 1, now_millis());
                    let name = self.anki.store_media_file(&name, &image.read()?).await?;
                    images.push(json!({"dictionary": dictionary, "path": path, "fileName": name}));
                }
                _ => {}
            }
        }
        media.insert("parsedText".into(), Value::Object(parsed));
        media.insert("dictionaryMedia".into(), Value::Array(images));
        Ok(Value::Object(media))
    }

    /// {audio}: the recording picked in the audio menu, else the first the sources have, as
    /// Yomitan's {audio} does; text-to-speech can't go on a card.
    async fn recording(
        &self,
        download: Option<&DownloadAudio>,
        picked: Option<AudioInfo>,
        expression: &str,
        reading: &str,
    ) -> Option<Found> {
        if let Some(info) = picked.filter(|i| i.speak.is_none())
            && let Some(bytes) = download_with(&self.audio, download, &info).await
        {
            return Some(Found { info, bytes: Some(bytes) });
        }
        if download.is_none() {
            return self.audio.first(&self.audio_sources, expression, reading, false).await;
        }
        // WordAudio::first_with's loop, with the panel's download
        for source in &self.audio_sources {
            for info in self.audio.infos(source, expression, reading).await {
                if info.speak.is_some() {
                    continue;
                }
                if let Some(bytes) = download_with(&self.audio, download, &info).await {
                    return Some(Found { info, bytes: Some(bytes) });
                }
            }
        }
        None
    }

    /// The note to add, in the deck and with the tags `edits` add; its options give the duplicate
    /// scope as Yomitan does (deck-root: the top deck with its subdecks).
    fn note(&self, format: &CardFormat, fields: IndexMap<String, String>, edits: &CardEdits) -> NewNote {
        let tags: IndexSet<String> = format.tags.iter().chain(&edits.tags).cloned().collect();
        NewNote {
            deck: edits.deck.clone().unwrap_or_else(|| format.deck.clone()),
            model: format.model.clone(),
            fields,
            tags: tags.into_iter().collect(),
            allow_duplicate: !format.prevent_duplicates(),
            duplicate_scope: if format.duplicate_scope == "collection" {
                "collection"
            } else {
                "deck"
            }
            .to_string(),
            scope_deck: if format.duplicate_scope == "deck-root" {
                root_deck(&format.deck).to_string()
            } else {
                format.deck.clone()
            },
            check_children: format.duplicate_scope == "deck-root",
            check_all_models: format.check_all_models,
        }
    }

    /// A screenshot as the settings say to store it (lossy ones of their quality), and its file extension
    fn image(&self, screenshot: &dyn Screenshot) -> io::Result<(Vec<u8>, &'static str)> {
        let lossy = LOSSY_SCREENSHOT_FORMATS.contains(&self.screenshot_format.as_str());
        let extension = match self.screenshot_format.as_str() {
            "jpeg" => "jpg",
            "webp" | "webp-lossless" => "webp",
            _ => "png",
        };
        Ok((screenshot.encode(&self.screenshot_format, if lossy { self.screenshot_quality } else { 100 })?, extension))
    }
}

/// A context field's text, as it's compared ([context_key]): without HTML
fn context_text(html_text: &str) -> String {
    context_key(&html::text(html_text))
}

fn root_deck(deck: &str) -> &str {
    deck.split("::").next().unwrap_or(deck)
}

#[cfg(test)]
#[path = "card_creator_tests.rs"]
pub(crate) mod tests;
