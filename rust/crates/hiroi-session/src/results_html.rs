//! Port of the Kotlin core's `ResultsHtml.kt`.
//!
//! A lookup result as HTML, laid out like Yomitan's popup: the headword with furigana and its
//! tags, the inflections, a row of tags for Anki, lookups and frequency and the first
//! pronunciation (pitch accent, IPA), then the numbered definitions with their dictionary, styled
//! by the dictionary's own styles.css. What's tapped goes to Hiroi as a message ([SCRIPT]'s
//! hiroi(), which LookupSession's `handle` takes): "＋ Anki" buttons send {type: "addCard", index}.
//!
//! The page is byte for byte the Kotlin's for the same input: the page's script (ported verbatim
//! from the Kotlin's string constants) addresses its elements by ids, classes and data
//! attributes, and both apps show the same page. Indices given to the page are result and
//! definition indices, not text positions, so nothing here is UTF-16; the budget of
//! [Page::first]/[Page::show] counts UTF-16 units of the HTML, as the Kotlin's StringBuilder does,
//! so a page splits where the Kotlin's does.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{LazyLock, Mutex, OnceLock};

use indexmap::{IndexMap, IndexSet};
use regex::Regex;
use serde_json::Value;

use crate::anki::example_corpus;
use crate::anki::example_sentences::{self, Example};
use crate::anki::furigana::{self, html::escape};
use crate::anki::pronunciations::{self, PitchForms, Pronunciation};
use crate::anki::structured_html;
use crate::conjugation_table;
use crate::org_json::{kotlin_double, quote};
use crate::dictionary::dictionary_images::DictionaryMedia;
use crate::dictionary::dictionary_info::DictionarySummary;
use crate::dictionary::headword_mark::HeadwordMark;
use crate::dictionary::meanings;
use crate::dictionary::result_tabs;
use crate::dictionary::tags::{self, Tag};
use crate::dictionary::translator::{Definition, Headword, LookupResult, TermGroup, WordsWith};
use crate::dictionary::yomitan::{self, Frequency, KanjiEntry, TagInfo, TermEntry};
use crate::result_brief::{self, Meaning};
use crate::japanese::conjugator::Conjugations;
use crate::japanese::deinflector;
use crate::japanese::japanese;
use crate::japanese::kanji_lists::kanji_levels;
use crate::japanese::kanji_parts::KanjiParts;
use crate::japanese::kanji_strokes::KanjiStrokes;
use crate::kanji_cards::{self, Info, Readings};
use crate::kanji_drawings::{self, java_fixed};
use crate::lookup_session::{CARD_ADD, CARD_IN_ANKI};
use crate::marks::note_memory::{self, NoteMemory};
use crate::stats::lookup_history::{self, WordStats, Zone};

/// The looked-up words' notes in the chosen Anki deck, by word; `error` if Anki couldn't be asked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnkiStatus {
    pub notes: HashMap<String, Vec<i64>>,
    pub error: Option<String>,
}

impl AnkiStatus {
    pub fn new(notes: HashMap<String, Vec<i64>>) -> Self {
        AnkiStatus { notes, error: None }
    }

    pub fn with_error(notes: HashMap<String, Vec<i64>>, error: impl Into<String>) -> Self {
        AnkiStatus {
            notes,
            error: Some(error.into()),
        }
    }

    /// Anki is asked once the results show: their Anki tags wait, hidden, for the page's inAnki()
    pub fn asking() -> Self {
        AnkiStatus::default()
    }
}

/// The colour of Open in Anki's icon, a word already in Anki: green, apart from ＋'s accent (the results, the word in short)
pub const IN_ANKI_COLOR: &str = "#2E9D4F";

/// The mark rule a word's note in Anki matches first (Mature, Learning…): its name, colour and
/// search; `note`, the note's spelling when that's the word in the other kana (ゴミ for ごみ);
/// `memory`, how well the note is known as of the last sync, if it's shown; `form_of`, the note's
/// own word when the word is only one of its other spellings (ほぐす of 解す, by the field script).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordRule {
    pub name: String,
    pub color: i32,
    pub query: String,
    pub note: Option<String>,
    pub memory: Option<NoteMemory>,
    pub form_of: Option<String>,
}

impl WordRule {
    pub fn new(name: impl Into<String>, color: i32, query: impl Into<String>) -> Self {
        WordRule {
            name: name.into(),
            color,
            query: query.into(),
            ..Default::default()
        }
    }

    /// For the word in short: the rule's name, with the note's word for another spelling of it (Learning · 解す); None without a name
    pub fn short_name(&self) -> Option<String> {
        let parts: Vec<&str> = [Some(self.name.as_str()).filter(|n| !n.trim().is_empty()), self.form_of.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

// In hiroi-dictionary: the dictionaries' settings keep it
pub use crate::dictionary::dictionary_settings::Look;

/// CSS colours from the app theme, so the results match the panel; `background` behind the tabs, which stay at the top.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Colors {
    pub text: String,
    pub secondary: String,
    pub accent: String,
    pub background: String,
}

impl Colors {
    /// With a transparent background, Kotlin's default
    pub fn new(text: impl Into<String>, secondary: impl Into<String>, accent: impl Into<String>) -> Self {
        Colors::with_background(text, secondary, accent, "transparent")
    }

    pub fn with_background(text: impl Into<String>, secondary: impl Into<String>, accent: impl Into<String>, background: impl Into<String>) -> Self {
        Colors {
            text: text.into(),
            secondary: secondary.into(),
            accent: accent.into(),
            background: background.into(),
        }
    }

    /// The background, white where it's transparent (for what's drawn over the page)
    fn solid_background(&self) -> &str {
        if self.background != "transparent" { &self.background } else { "white" }
    }
}

/// The tabs ([result_tabs]) to show the results in: each term dictionary's, by title
/// (`by_dictionary`), in `order`; and 漢字 if a kanji dictionary is on (`kanji`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tabs {
    pub by_dictionary: IndexMap<String, String>,
    pub order: Vec<String>,
    pub kanji: bool,
}

impl Tabs {
    /// Whether there's more than one, so choosing one shows less
    pub fn shown(&self) -> bool {
        self.order.len() + usize::from(self.kanji) > 1
    }
}

/// `average`: one rank tag with the harmonic mean instead of a tag per frequency list,
/// as Yomitan's "Average frequencies" option; lists of `occurrence_based` counts stay out of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Frequencies {
    pub average: bool,
    pub occurrence_based: HashSet<String>,
}

/// A way of grouping a word's examples on the phone: by the particle right after it, or `before` it; its `groups`, with the `firsts` of each shown
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CorpusSide {
    pub before: bool,
    pub groups: Vec<example_corpus::Group>,
    pub firsts: HashMap<Option<String>, Vec<Example>>,
}

type Callback<T> = Box<dyn Fn() -> T + Send + Sync>;
type WordCallback<T> = Box<dyn Fn(&str) -> T + Send + Sync>;

/// What a [Page] is made with besides its result, Kotlin's `Page`'s (and `document`'s) arguments
/// with defaults: `PageOptions { audio: true, ..Default::default() }`.
#[derive(Default)]
pub struct PageOptions<'p> {
    pub frequencies: Frequencies,
    /// A dictionary's image by its path, for the definitions that show one
    pub media: Option<Box<dyn Fn(&str, &str) -> Option<DictionaryMedia> + Send + Sync + 'p>>,
    /// A 🔊 button per result: playAudio, long-pressed audioMenu
    pub audio: bool,
    /// Whether the page that stays loaded ([ResultsHtml::shell]) has a dictionary's styles already
    pub has_styles: Option<Box<dyn Fn(&str) -> bool + Send + Sync + 'p>>,
    /// The tabs to choose from, if there's more than one ([Tabs::shown])
    pub tabs: Option<Tabs>,
    /// The forms pitch accents are shown in
    pub pitch_accents: PitchForms,
    /// What a dictionary's tags mean, from its tag bank (`DictionaryStore::find_tags`)
    pub find_tags: Option<Box<dyn Fn(&str, &[String]) -> Vec<TagInfo> + Send + Sync + 'p>>,
    /// Yomitan's "Compact tags": tags that repeat the previous definition's left out ([tags::flag_redundant])
    pub compact_tags: bool,
    /// How often a word was looked up (LookupHistory); words looked up more than once get a tag saying so
    pub lookups: Option<Box<dyn Fn(&str) -> Option<WordStats> + Send + Sync + 'p>>,
    /// Each word's comment (WordComments), shown under its header; None: no comments, nor a ✎ button to write one
    pub comments: Option<Box<dyn Fn(&str, &str) -> Option<String> + Send + Sync + 'p>>,
    /// Whether Anki is asked for the notes each card would duplicate: the card buttons wait for its answer, hidden, until the page's cardsChecked()
    pub checking_cards: bool,
    /// Whether a tile's tap searches its word (the search page's, LookupSession's onTileSearch) rather than opening it in place
    pub tiles_search: bool,
    /// Whether the tabs are chosen from outside the page (LookupSession's onTabs): its bar is hidden, and tells applyTab() what to send
    pub tab_picker: bool,
}

/// See the module's documentation. Made with [ResultsHtml::new] and the `with_*` methods for
/// what the Kotlin's constructor takes as lambdas (each read for each page, as there).
pub struct ResultsHtml {
    colors: Colors,
    /// The names dictionaries were given (their aliases, Yomitan's "Rename…") by title, read for each page
    aliases: Callback<IndexMap<String, String>>,
    /// What kanji are built from, for their cards' "Parts" and "Used in"; None without
    kanji_parts: Callback<Option<&'static KanjiParts>>,
    /// Kanji's strokes and trees of parts, for their cards' "Strokes" ([ResultsHtml::kanji_strokes]); None without
    kanji_strokes: Callback<Option<&'static KanjiStrokes>>,
    /// What the dictionaries' tags say about them when tapped, by title, read for each page
    summaries: Callback<IndexMap<String, DictionarySummary>>,
    /// The text size and the user's own CSS, read for each page
    look: Callback<Look>,
    /// How each dictionary's definitions can be collapsed, by title (DictionarySettings' COLLAPSIBLE), read for each page
    collapsible: Callback<IndexMap<String, String>>,
    /// Whether a word's kanji show each kanji dictionary on its own (DictionarySettings' kanji_by_dictionary), read for each page
    kanji_by_dictionary: Callback<bool>,
    /// How dictionaries write their word in their definitions, those that do (DictionarySettings' headword_marks), read for each page
    headword_marks: Callback<IndexMap<String, HeadwordMark>>,
    /// Which of some forms are the dictionaries' words (`DictionaryStore::existing_forms`): where a
    /// dictionary's mark and the text around it are a word with an entry of its own, that's a link to it ([HeadwordMark::fill])
    existing_forms: Option<Box<dyn Fn(&[&str]) -> HashSet<String> + Send + Sync>>,
    /// The example sentence sources a result's "Examples" asks ([ResultsHtml::examples]); none: no such row
    example_sources: Callback<Vec<String>>,
    /// Each term dictionary's language by title ([result_brief::languages]), for a result's meanings in short; none: all count as English
    languages: Callback<IndexMap<String, String>>,
    /// Your words in Anki with a kanji, each with its marks' colour, for its card's "In your deck"
    deck_words: WordCallback<Vec<(String, i32)>>,
    /// The rule a kanji is coloured by on the kanji page (Mature, Learning…), its name and colour, for its card's "Kanji page"
    kanji_rule: WordCallback<Option<(String, i32)>>,
    /// The mark rule a word's note matches, for its Anki tag
    word_rule: WordCallback<Option<WordRule>>,
    /// Words the commonest first (`Translator::commonest_first`), for a kanji card's "Words"
    commonest_first: Box<dyn Fn(&[String]) -> Vec<String> + Send + Sync>,
    /// The time zone of the lookups tag's date (Kotlin: the system's); UTC unless given
    zone: Zone,
    /// The look the page that stays loaded ([ResultsHtml::shell]) has, or is on its way to it ([Page::show]); None before there's one
    page_look: Mutex<Option<Look>>,
    /// [CSS] in these colours, made once
    css: OnceLock<String>,
}

impl ResultsHtml {
    pub fn new(colors: Colors) -> Self {
        ResultsHtml {
            colors,
            aliases: Box::new(IndexMap::new),
            kanji_parts: Box::new(|| None),
            kanji_strokes: Box::new(|| None),
            summaries: Box::new(IndexMap::new),
            look: Box::new(Look::default),
            collapsible: Box::new(IndexMap::new),
            kanji_by_dictionary: Box::new(|| false),
            headword_marks: Box::new(IndexMap::new),
            existing_forms: None,
            example_sources: Box::new(Vec::new),
            languages: Box::new(IndexMap::new),
            deck_words: Box::new(|_| Vec::new()),
            kanji_rule: Box::new(|_| None),
            word_rule: Box::new(|_| None),
            commonest_first: Box::new(|words| words.to_vec()),
            zone: Zone::UTC,
            page_look: Mutex::new(None),
            css: OnceLock::new(),
        }
    }

    pub fn with_aliases(mut self, f: impl Fn() -> IndexMap<String, String> + Send + Sync + 'static) -> Self {
        self.aliases = Box::new(f);
        self
    }

    pub fn with_kanji_parts(mut self, f: impl Fn() -> Option<&'static KanjiParts> + Send + Sync + 'static) -> Self {
        self.kanji_parts = Box::new(f);
        self
    }

    pub fn with_kanji_strokes(mut self, f: impl Fn() -> Option<&'static KanjiStrokes> + Send + Sync + 'static) -> Self {
        self.kanji_strokes = Box::new(f);
        self
    }

    pub fn with_summaries(mut self, f: impl Fn() -> IndexMap<String, DictionarySummary> + Send + Sync + 'static) -> Self {
        self.summaries = Box::new(f);
        self
    }

    pub fn with_look(mut self, f: impl Fn() -> Look + Send + Sync + 'static) -> Self {
        self.look = Box::new(f);
        self
    }

    pub fn with_collapsible(mut self, f: impl Fn() -> IndexMap<String, String> + Send + Sync + 'static) -> Self {
        self.collapsible = Box::new(f);
        self
    }

    pub fn with_kanji_by_dictionary(mut self, f: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        self.kanji_by_dictionary = Box::new(f);
        self
    }

    pub fn with_headword_marks(mut self, f: impl Fn() -> IndexMap<String, HeadwordMark> + Send + Sync + 'static) -> Self {
        self.headword_marks = Box::new(f);
        self
    }

    pub fn with_existing_forms(mut self, f: impl Fn(&[&str]) -> HashSet<String> + Send + Sync + 'static) -> Self {
        self.existing_forms = Some(Box::new(f));
        self
    }

    pub fn with_example_sources(mut self, f: impl Fn() -> Vec<String> + Send + Sync + 'static) -> Self {
        self.example_sources = Box::new(f);
        self
    }

    pub fn with_languages(mut self, f: impl Fn() -> IndexMap<String, String> + Send + Sync + 'static) -> Self {
        self.languages = Box::new(f);
        self
    }

    pub fn with_deck_words(mut self, f: impl Fn(&str) -> Vec<(String, i32)> + Send + Sync + 'static) -> Self {
        self.deck_words = Box::new(f);
        self
    }

    pub fn with_kanji_rule(mut self, f: impl Fn(&str) -> Option<(String, i32)> + Send + Sync + 'static) -> Self {
        self.kanji_rule = Box::new(f);
        self
    }

    pub fn with_word_rule(mut self, f: impl Fn(&str) -> Option<WordRule> + Send + Sync + 'static) -> Self {
        self.word_rule = Box::new(f);
        self
    }

    pub fn with_commonest_first(mut self, f: impl Fn(&[String]) -> Vec<String> + Send + Sync + 'static) -> Self {
        self.commonest_first = Box::new(f);
        self
    }

    /// The time zone the lookups tag's "the first on 2026-12-23" is in
    pub fn with_zone(mut self, zone: Zone) -> Self {
        self.zone = zone;
        self
    }

    pub fn colors(&self) -> &Colors {
        &self.colors
    }

    /// `result` as a whole page; see [Page].
    pub fn document(&self, result: &LookupResult, anki: Option<&AnkiStatus>, styles: &IndexMap<String, String>, cards: bool, options: PageOptions<'_>) -> String {
        self.page(result, anki, styles, cards, options).first(usize::MAX)
    }

    /// Kotlin's `ResultsHtml.Page(…)`: `result` as a page made in parts ([Page])
    pub fn page<'p>(
        &'p self,
        result: &'p LookupResult,
        anki: Option<&'p AnkiStatus>,
        styles: &'p IndexMap<String, String>,
        cards: bool,
        options: PageOptions<'p>,
    ) -> Page<'p> {
        Page::new(self, result, anki, styles, cards, options)
    }

    /// An empty results page that stays loaded: [Page::show] shows each result in it, so a lookup
    /// needn't load a page, and each dictionary's styles are only parsed the first time.
    pub fn shell(&self) -> String {
        let look = (self.look)();
        *lock(&self.page_look) = Some(look.clone());
        self.page_html("", "", &look)
    }

    fn page_html(&self, styles: &str, body: &str, look: &Look) -> String {
        let css = self.css();
        let sheet = look.sheet();
        let mut s = String::with_capacity(css.len() + styles.len() + sheet.len() + SCRIPT.len() + body.len() + 256);
        s.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">");
        // The dictionaries' styles added later (addStyles) go before the look's, which stays last
        s.push_str("<style>");
        s.push_str(css);
        s.push_str(styles);
        s.push_str("</style><style id=\"look\">");
        s.push_str(&sheet);
        s.push_str("</style><script>");
        s.push_str(&SCRIPT);
        s.push_str("</script></head><body>");
        s.push_str(body);
        s.push_str("</body></html>");
        s
    }

    fn css(&self) -> &str {
        self.css.get_or_init(|| {
            let c = &self.colors;
            let mut css = CSS
                .replace("${colors.background.takeIf { it != \"transparent\" } ?: \"white\"}", c.solid_background())
                .replace("${colors.text}", &c.text)
                .replace("${colors.secondary}", &c.secondary)
                .replace("${colors.accent}", &c.accent)
                .replace("${colors.background}", &c.background)
                .replace("${KanjiDrawings.STROKE_SECONDS * 0.9}", &kotlin_double(kanji_drawings::STROKE_SECONDS * 0.9))
                .replace("${KanjiDrawings.STROKE_SECONDS * 0.4}", &kotlin_double(kanji_drawings::STROKE_SECONDS * 0.4));
            css.push('\n');
            css.push_str(pronunciations::CSS);
            css
        })
    }

    /// What opening `character`'s "Strokes" shows (strokesRow), as HTML: its strokes drawn one
    /// after another, with their numbers (tapping them draws them again), and the tree of its
    /// parts, as Akebi's: the parts without parts of their own in a row at the bottom, each one
    /// above the parts it's made of. Tapping a part shows its strokes; tapping it again looks it
    /// up. None if its strokes aren't known.
    pub fn kanji_strokes(&self, character: &str) -> Option<String> {
        let kanji = (self.kanji_strokes)()?.get(character)?;
        let tree = !kanji.tree.parts.is_empty();
        let mut s = kanji_drawings::stroke_order(&kanji, true);
        if tree {
            s.push_str(&kanji_drawings::tree(&kanji, true));
        }
        s.push_str("<div class=\"strokes-hint\">");
        s.push_str(if tree {
            "Tap a part to see its strokes, again to look it up; tap the strokes to draw them again."
        } else {
            "Tap the strokes to draw them again."
        });
        s.push_str("</div>");
        Some(s)
    }

    /// What a kanji's "More words" ([Page::more_words_row]) shows next, as HTML: of the `words` with
    /// `character` in them, those from the `from`-th on, [MORE_WORDS] to begin with and
    /// [MORE_WORDS_NEXT] each time after, those in your deck underlined in their marks' colour; and
    /// a button with how many are left. Empty if there are no more.
    pub fn more_words(&self, character: &str, words: &[&str], from: usize) -> String {
        let mut html = String::new();
        let left = words.get(from..).unwrap_or_default();
        let (shown, left) = left.split_at(left.len().min(if from == 0 { MORE_WORDS } else { MORE_WORDS_NEXT }));
        if shown.is_empty() {
            return html;
        }
        if from > 0 {
            html.push('、');
        }
        kanji_words(&mut html, shown, &(self.deck_words)(character));
        if !left.is_empty() {
            let _ = write!(html, " <button class=\"more-words-next\" aria-label=\"{0} more words\" data-from=\"{1}\">+{0}</button>", left.len(), from + shown.len());
        }
        html
    }

    /// What opening `word`'s "Words with" shows (wordsWithRow), as HTML: the `words` that start
    /// with it (勉強…), end with it (…勉強) and have it inside (…勉強…), in a line each, those
    /// without any left out; a tap on one looks it up, as a word in a definition. A line with more
    /// than `limit` shows that many and "All ›", which searches them all (WILDCARDS).
    pub fn words_with(&self, word: &str, words: &WordsWith, limit: usize) -> String {
        let mut html = String::new();
        let lines: [(String, &Vec<Headword>); 3] = [
            (format!("{word}*"), &words.starting),
            (format!("*{word}"), &words.ending),
            (format!("**{word}**"), &words.inside),
        ];
        for (pattern, list) in lines {
            if list.is_empty() {
                continue;
            }
            html.push_str("<div class=\"words-with-line\" lang=\"ja\"><span class=\"kanji-label\">");
            html.push_str(&escape(&pattern.replace("**", "…").replace('*', "…")));
            html.push_str("</span> ");
            for headword in list.iter().take(limit) {
                html.push_str("<span class=\"word-with\" data-query=\"");
                html.push_str(&escape(&headword.expression));
                html.push_str("\">");
                html.push_str(&escape(&headword.expression));
                html.push_str("</span> ");
            }
            if list.len() > limit {
                html.push_str("<span class=\"words-with-all\" role=\"button\" lang=\"en\" data-wildcard=\"");
                html.push_str(&escape(&pattern));
                html.push_str("\">All ›</span>");
            }
            html.push_str("</div>");
        }
        if html.is_empty() {
            html.push_str("<div class=\"words-with-line\">No other words have it.</div>");
        }
        html
    }

    /// What a result's examples panel shows, as HTML: a first example, Immersion Kit's if it has
    /// one, and the others hidden, shown one by one with "More examples" (moreExamples), taking
    /// turns between the sources (`results`, in order); nothing if no source has one. A source that
    /// couldn't be asked is left out, as one without examples. Each with its furigana (else the
    /// word in bold), its translation, a 🔊 for its recording, its picture (setExampleImage), and
    /// where it's from (without links, which would leave the results). `corpus` comes after them
    /// (Kotlin's default: "").
    pub fn examples<E>(&self, results: &[(String, Result<Vec<Example>, E>)], corpus: &str) -> String {
        let lists: Vec<&Vec<Example>> = results.iter().filter_map(|(_, r)| r.as_ref().ok().filter(|l| !l.is_empty())).collect();
        let first: Option<&Example> = lists.iter().find(|l| l[0].source == example_sentences::IMMERSION_KIT).map(|l| &l[0]);
        // By identity, as the Kotlin's `!==`
        let others: Vec<Vec<&Example>> = lists.iter().map(|l| l.iter().filter(|e| !first.is_some_and(|f| std::ptr::eq(f, *e))).collect()).collect();
        let longest = others.iter().map(Vec::len).max().unwrap_or(0);
        let mut rest: Vec<&Example> = (0..longest).flat_map(|i| others.iter().filter_map(move |o| o.get(i).copied())).collect();
        let first = first.or_else(|| (!rest.is_empty()).then(|| rest.remove(0)));
        let mut s = String::new();
        if let Some(first) = first {
            example(&mut s, first, false);
        }
        for e in &rest {
            example(&mut s, e, true);
        }
        if !rest.is_empty() {
            let _ = write!(s, "<button class=\"example-more\" onclick=\"moreExamples(this)\">More examples ({})</button>", rest.len());
        }
        s.push_str(corpus);
        s
    }

    /// A word's examples from the sentences on the phone, for [ResultsHtml::examples]: a button
    /// saying how many there are, which opens them in groups by the particle right after the word
    /// (〜は) or, switched, before it (は〜, as Akebi groups them), `sides` in that order. Each group
    /// has its share of them all, its first examples and a button for more (moreGroupExamples),
    /// which Hiroi adds ten at a time (addExamples). `open`: shown open, as when there are no
    /// other examples above it.
    pub fn corpus_examples(&self, sides: &[CorpusSide], open: bool) -> String {
        let total: usize = sides.first().map_or(0, |s| s.groups.iter().map(|g| g.count).sum());
        if total == 0 {
            return String::new();
        }
        let mut s = String::new();
        let _ = write!(s, "<div class=\"example-corpus\"><button class=\"example-more example-open\" aria-expanded=\"{open}\" onclick=\"toggleCorpus(this)\">Tatoeba: ");
        let _ = write!(s, "{total}");
        s.push_str(if total == 1 { " sentence" } else { " sentences" });
        s.push_str(if open { "</button><div class=\"example-sides\">" } else { "</button><div class=\"example-sides\" hidden>" });
        if sides.len() > 1 {
            s.push_str("<div class=\"example-switch\" role=\"tablist\">");
            for (i, side) in sides.iter().enumerate() {
                let _ = write!(
                    s,
                    "<button role=\"tab\" aria-selected=\"{}\" data-side=\"{}\" onclick=\"switchExampleSide(this)\">{}</button>",
                    i == 0,
                    side_name(side.before),
                    if side.before { "Particle before" } else { "Particle after" }
                );
            }
            s.push_str("</div>");
        }
        for (i, side) in sides.iter().enumerate() {
            let _ = write!(s, "<div class=\"example-groups\" data-side=\"{}\"{}>", side_name(side.before), if i > 0 { " hidden" } else { "" });
            for group in &side.groups {
                let shown: &[Example] = side.firsts.get(&group.particle).map_or(&[], Vec::as_slice);
                s.push_str("<div class=\"example-group\" data-particle=\"");
                s.push_str(&escape(group.particle.as_deref().unwrap_or("")));
                s.push_str("\">");
                s.push_str("<div class=\"example-group-label\">");
                match &group.particle {
                    None => s.push_str("Other"),
                    Some(particle) if side.before => {
                        s.push_str("<span lang=\"ja\">");
                        s.push_str(&escape(particle));
                        s.push_str("〜</span>");
                    }
                    Some(particle) => {
                        s.push_str("<span lang=\"ja\">〜");
                        s.push_str(&escape(particle));
                        s.push_str("</span>");
                    }
                }
                let _ = write!(
                    s,
                    " <span class=\"example-share\">{} · {}%</span></div>",
                    group.count,
                    java_fixed(group.count as f64 * 100.0 / total as f64, 1)
                );
                for e in shown {
                    example(&mut s, e, false);
                }
                let left = group.count as i64 - shown.len() as i64;
                if left > 0 {
                    let _ = write!(s, "<button class=\"example-more\" onclick=\"moreGroupExamples(this)\">More ({left})</button>");
                }
                s.push_str("</div>");
            }
            s.push_str("</div>");
        }
        s.push_str("</div></div>");
        s
    }

    /// More examples of a group of [ResultsHtml::corpus_examples], for addExamples
    pub fn example_page(&self, examples: &[Example]) -> String {
        let mut s = String::new();
        for e in examples {
            example(&mut s, e, false);
        }
        s
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn side_name(before: bool) -> &'static str {
    if before { "before" } else { "after" }
}

static CREDIT_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?a\b[^>]*>").unwrap());

/// `example` for [ResultsHtml::examples], `hidden` until "More examples" shows it; its picture a thumbnail beside it, a tap shows it whole (viewExampleImage)
fn example(s: &mut String, example: &Example, hidden: bool) {
    s.push_str("<div class=\"example\"");
    if hidden {
        s.push_str(" hidden");
    }
    s.push('>');
    if let Some(image) = &example.image {
        s.push_str("<div class=\"example-image\" role=\"button\" aria-label=\"Picture\" data-url=\"");
        s.push_str(&escape(image));
        s.push_str("\" onclick=\"viewExampleImage(this)\"></div>");
    }
    s.push_str("<div class=\"example-sentence\" lang=\"ja\">");
    s.push_str(&example_sentences::sentence_html(example));
    if let Some(audio) = &example.audio {
        s.push_str(" <button class=\"example-audio\" data-url=\"");
        s.push_str(&escape(audio));
        s.push_str("\" onclick=\"hiroi({type: 'playExample', url: this.dataset.url})\">🔊</button>");
    }
    s.push_str("</div>");
    if !example.translation.is_empty() {
        s.push_str("<div class=\"example-translation\">");
        s.push_str(&escape(&example.translation));
        s.push_str("</div>");
    }
    s.push_str("<div class=\"example-credit\">");
    s.push_str(&CREDIT_LINK.replace_all(&example.credit, ""));
    s.push_str("</div></div>");
}

/// The UTF-16 units written since `start`, counted as they're written: what a page's budget
/// counts, as the Kotlin's StringBuilder's length does. Unlimited counts nothing.
struct Meter {
    budget: usize,
    scanned: usize,
    units: usize,
}

impl Meter {
    fn new(out: &str, budget: usize) -> Self {
        Meter {
            budget,
            scanned: out.len(),
            units: 0,
        }
    }

    fn unlimited() -> Self {
        Meter {
            budget: usize::MAX,
            scanned: 0,
            units: 0,
        }
    }

    /// Whether what's written since the start takes the budget
    fn reached(&mut self, out: &str) -> bool {
        if self.budget == usize::MAX {
            return false;
        }
        if let Some(new) = out.get(self.scanned..) {
            self.units += new.encode_utf16().count();
        }
        self.scanned = out.len();
        self.units >= self.budget
    }
}

/// A frequency list's value for a tag; `in_kana`: a rank of a word with kanji written in kana (㋕), not of its spelling
struct ListFrequency {
    dictionary: String,
    frequency: Frequency,
    in_kana: bool,
}

/// `result` as a page made in two parts, so that its beginning shows sooner: [Page::first] or
/// [Page::show], the page with the definitions that fit a budget, then [Page::rest], a script that
/// adds the others to it.
pub struct Page<'p> {
    html: &'p ResultsHtml,
    result: &'p LookupResult,
    anki: Option<&'p AnkiStatus>,
    styles: &'p IndexMap<String, String>,
    cards: bool,
    o: PageOptions<'p>,
    tabs: Option<Tabs>,
    /// The names of the page being made
    names: IndexMap<String, String>,
    /// The dictionaries' summaries for the page being made
    summary_of: IndexMap<String, DictionarySummary>,
    /// How the definitions of each dictionary of the page being made can be collapsed
    collapsible_of: IndexMap<String, String>,
    /// Whether the page being made shows each kanji dictionary on its own
    kanji_each: bool,
    /// How the dictionaries of the page being made write their word in their definitions
    marks_of: IndexMap<String, HeadwordMark>,
    kanji_parts: Option<&'static KanjiParts>,
    /// The kanji of the results' words
    word_kanji: IndexSet<String>,
    /// The section of tiles each result shown as a tile is in, by its index
    tile_section: HashMap<usize, usize>,
    /// The spelling groups of results listed as such: one of them shows at a time
    spellings: HashMap<usize, Vec<usize>>,
    /// The spelling groups of tiles: each is a tile of its own, whose result's choices open the others'
    tile_spellings: HashMap<usize, Vec<usize>>,
    /// The result made next, and its next definition (0: the result isn't begun)
    term: usize,
    definition: usize,
    /// Where the results shown as such end: the others are a section's tiles
    end: usize,
    /// Whether the page has all of the results
    complete: bool,
    /// The dictionaries the page has definitions of, and those whose styles it was given
    used: IndexSet<String>,
    styled: HashSet<String>,
    /// Whether the results have an "Examples" row: if there are example sources
    examples_shown: bool,
    /// Whether the result being made has its kind as a tag ([kind_tag]), so its definitions leave out the dictionaries' tags saying it
    kind_tagged: bool,
    /// The dictionaries' languages, for the results' meanings in short ([result_brief::meanings_of])
    languages: IndexMap<String, String>,
    /// The result that's open to begin with, the first not in a section of tiles; the others are folded
    /// to their header and meanings in short. None: there's none, so the first kanji is open
    open: Option<usize>,
}

impl<'p> Page<'p> {
    fn new(html: &'p ResultsHtml, result: &'p LookupResult, anki: Option<&'p AnkiStatus>, styles: &'p IndexMap<String, String>, cards: bool, mut o: PageOptions<'p>) -> Self {
        let tabs = o.tabs.take().filter(Tabs::shown);
        let kanji_parts = (html.kanji_parts)();
        let mut word_kanji = IndexSet::new();
        for term in &result.terms {
            word_kanji.extend(kanji_cards::characters(term, kanji_parts));
        }
        let mut page = Page {
            html,
            result,
            anki,
            styles,
            cards,
            o,
            tabs,
            names: (html.aliases)(),
            summary_of: (html.summaries)(),
            collapsible_of: (html.collapsible)(),
            kanji_each: (html.kanji_by_dictionary)(),
            marks_of: (html.headword_marks)(),
            kanji_parts,
            word_kanji,
            tile_section: HashMap::new(),
            spellings: HashMap::new(),
            tile_spellings: HashMap::new(),
            term: 0,
            definition: 0,
            end: result.terms.len(),
            complete: false,
            used: IndexSet::new(),
            styled: HashSet::new(),
            examples_shown: !(html.example_sources)().is_empty(),
            kind_tagged: false,
            languages: (html.languages)(),
            open: None,
        };
        for (s, section) in result.sections.iter().enumerate() {
            if section.tiles {
                for i in section.first..page.section_end(s) {
                    page.tile_section.insert(i, s);
                }
            }
        }
        // The results that are one word's spellings, by the index of each: the word's, then those
        // of its other spellings after it (TermGroup's spelling_of), in one section.
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut word: Option<usize> = None;
        let mut group: Vec<usize> = Vec::new();
        let close = |group: &mut Vec<usize>, groups: &mut HashMap<usize, Vec<usize>>| {
            if group.len() > 1 {
                for &i in group.iter() {
                    groups.insert(i, group.clone());
                }
            }
            group.clear();
        };
        for (i, term) in result.terms.iter().enumerate() {
            let same = match (&term.spelling_of, word) {
                (Some(of), Some(w)) => {
                    page.tile_section.get(&w) == page.tile_section.get(&i) && result.terms[w].expression == of.expression && result.terms[w].reading == of.reading
                }
                _ => false,
            };
            if same {
                group.push(i);
            } else {
                close(&mut group, &mut groups);
                word = Some(i);
                group.push(i);
            }
        }
        close(&mut group, &mut groups);
        page.open = (0..page.end).find(|i| !page.tile_section.contains_key(i));
        for (i, g) in groups {
            if page.tile_section.contains_key(&i) {
                page.tile_spellings.insert(i, g);
            } else {
                page.spellings.insert(i, g);
            }
        }
        page
    }

    /// The dictionaries whose styles [Page::first], [Page::show] and [Page::rest] have given the page so far
    pub fn styled_so_far(&self) -> HashSet<String> {
        self.styled.clone()
    }

    /// A dictionary's tab
    fn tab_of(&self, dictionary: &str) -> Option<&str> {
        self.tabs.as_ref()?.by_dictionary.get(dictionary).map(String::as_str)
    }

    /// The kanji of `term`'s word that get a card ([kanji_cards::characters])
    fn card_kanji(&self, term: &TermGroup) -> Vec<String> {
        kanji_cards::characters(term, self.kanji_parts)
    }

    /// The tabs `term` is in: those of its definitions' dictionaries, and 漢字 if its word has kanji
    fn tabs_of(&self, term: &TermGroup) -> Vec<String> {
        let mut tabs: Vec<String> = Vec::new();
        for entry in &term.entries {
            if let Some(tab) = self.tab_of(&entry.dictionary)
                && !tabs.iter().any(|t| t == tab)
            {
                tabs.push(tab.to_string());
            }
        }
        if !self.card_kanji(term).is_empty() {
            tabs.push(result_tabs::KANJI.to_string());
        }
        tabs
    }

    /// Whether result `i` is one of its own, not another spelling of a word ([Page::spellings])
    fn is_word(&self, i: usize) -> bool {
        self.spellings.get(&i).is_none_or(|g| g[0] == i)
    }

    /// Where the results of the section at `index` end: the next section's start, or the last result's
    fn section_end(&self, index: usize) -> usize {
        let section = &self.result.sections[index];
        if section.count >= 0 {
            section.first + section.count as usize
        } else {
            self.result.sections.get(index + 1).map_or(self.result.terms.len(), |s| s.first)
        }
    }

    /// What dictionary `title` is called on the page
    fn name<'s>(&'s self, title: &'s str) -> &'s str {
        self.names.get(title).map_or(title, String::as_str)
    }

    /// What a definition's dictionary tag says when tapped, as Yomitan's: the dictionary's title,
    /// revision, author, description, address and number of terms; or, for a kanji's (`kanji`),
    /// all but the revision and the number of kanji instead. Just the title if it isn't known.
    fn dictionary_details(&self, title: &str, kanji: bool) -> String {
        let Some(summary) = self.summary_of.get(title) else { return title.to_string() };
        let mut lines = vec![summary.title.clone()];
        if !kanji {
            lines.push(format!("rev.{}", summary.revision));
        }
        if !summary.author.is_empty() {
            lines.push(format!("Author: {}", summary.author));
        }
        if !summary.description.is_empty() {
            lines.push(format!("Description: {}", summary.description));
        }
        if !summary.url.is_empty() {
            lines.push(format!("URL: {}", summary.url));
        }
        if kanji {
            if summary.kanji > 0 {
                lines.push(format!("Kanji Count: {}", summary.kanji));
            }
        } else if summary.terms > 0 {
            lines.push(format!("Term Count: {}", summary.terms));
        }
        lines.join("\n")
    }

    /// What a frequency list's tag says when tapped, as Yomitan's: its title and how many values it has
    fn frequency_details(&self, title: &str, kanji: bool) -> String {
        let Some(summary) = self.summary_of.get(title) else { return title.to_string() };
        format!("{title}\nDictionary size: {} {}", summary.frequencies, if kanji { "kanji" } else { "terms" })
    }

    fn find_tags(&self) -> impl Fn(&str, &[String]) -> Vec<TagInfo> + '_ {
        move |dictionary, names| self.o.find_tags.as_ref().map_or_else(Vec::new, |f| f(dictionary, names))
    }

    /// The page, with the results' definitions in order until they take about `budget`
    /// characters (UTF-16 units, at least one definition); a search in sections (Latin text) all
    /// of it. Kotlin's default budget is `usize::MAX`.
    pub fn first(&mut self, budget: usize) -> String {
        let body = self.body(budget);
        let mut styles = String::new();
        for (_, sheet) in self.new_sheets() {
            styles.push_str(&sheet);
        }
        let look = (self.html.look)();
        self.html.page_html(&styles, &body, &look)
    }

    /// As [Page::first], a script that shows it in the [ResultsHtml::shell] page instead, in place
    /// of what it showed; with the look first if it changed since the page got it.
    pub fn show(&mut self, budget: usize) -> String {
        let body = self.body(budget);
        let look = (self.html.look)();
        let restyle = {
            let mut page_look = lock(&self.html.page_look);
            let restyle = if page_look.as_ref().unwrap_or(&look) == &look { String::new() } else { format!("setLook({});", quote(&look.sheet())) };
            if page_look.is_some() {
                *page_look = Some(look);
            }
            restyle
        };
        let sheets = self.sheets();
        let mut s = String::with_capacity(restyle.len() + sheets.len() + body.len() + 64);
        s.push_str(&restyle);
        s.push_str("showResults(");
        s.push_str(&sheets);
        s.push(',');
        s.push_str(&quote(&body));
        s.push_str(");");
        s
    }

    fn body(&mut self, budget: usize) -> String {
        let mut body = String::new();
        self.tab_bar(&mut body);
        if let Some(error) = self.anki.and_then(|a| a.error.as_ref()) {
            body.push_str("<div class=\"error\">");
            body.push_str(&escape(error));
            body.push_str("</div>");
        }
        let result = self.result;
        if result.sections.is_empty() {
            self.results(&mut body, budget);
        } else {
            // Each section a grid of small tiles, as Akebi shows them, that open into the whole result; the last can be results as usual
            let mut listed = false;
            for (s, section) in result.sections.iter().enumerate() {
                let last = self.section_end(s);
                if !section.title.is_empty() {
                    body.push_str("<div class=\"section\">");
                    body.push_str(&escape(&section.title));
                    body.push_str("</div>");
                }
                if !section.tiles {
                    self.term = section.first;
                    self.end = last;
                    self.definition = 0;
                    self.results(&mut body, budget);
                    listed = true;
                    break;
                }
                body.push_str("<div class=\"tiles\">");
                self.typed_tiles(&mut body, &section.results);
                for (i, term) in result.terms.iter().enumerate().take(last).skip(section.first) {
                    if self.o.tiles_search {
                        // Its result isn't in the page: a tap searches its word instead
                        let tabs = self.tabs.as_ref().map(|_| self.tabs_of(term));
                        self.tile_head(&mut body, i, term, &section.words, &format!("hiroi({{type: 'searchTile', index: {i}}})"), false, None, tabs.as_deref());
                        body.push_str("</div>");
                        continue;
                    }
                    self.tile_head(&mut body, i, term, &section.words, &format!("openTile({i})"), false, None, None);
                    body.push_str("<div class=\"tile-full\">");
                    self.definition = 0;
                    self.term_html(&mut body, i, term, &mut Meter::unlimited());
                    body.push_str("</div></div>");
                }
                body.push_str("</div>");
            }
            if !listed {
                self.term = result.terms.len();
                self.definition = 0;
                self.results(&mut body, usize::MAX);
            }
        }
        body
    }

    /// The tiles of `results`, what was searched itself, outlined, before a section's tiles: a
    /// word's other spellings not on their own, up to [MAX_TYPED_TILES], then one for the rest.
    /// Each takes you to its entry below (jumpTo()), the rest's to the first of them.
    fn typed_tiles(&self, out: &mut String, results: &[usize]) {
        let words: Vec<usize> = results.iter().copied().filter(|&i| self.is_word(i)).collect();
        let shown = if words.len() > MAX_TYPED_TILES { &words[..MAX_TYPED_TILES - 1] } else { &words[..] };
        for &i in shown {
            let term = &self.result.terms[i];
            let form = (!term.inflections.is_empty()).then(|| format!("« {}", term.inflections.join(" « ")));
            self.tile_head(out, i, term, &[], &format!("jumpTo({i})"), true, form.as_deref(), None);
            out.push_str("</div>");
        }
        let rest = &words[shown.len()..];
        if rest.is_empty() {
            return;
        }
        let _ = write!(out, "<div class=\"tile typed more\"><div class=\"tile-head\" onclick=\"jumpTo({})\">", rest[0]);
        let _ = write!(out, "+{} more ↓</div></div>", rest.len());
    }

    /// The tabs, each with how many results it has (漢字: how many kanji), without the empty
    /// ones; none if only All has any. The page shows All until [Page::show]'s script chooses one.
    fn tab_bar(&self, out: &mut String) {
        let Some(tabs) = &self.tabs else { return };
        let mut counts: IndexMap<String, usize> = IndexMap::new();
        // A word's other spellings aren't results of their own
        let words: Vec<&TermGroup> = self.result.terms.iter().enumerate().filter(|(i, _)| self.is_word(*i)).map(|(_, t)| t).collect();
        for tab in &tabs.order {
            let count = words
                .iter()
                .filter(|term| term.entries.iter().any(|e| self.tab_of(&e.dictionary) == Some(tab.as_str())))
                .count();
            counts.insert(tab.clone(), count);
        }
        let text_kanji: IndexSet<&str> = self.result.kanji.iter().map(|k| k.character.as_str()).collect();
        if tabs.kanji {
            let all: IndexSet<&str> = self.word_kanji.iter().map(String::as_str).chain(text_kanji.iter().copied()).collect();
            counts.insert(result_tabs::KANJI.to_string(), all.len());
        }
        counts.retain(|_, c| *c != 0);
        if counts.is_empty() {
            return;
        }
        out.push_str("<div class=\"tabs");
        if self.o.tab_picker {
            out.push_str(" picked");
        }
        out.push_str("\" id=\"tabs\" data-selected=\"\" role=\"tablist\">");
        let others = text_kanji.iter().filter(|k| !self.word_kanji.contains(**k)).count();
        tab(out, "", "All", words.len() + others);
        for (t, count) in &counts {
            tab(out, t, t, *count);
        }
        out.push_str("</div>");
    }

    /// A script that adds the rest of the results to the page [Page::first] or [Page::show] made,
    /// and their styles; None if it has them all.
    pub fn rest(&mut self) -> Option<String> {
        if self.complete {
            return None;
        }
        let mut content = String::new();
        if self.definition > 0 {
            // The result the page ends in the middle of: its other definitions
            let term = &self.result.terms[self.term];
            let mut items = String::new();
            let defs = term.definitions();
            self.definitions(&mut items, term, &defs, &mut Meter::unlimited());
            let _ = write!(content, "addDefinitions({},{});", self.term, quote(&items));
            self.term += 1;
            self.definition = 0;
        }
        let mut more = String::new();
        self.results(&mut more, usize::MAX);
        if !more.is_empty() {
            content.push_str("addResults(");
            content.push_str(&quote(&more));
            content.push_str(");");
        }
        // The styles first, so the definitions never show without them; what's added shown as the chosen tab says
        Some(format!("addStyles({});{content}applyTab();", self.sheets()))
    }

    /// The styles as a script's object of each dictionary's styles; the page keeps those it has, so it only parses them once.
    fn sheets(&mut self) -> String {
        let sheets = self.new_sheets();
        let mut s = String::from("{");
        for (i, (dictionary, sheet)) in sheets.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&quote(dictionary));
            s.push(':');
            s.push_str(&quote(sheet));
        }
        s.push('}');
        s
    }

    /// Each dictionary's styles that the page needs and wasn't given, only for its own definitions (CSS nesting, as Jitendex itself uses)
    fn new_sheets(&mut self) -> Vec<(String, String)> {
        let mut sheets = Vec::new();
        for dictionary in &self.used {
            if self.o.has_styles.as_ref().is_some_and(|f| f(dictionary)) || !self.styled.insert(dictionary.clone()) {
                continue;
            }
            if let Some(sheet) = self.styles.get(dictionary) {
                sheets.push((dictionary.clone(), format!(".glossary[data-dictionary=\"{}\"] {{\n{sheet}\n}}\n", css_string(dictionary))));
            }
        }
        sheets
    }

    /// The results from the next on, until their definitions take `budget` characters, then the kanji results.
    fn results(&mut self, out: &mut String, budget: usize) {
        let mut meter = Meter::new(out, budget);
        let result = self.result;
        while self.term < self.end {
            if self.definition == 0 && meter.reached(out) {
                return;
            }
            let index = self.term;
            if !self.term_html(out, index, &result.terms[index], &mut meter) {
                return;
            }
            self.term += 1;
            self.definition = 0;
        }
        // The kanji of the text, each once with all its dictionaries': in 漢字 too, unless a word's kanji there show it already
        let mut by_character: IndexMap<&str, Vec<&KanjiEntry>> = IndexMap::new();
        for k in &result.kanji {
            by_character.entry(k.character.as_str()).or_default().push(k);
        }
        for (character, entries) in by_character {
            let mut names: IndexMap<String, Vec<String>> = IndexMap::new();
            for e in &entries {
                names.insert(e.dictionary.clone(), e.tags.split(' ').map(str::to_string).collect());
            }
            let tags = tags::expand_all(self.find_tags(), &names);
            let tab = if self.tabs.as_ref().is_some_and(|t| t.kanji) && !self.word_kanji.contains(character) { result_tabs::KANJI } else { "" };
            self.kanji(out, character, &entries, &tags, Some(tab));
        }
        self.complete = true;
    }

    /// Result `index` from its next definition on, until the definitions since the meter's start
    /// take its budget: false if they do, the result then ending there.
    fn term_html(&mut self, out: &mut String, index: usize, term: &TermGroup, meter: &mut Meter) -> bool {
        if self.definition == 0 {
            let tables = conjugation_table::of(term);
            self.kind_tagged = !tables.is_empty();
            self.header(out, index, term, &tables);
        }
        let defs = term.definitions();
        let whole = self.definitions(out, term, &defs, meter);
        // Shown if the definitions are longer than the look's lines (LONG_RESULTS)
        out.push_str("</ol><button class=\"long-toggle\" aria-expanded=\"false\" onclick=\"toggleLong(this)\"></button>");
        if whole && !term.more.is_empty() {
            self.more(out, index, term);
        }
        out.push_str("</div>");
        whole
    }

    /// Result `index`'s `comment`, which a tap edits as ✎ does; hidden without one, until setComment() gives it one
    fn comment(&self, out: &mut String, index: usize, comment: Option<&str>) {
        let _ = write!(out, "<div class=\"comment\" id=\"comment{index}\" role=\"button\" onclick=\"hiroi({{type: 'comment', index: {index}}})\"");
        if comment.is_none() {
            out.push_str(" hidden");
        }
        out.push('>');
        out.push_str(&escape(comment.unwrap_or("")));
        out.push_str("</div>");
    }

    /// Found by meaning, `term`'s other entries (TermGroup's `more`): its whole entry, as a lookup
    /// of the word shows it, folded under a button saying how many definitions of which
    /// dictionaries they are. (Results found by meaning are shown whole, in sections, so the
    /// results' rest ([Page::rest]) never ends in one.)
    fn more(&mut self, out: &mut String, index: usize, term: &TermGroup) {
        let more = TermGroup {
            entries: term.more.clone(),
            more: Vec::new(),
            ..term.clone()
        };
        let defs = more.definitions();
        let count = defs.len();
        if count == 0 {
            return;
        }
        let mut dictionaries: IndexSet<&str> = IndexSet::new();
        for d in &defs {
            dictionaries.insert(self.name(&d.entry.dictionary));
        }
        let dictionaries = dictionaries.into_iter().collect::<Vec<_>>().join(", ");
        let _ = write!(out, "<button class=\"more-toggle\" aria-expanded=\"false\" aria-controls=\"more{index}\" onclick=\"toggleMore(this)\">");
        let _ = write!(out, "Full entry: {count}{}", if count == 1 { " more definition" } else { " more definitions" });
        out.push_str(" · ");
        out.push_str(&escape(&dictionaries));
        out.push_str("</button>");
        let _ = write!(out, "<ol class=\"definitions more\" id=\"more{index}\" start=\"{}\" hidden>", term.definitions().len() + 1);
        let shown = self.definition;
        self.definition = 0;
        self.definitions(out, &more, &defs, &mut Meter::unlimited());
        self.definition = shown;
        out.push_str("</ol>");
    }

    /// `tables`: `term`'s conjugations ([conjugation_table::of]), none if it doesn't conjugate
    fn header(&self, out: &mut String, index: usize, term: &TermGroup, tables: &[Conjugations]) {
        let group = self.spellings.get(&index);
        // Folded but the first, and its other spellings; never in a tile, which opens whole
        let folded = !self.tile_section.contains_key(&index) && self.open.is_some_and(|o| o != index && !group.is_some_and(|g| g.contains(&o)));
        out.push_str("<div class=\"entry");
        if group.is_some_and(|g| g[0] != index) {
            out.push_str(" unchosen");
        }
        if folded {
            out.push_str(" folded");
        }
        out.push('"');
        if let Some(g) = group {
            let _ = write!(out, " data-spellings=\"{}\" data-index=\"{index}\"", g[0]);
        }
        if self.tabs.is_some() {
            out.push_str(" data-tabs=\"");
            out.push_str(&escape(&self.tabs_of(term).join(" ")));
            out.push('"');
        }
        out.push('>');
        if let Some(g) = group {
            self.spelling_choices(out, index, g, false);
        } else if let Some(g) = self.tile_spellings.get(&index) {
            self.spelling_choices(out, index, g, true);
        }
        out.push_str("<div class=\"header\"><span class=\"headword\" lang=\"ja\">");
        // Grouped by term or related terms, a result can have several headwords, as in Yomitan.
        // Each one breaks inside only if it doesn't fit a line of its own, so a narrow panel moves the buttons instead.
        let kanji = self.card_kanji(term);
        for (i, headword) in term.headwords.iter().enumerate() {
            if i > 0 {
                out.push_str("<span class=\"separator\">・</span>");
            }
            out.push_str("<span class=\"word\">");
            headword_html(out, index, headword, &kanji);
            out.push_str("</span>");
        }
        out.push_str("</span><div class=\"actions\">");
        if self.o.audio {
            let _ = write!(out, "<button class=\"audio\" id=\"audio{index}\" data-index=\"{index}\" onclick=\"hiroi({{type: 'playAudio', index: {index}}})\" ");
            let _ = write!(out, "oncontextmenu=\"hiroi({{type: 'audioMenu', index: {index}}}); return false;\">🔊</button>");
        }
        if self.o.comments.is_some() {
            let _ = write!(out, "<button class=\"comment-edit\" aria-label=\"Comment\" onclick=\"hiroi({{type: 'comment', index: {index}}})\">✎</button>");
        }
        // Shown when the word has a note (or once one was added), like Yomitan's "view note" button.
        let has_note = self.anki.is_some_and(|a| a.notes.contains_key(&term.expression));
        // Anki's card, with how many notes if there are several; long-pressed, the card dialog, as ＋'s is (to add it again)
        let _ = write!(
            out,
            "<button class=\"card icon open\" id=\"open{index}\" aria-label=\"Open in Anki\" title=\"Open in Anki\" onclick=\"hiroi({{type: 'openNote', index: {index}}})\""
        );
        if self.cards {
            let _ = write!(out, " data-index=\"{index}\"");
        }
        if !has_note {
            out.push_str(" style=\"display:none\"");
        }
        out.push('>');
        out.push_str(ANKI_ICON);
        out.push_str("<span class=\"count\"></span></button>");
        if self.cards {
            self.other_forms(out, index);
        }
        // Long-pressed, the card's sentence is chosen first; that still works when a tap does nothing (blocked: already in Anki, or added)
        if self.cards {
            out.push_str("<button class=\"card icon");
            out.push_str(if self.o.checking_cards { " checking\" disabled" } else { "\"" });
            let _ = write!(
                out,
                " id=\"card{index}\" data-index=\"{index}\" onclick=\"if (!this.classList.contains('blocked')) hiroi({{type: 'addCard', index: {index}, marks: marks({index})}})\" "
            );
            let _ = write!(
                out,
                "aria-label=\"＋ Anki\" title=\"＋ Anki\" oncontextmenu=\"if (!this.disabled) hiroi({{type: 'editCard', index: {index}, marks: marks({index})}}); return false;\">"
            );
            out.push_str(ANKI_ADD_ICON);
            out.push_str("</button>");
        }
        out.push_str(fold_button(folded));
        out.push_str("</div></div>");
        meanings_in_short(out, &result_brief::meanings_of(term, &self.languages));
        self.headword_tags(out, term);
        if !term.inflections.is_empty() {
            inflections(out, index, &term.inflections);
        }

        let mut tags = String::new();
        kind_tag(&mut tags, index, tables);
        let rule = (self.html.word_rule)(&term.expression);
        if let Some(rule) = &rule {
            rule_tag(&mut tags, index, rule, &term.expression);
        } else if let Some(anki) = self.anki
            && anki.error.is_none()
        {
            let id = format!("anki{index}");
            if anki.notes.contains_key(&term.expression) {
                tag(&mut tags, "anki", "✓ in Anki", None, Some(&id), None, false);
            } else {
                // Out of sight, as ＋ Anki says it's not in Anki: for inAnki(), once it is
                tag(&mut tags, "not-anki", "", None, Some(&id), None, false);
            }
        }
        if let Some(stats) = self.o.lookups.as_ref().and_then(|f| f(&term.expression)).filter(|s| s.lookups > 1) {
            let details = format!("Looked up {} times, the first on {}", stats.lookups, lookup_history::date(stats.first, &self.html.zone));
            tag(&mut tags, "lookups", &format!("{}×", stats.lookups), None, None, Some(&details), false);
        }
        self.frequency_tags(&mut tags, &self.term_frequencies(term), false);
        self.pronunciations(&mut tags, term);
        let words_with = WordsWith::searched(&term.expression);
        // 語 and 例 on the tags' right, so the tags (even none) are there to keep the rest under them
        if words_with || self.examples_shown {
            out.push_str("<div class=\"entry-tools\">");
            if words_with {
                let _ = write!(
                    out,
                    "<button class=\"entry-tool panel-toggle words-tool\" lang=\"ja\" aria-label=\"Words with {}\" title=\"Words with {0}\" aria-expanded=\"false\" aria-controls=\"words{index}\" onclick=\"entryPanel(this)\">語</button>",
                    escape(&term.expression)
                );
            }
            if self.examples_shown {
                let _ = write!(
                    out,
                    "<button class=\"entry-tool panel-toggle examples-tool pending\" lang=\"ja\" aria-label=\"Examples\" title=\"Examples\" aria-expanded=\"false\" aria-controls=\"examples{index}\" onclick=\"entryPanel(this)\">例</button>"
                );
            }
            out.push_str("</div>");
        }
        if !tags.is_empty() || words_with || self.examples_shown {
            out.push_str("<div class=\"tags\">");
            out.push_str(&tags);
            out.push_str("</div>");
        }
        conjugations_panel(out, index, term, tables);
        if words_with {
            words_with_panel(out, index, term);
        }
        if self.examples_shown {
            examples_panel(out, index, term);
        }
        if let Some(comments) = &self.o.comments {
            self.comment(out, index, comments(&term.expression, &term.reading).as_deref());
        }
        self.kanji_of(out, index, term);
        let _ = write!(out, "<ol class=\"definitions\" id=\"definitions{index}\">");
    }

    /// A ⚠ before the card button of a word with other forms (LookupResult's other_forms: 何時 of
    /// いつ), shown when one of them is in Anki, which it says when tapped, so the word doesn't get
    /// a second note by another spelling. Hidden until then: Anki's answer shows it (otherForms()).
    /// Not when this spelling is in Anki itself (or has a rule), which its tag says (inAnki() hides it).
    fn other_forms(&self, out: &mut String, index: usize) {
        let forms = self.result.other_forms(index);
        if forms.is_empty() {
            return;
        }
        let in_anki = |form: &str| {
            self.anki.and_then(|a| a.notes.get(form)).is_some_and(|n| !n.is_empty()) || (self.html.word_rule)(form).is_some_and(|r| r.form_of.is_none())
        };
        let in_anki: Vec<&String> = if in_anki(&self.result.terms[index].expression) { Vec::new() } else { forms.iter().filter(|f| in_anki(f)).collect() };
        let _ = write!(
            out,
            "<span class=\"other-form\" id=\"forms{index}\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\""
        );
        if in_anki.is_empty() {
            out.push_str(" hidden");
        } else {
            out.push_str(" data-details=\"");
            out.push_str(&escape(&other_forms_details(&in_anki)));
            out.push('"');
        }
        out.push_str(">\u{26A0}\u{FE0E}</span>");
    }

    /// The word's spellings in the results `group` (one word, written differently: いつ, 何時), the
    /// one at `index` chosen; choosing another (spell()) shows its result instead, so its card,
    /// audio and Anki note are that spelling's. In `tiles`, it opens that spelling's tile instead
    /// (spellTile()), which has its result.
    fn spelling_choices(&self, out: &mut String, index: usize, group: &[usize], tiles: bool) {
        out.push_str("<div class=\"spellings\" role=\"radiogroup\">");
        for &i in group {
            let _ = write!(
                out,
                "<span class=\"spelling{}\" role=\"radio\" aria-checked=\"{}\"",
                if i == index { " chosen" } else { "" },
                i == index
            );
            let _ = write!(
                out,
                " tabindex=\"0\" lang=\"ja\" data-spellings=\"{}\" data-index=\"{i}\" onclick=\"{}(this)\">",
                group[0],
                if tiles { "spellTile" } else { "spell" }
            );
            out.push_str(&escape(&self.result.terms[i].expression));
            out.push_str("</span>");
        }
        out.push_str("</div>");
    }

    /// The tags of `term`'s headwords, from their entries' term tags, as Yomitan groups them
    /// (groupTermTags): a tag for only some of the headwords says which they are when tapped.
    fn headword_tags(&self, out: &mut String, term: &TermGroup) {
        let mut grouped: IndexMap<Tag, Vec<usize>> = IndexMap::new();
        for i in 0..term.headwords.len() {
            let mut names: IndexMap<String, Vec<String>> = IndexMap::new();
            for entry in term.entries.iter().filter(|e| term.headword_index(e) == i) {
                names.entry(entry.dictionary.clone()).or_default().extend(entry.term_tags.split(' ').map(str::to_string));
            }
            for tag in tags::expand_all(self.find_tags(), &names) {
                grouped.entry(tag).or_default().push(i);
            }
        }
        if grouped.is_empty() {
            return;
        }
        out.push_str("<div class=\"tags headword-tags\">");
        for (tag, indices) in &grouped {
            let only = (indices.len() < term.headwords.len()).then(|| {
                indices
                    .iter()
                    .map(|&i| {
                        let h = &term.headwords[i];
                        format!("<span class=\"tag-details-disambiguation\">{}</span>", furigana::html(&furigana::distribute(&h.expression, &h.reading)))
                    })
                    .collect::<String>()
            });
            tag_label(out, tag, only.as_deref());
        }
        out.push_str("</div>");
    }

    /// `term`'s pronunciations of its reading: a line per dictionary, its tag then each
    /// pronunciation with its own tags, as Yomitan's pronunciation groups. Pitch accents in the
    /// forms `pitch_accents` asks for (none without any), IPA as it is. In the tags' row, only the
    /// first shows, in a purple pill without its dictionary or tags (with "+N" saying how many
    /// more there are), until tapped it shows them all, a line each under the tags with their
    /// dictionaries (morePronunciations()); tapped again, it's back to the one.
    fn pronunciations(&self, out: &mut String, term: &TermGroup) {
        let forms = self.o.pitch_accents;
        let groups = pronunciations::groups(term, forms.any());
        if groups.is_empty() {
            return;
        }
        let more = groups.iter().map(|g| g.pronunciations.len()).sum::<usize>() as i64 - 1;
        out.push_str("<ul class=\"pronunciation-group-list\">");
        for (g, group) in groups.iter().enumerate() {
            out.push_str("<li class=\"pronunciation-group\">");
            tag(out, "pitch", self.name(&group.dictionary), None, None, Some(&group.dictionary), false);
            out.push_str("<ul class=\"pronunciation-list\">");
            for (p, pronunciation) in group.pronunciations.iter().enumerate() {
                let first = g == 0 && p == 0;
                out.push_str(if first {
                    "<li class=\"pronunciation first\" role=\"button\" tabindex=\"0\" aria-label=\"All pronunciations\" aria-expanded=\"false\" onclick=\"morePronunciations(this)\""
                } else {
                    "<li class=\"pronunciation\""
                });
                match pronunciation {
                    Pronunciation::Pitch(_) => out.push_str(" data-pronunciation-type=\"pitch-accent\" lang=\"ja\">"),
                    Pronunciation::Transcription { .. } => out.push_str(" data-pronunciation-type=\"phonetic-transcription\">"),
                }
                for tag in tags::expand(self.find_tags(), &group.dictionary, pronunciation.tags()) {
                    tag_label(out, &tag, None);
                }
                match pronunciation {
                    Pronunciation::Pitch(pitch) => out.push_str(&pronunciations::html(&term.reading, pitch, forms)),
                    Pronunciation::Transcription { ipa, .. } => {
                        out.push_str("<span class=\"pronunciation-text-container\">");
                        out.push_str(&escape(ipa));
                        out.push_str("</span>");
                    }
                }
                if first && more > 0 {
                    let _ = write!(out, "<span class=\"more\" data-more=\"+{more}\">+{more}</span>");
                }
                out.push_str("</li>");
            }
            out.push_str("</ul></li>");
        }
        out.push_str("</ul>");
    }

    /// The tags of each of `defs`, marked where they repeat the previous definition's
    fn definition_tags(&self, defs: &[Definition]) -> Vec<Vec<Tag>> {
        let expanded: Vec<(String, Vec<Tag>)> = defs
            .iter()
            .map(|d| {
                let names: Vec<&str> = d.entry.definition_tags.split(' ').collect();
                (d.entry.dictionary.clone(), tags::expand(self.find_tags(), &d.entry.dictionary, &names))
            })
            .collect();
        tags::flag_redundant(&expanded)
    }

    /// `term`'s definitions (`defs`, its `definitions()`) from the next on, until those since the
    /// meter's start take its budget (after at least one): false if they do.
    fn definitions(&mut self, out: &mut String, term: &TermGroup, defs: &[Definition], meter: &mut Meter) -> bool {
        if self.definition >= defs.len() {
            return true;
        }
        let tags = self.definition_tags(defs);
        while self.definition < defs.len() {
            if self.definition > 0 && meter.reached(out) {
                return false;
            }
            let item = &defs[self.definition];
            // For some of the headwords only, as Yomitan marks it ("見る only")
            let only = (term.headwords.len() > 1 && item.headword_indices.len() < term.headwords.len())
                .then(|| item.headword_indices.iter().map(|&i| headword_label(term, i)).collect::<Vec<_>>().join("、") + " only");
            let shown: Vec<&Tag> = tags[self.definition]
                .iter()
                .filter(|t| !(self.o.compact_tags && t.redundant) && !(self.kind_tagged && conjugation_class(&t.name)))
                .collect();
            // As in Yomitan, the dictionary of a definition after one of its own repeats it
            let dictionary_tag = !self.o.compact_tags || !defs[..self.definition].iter().any(|d| d.entry.dictionary == item.entry.dictionary);
            self.definition_html(out, &item.entry, &shown, dictionary_tag, only.as_deref(), self.tab_of(&item.entry.dictionary), Some(term));
            if !self.used.contains(&item.entry.dictionary) {
                self.used.insert(item.entry.dictionary.clone());
            }
            self.definition += 1;
        }
        true
    }

    /// A definition of `entry` with its `tags`, and its dictionary's if `dictionary_tag`; `tab`: its
    /// dictionary's, if the page has tabs. Its word is shown where it writes a mark for it
    /// ([HeadwordMark::fill]), which `term`'s word classes help with.
    #[allow(clippy::too_many_arguments)]
    fn definition_html(&self, out: &mut String, entry: &TermEntry, tags: &[&Tag], dictionary_tag: bool, only: Option<&str>, tab: Option<&str>, term: Option<&TermGroup>) {
        // Collapsible as Yomitan's: to its first lines, with a button for the rest; unless forced, only
        // if it has more (the page's checkCollapsible() measures it), so "collapse-check" until then
        let collapse = match self.collapsible_of.get(&entry.dictionary).map(String::as_str) {
            Some("expanded") => Some("collapse-check"),
            Some("collapsed") => Some("collapse-check collapsed"),
            Some("force-expanded") => Some("collapsible"),
            Some("force-collapsed") => Some("collapsible collapsed"),
            _ => None,
        };
        out.push_str("<li");
        if let Some(collapse) = collapse {
            out.push_str(" class=\"");
            out.push_str(collapse);
            out.push('"');
        }
        if let Some(tab) = tab {
            out.push_str(" data-tab=\"");
            out.push_str(&escape(tab));
            out.push('"');
        }
        out.push_str("><div class=\"definition-tags\">");
        if let Some(only) = only {
            tag(out, "only", only, None, None, None, false);
        }
        for t in tags {
            tag_label(out, t, None);
        }
        if dictionary_tag {
            tag(out, "dictionary", self.name(&entry.dictionary), None, None, Some(&self.dictionary_details(&entry.dictionary, false)), true);
        }
        out.push_str("</div><div class=\"glossary\" lang=\"en\" data-dictionary=\"");
        out.push_str(&escape(&entry.dictionary));
        out.push_str("\">");
        // Each item with its place in the glossary, for marking part of it (MARKS)
        let filled = self.marks_of.get(&entry.dictionary).map(|mark| {
            let inflects = term.is_some_and(|t| HeadwordMark::inflects_term(t, &entry.expression));
            let existing = self.html.existing_forms.as_deref().map(|f| f as &dyn Fn(&[&str]) -> HashSet<String>);
            mark.fill(&entry.glossary, &entry.expression, inflects, existing)
        });
        let glossary = filled.as_deref().unwrap_or(&entry.glossary);
        let media = |path: &str| self.o.media.as_ref().and_then(|m| m(&entry.dictionary, path));
        let items: Vec<(usize, String)> = match serde_json::from_str::<Value>(glossary) {
            Ok(Value::Array(array)) => array
                .iter()
                .enumerate()
                .map(|(i, item)| (i, structured_html::item_with(item, &media)))
                .filter(|(_, html)| !html.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        if let [(i, html)] = items.as_slice() {
            let _ = write!(out, "<div class=\"glossary-item\" data-item=\"{i}\">{html}</div>");
        } else {
            out.push_str("<ul class=\"glossary-items\">");
            for (i, html) in &items {
                let _ = write!(out, "<li class=\"glossary-item\" data-item=\"{i}\">{html}</li>");
            }
            out.push_str("</ul>");
        }
        out.push_str("</div>");
        if let Some(collapse) = collapse {
            let _ = write!(
                out,
                "<button class=\"expand\" aria-label=\"Show all\" aria-expanded=\"{}\" onclick=\"toggleCollapsed(this)\"></button>",
                !collapse.ends_with("collapsed")
            );
        }
        out.push_str("</li>");
    }

    /// Each headword's frequencies (for its reading); with several headwords, each says which it's for.
    fn term_frequencies(&self, term: &TermGroup) -> Vec<ListFrequency> {
        let mut list = Vec::new();
        for (i, headword) in term.headwords.iter().enumerate() {
            // A word written in kana has only ranks in kana: they're its spelling's
            let kanji = headword.expression.chars().any(japanese::is_kanji);
            for meta in term.meta.iter().filter(|m| m.expression == headword.expression) {
                let Some(frequency) = yomitan::frequency(meta, Some(&headword.reading)) else { continue };
                let in_kana = kanji && frequency.in_kana();
                let shown = if term.headwords.len() > 1 {
                    Frequency {
                        display: format!("{} {}", headword_label(term, i), frequency.display),
                        ..frequency
                    }
                } else {
                    frequency
                };
                list.push(ListFrequency {
                    dictionary: meta.dictionary.clone(),
                    frequency: shown,
                    in_kana,
                });
            }
        }
        list
    }

    /// One tag per dictionary with all its values, as Yomitan groups them; or, with
    /// [Frequencies::average] and more than one list of ranks, one rank tag ([RANK_ICON] and the
    /// harmonic mean of each list's lowest value), which tapped shows the lists' own tags after it
    /// (moreTags()), and a − while they show. A word with kanji has the mean of its spelling's
    /// ranks, and beside it that of its ranks in kana, if a list has them and it isn't much rarer so
    /// (上手い "1739 · 535㋕": it's mostly written うまい; [yomitan::average_ranks]).
    fn frequency_tags(&self, out: &mut String, list: &[ListFrequency], kanji: bool) {
        let mut by_dictionary: IndexMap<&str, Vec<&ListFrequency>> = IndexMap::new();
        for f in list {
            by_dictionary.entry(f.dictionary.as_str()).or_default().push(f);
        }
        let mut each = String::new();
        for (dictionary, values) in &by_dictionary {
            let displays: IndexSet<&str> = values.iter().map(|v| v.frequency.display.as_str()).collect();
            let value = escape(&displays.into_iter().collect::<Vec<_>>().join(", "));
            tag(&mut each, "frequency", self.name(dictionary), Some(&value), None, Some(&self.frequency_details(dictionary, kanji)), false);
        }
        let frequencies = &self.o.frequencies;
        if frequencies.average {
            let lists: Vec<&Vec<&ListFrequency>> = by_dictionary.iter().filter(|(d, _)| !frequencies.occurrence_based.contains(**d)).map(|(_, v)| v).collect();
            let lowest = |values: &[&ListFrequency], in_kana: bool| values.iter().filter(|v| v.in_kana == in_kana).filter_map(|v| v.frequency.value.filter(|&v| v > 0)).min();
            // A mean of one rank would only be that list's
            if lists.iter().filter(|values| values.iter().any(|v| v.frequency.value.unwrap_or(0) > 0)).count() > 1 {
                let (written, in_kana) = yomitan::average_ranks(&lists.iter().map(|l| (lowest(l, false), lowest(l, true))).collect::<Vec<_>>());
                out.push_str("<span class=\"tag frequency average\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"moreTags(this)\">");
                out.push_str("<span class=\"label\" role=\"img\" aria-label=\"Rank\">");
                out.push_str(RANK_ICON);
                out.push_str("</span><span class=\"value\">");
                if let Some(written) = written {
                    let _ = write!(out, "{written}");
                }
                if written.is_some() && in_kana.is_some() {
                    out.push_str("<span class=\"kana-rank\"> · ");
                }
                if let Some(in_kana) = in_kana {
                    let _ = write!(out, "{in_kana}<span role=\"img\" aria-label=\" in kana\">{}</span>", yomitan::KANA_MARK);
                }
                if written.is_some() && in_kana.is_some() {
                    out.push_str("</span>");
                }
                out.push_str("</span><span class=\"more\">−</span></span>");
                out.push_str("<span class=\"more-tags\" hidden>");
                out.push_str(&each);
                out.push_str("</span>");
                return;
            }
        }
        out.push_str(&each);
    }

    /// The kanji of `term`'s word ([Page::card_kanji]), one at a time under its tags once it's
    /// tapped in the headword ([headword_html]): what its kanji dictionaries say of each, as one
    /// ([Page::kanji_combined]) or each on its own ([Page::kanji_dictionary]), the frequency
    /// dictionaries' ranks, and its parts
    fn kanji_of(&self, out: &mut String, index: usize, term: &TermGroup) {
        let characters = self.card_kanji(term);
        if characters.is_empty() {
            return;
        }
        let _ = write!(out, "<div class=\"kanji-breakdown\" id=\"kanji{index}\">");
        for (k, character) in characters.iter().enumerate() {
            let _ = write!(out, "<div class=\"kanji-card\" id=\"kanji{index}-{k}\" hidden><div class=\"kanji-character\" lang=\"ja\">");
            out.push_str(&escape(character));
            out.push_str("</div><div>");
            let entries: Vec<&KanjiEntry> = term.kanji.iter().filter(|k| k.character == *character).collect();
            let deck = (self.html.deck_words)(character);
            if !entries.is_empty() {
                if self.kanji_each {
                    for kanji in &entries {
                        self.kanji_dictionary(out, &kanji_cards::info(kanji), &deck);
                    }
                } else {
                    self.kanji_combined(out, character, &entries, &deck);
                }
                self.kanji_ranks(out, &entries);
            }
            more_words_row(out, character, &entries);
            self.kanji_parts_html(out, character);
            self.deck_words_row(out, character, &deck);
            self.strokes_row(out, character);
            out.push_str("</div></div>");
        }
        out.push_str("</div>");
    }

    /// What the kanji dictionaries' `entries` say of `character`, as one ([kanji_cards::combine]):
    /// each one's meanings, the readings once with their share of words, the numbers, the words
    /// written with it (those in your `deck` marked) and the notes
    fn kanji_combined(&self, out: &mut String, character: &str, entries: &[&KanjiEntry], deck: &[(String, i32)]) {
        let infos: Vec<Info> = entries.iter().map(|k| kanji_cards::info(k)).collect();
        let known_parts = self.kanji_parts.is_some_and(|p| p.has(character));
        let combined = kanji_cards::combine(&infos, character, known_parts);
        for (dictionary, meanings) in &combined.meanings {
            out.push_str("<div class=\"kanji-dictionary\">");
            tag(out, "dictionary", self.name(dictionary), None, None, Some(&self.dictionary_details(dictionary, true)), true);
            out.push(' ');
            out.push_str(&escape(&meanings.join(", ")));
            out.push_str("</div>");
        }
        let readings: Vec<(&str, &Vec<Readings>)> = [("On", &combined.on), ("Kun", &combined.kun)].into_iter().filter(|(_, l)| !l.is_empty()).collect();
        if !readings.is_empty() {
            out.push_str("<div class=\"kanji-readings\" lang=\"ja\">");
            let parts: Vec<String> = readings.iter().map(|(label, list)| format!("<span class=\"kanji-label\">{label}</span> {}", kanji_readings(list))).collect();
            out.push_str(&parts.join(" · "));
            out.push_str("</div>");
        }
        if !combined.in_words.is_empty() {
            out.push_str("<div class=\"kanji-readings\" lang=\"ja\"><span class=\"kanji-label\">");
            out.push_str(if readings.is_empty() { "Readings" } else { "Also in words" });
            out.push_str("</span> ");
            out.push_str(&kanji_readings(&combined.in_words));
            out.push_str("</div>");
        }
        if !combined.numbers.is_empty() {
            out.push_str("<div class=\"kanji-numbers\">");
            out.push_str(&combined.numbers.iter().map(|n| escape(n)).collect::<Vec<_>>().join(" · "));
            out.push_str("</div>");
        }
        self.kanji_words_and_notes(out, &combined.words, &combined.notes, deck);
    }

    /// What one kanji dictionary (`info`) says of a kanji, as Yomitan shows each: its meanings by its name, readings, numbers, words (those in your `deck` marked) and notes
    fn kanji_dictionary(&self, out: &mut String, info: &Info, deck: &[(String, i32)]) {
        out.push_str("<div class=\"kanji-dictionary\">");
        tag(out, "dictionary", self.name(&info.dictionary), None, None, Some(&self.dictionary_details(&info.dictionary, true)), true);
        if !info.meanings.is_empty() {
            out.push(' ');
            out.push_str(&escape(&info.meanings.join(", ")));
        }
        out.push_str("</div>");
        // JPDB's readings in words are none of on and kun
        let readings: Vec<(&str, Vec<Readings>)> = [("On", kanji_cards::ON), ("Kun", kanji_cards::KUN), ("Readings", kanji_cards::USAGE)]
            .into_iter()
            .map(|(label, kind)| {
                let list = info
                    .readings
                    .iter()
                    .filter(|r| r.kind == kind)
                    .map(|r| Readings::new(vec![r.text.clone()], r.share_text().as_deref()))
                    .collect::<Vec<_>>();
                (label, list)
            })
            .filter(|(_, l)| !l.is_empty())
            .collect();
        if !readings.is_empty() {
            out.push_str("<div class=\"kanji-readings\" lang=\"ja\">");
            let parts: Vec<String> = readings.iter().map(|(label, list)| format!("<span class=\"kanji-label\">{label}</span> {}", kanji_readings(list))).collect();
            out.push_str(&parts.join(" · "));
            out.push_str("</div>");
        }
        if !info.stats.is_empty() {
            out.push_str("<div class=\"kanji-numbers\">");
            out.push_str(&info.stats.iter().map(|(_, s)| escape(s)).collect::<Vec<_>>().join(" · "));
            out.push_str("</div>");
        }
        self.kanji_words_and_notes(out, &info.words, &info.notes, deck);
    }

    /// The words written with a kanji, the commonest first, a tap looking the whole word up (not
    /// from the letter tapped, as in a definition), those in your `deck` underlined in their
    /// marks' colour, as in "In your deck"; and labelled notes ("漢字分解 扌 員")
    fn kanji_words_and_notes(&self, out: &mut String, words: &[String], notes: &[(String, String)], deck: &[(String, i32)]) {
        if !words.is_empty() {
            out.push_str("<div class=\"kanji-words\" lang=\"ja\"><span class=\"kanji-label\">Words</span> ");
            kanji_words(out, &(self.html.commonest_first)(words), deck);
            out.push_str("</div>");
        }
        for (label, text) in notes {
            out.push_str("<div class=\"kanji-numbers\" lang=\"ja\"><span class=\"kanji-label\">");
            out.push_str(&escape(label));
            out.push_str("</span> ");
            out.push_str(&escape(text));
            out.push_str("</div>");
        }
    }

    /// The frequency dictionaries' ranks of a kanji, once: every kanji dictionary's entry (`entries`) has them all
    fn kanji_ranks(&self, out: &mut String, entries: &[&KanjiEntry]) {
        let mut seen: HashSet<&str> = HashSet::new();
        let ranks: Vec<String> = entries
            .iter()
            .flat_map(|e| &e.frequencies)
            .filter(|(d, _)| seen.insert(d.as_str()))
            .map(|(d, f)| escape(&format!("{} {}", self.name(d), f.display)))
            .collect();
        if !ranks.is_empty() {
            out.push_str("<div class=\"kanji-numbers\">");
            out.push_str(&ranks.join(" · "));
            out.push_str("</div>");
        }
    }

    /// A tile's top, the part that shows until it's opened, with `onclick`: `term`'s reading,
    /// word and glosses (its glosses: first the one with `words`, what its definitions were
    /// searched for, if they were), darker for a common word; outlined if it's what was `typed`
    /// itself, with its `note` (the form typed) before the glosses; `tabs`: those it shows in,
    /// for a tile without its result, whose result would say. Its tile's div stays open.
    #[allow(clippy::too_many_arguments)]
    fn tile_head(&self, out: &mut String, index: usize, term: &TermGroup, words: &[String], onclick: &str, typed: bool, note: Option<&str>, tabs: Option<&[String]>) {
        let ranks: Vec<i32> = term
            .meta
            .iter()
            .filter(|m| !self.o.frequencies.occurrence_based.contains(&m.dictionary))
            .filter_map(|m| yomitan::frequency(m, Some(&term.reading))?.value)
            .collect();
        let common = ranks.iter().min().is_some_and(|&m| m <= COMMON_RANK);
        let mut glosses: IndexSet<String> = IndexSet::new();
        for entry in term.entries.iter().take(TILE_ENTRIES) {
            glosses.extend(meanings::glosses(&entry.glossary));
        }
        let matching: Option<&String> = match words.split_last() {
            None => None,
            Some((last, before)) => glosses.iter().find(|gloss| {
                let its = meanings::words(gloss);
                before.iter().all(|w| its.contains(w)) && its.iter().any(|w| w.starts_with(last.as_str()))
            }),
        };
        let firsts: Vec<&str> = matching.into_iter().chain(glosses.iter().filter(|g| Some(*g) != matching)).take(2).map(String::as_str).collect();
        let firsts = firsts.join("; ");
        let gloss = match note {
            Some(note) => format!("{note} · {firsts}"),
            None => firsts,
        };
        out.push_str("<div class=\"tile");
        if common {
            out.push_str(" common");
        }
        if typed {
            out.push_str(" typed");
        }
        // The typed word's tile has no result inside, which is below; its id is the tile's of a result that has one
        if !typed {
            let _ = write!(out, "\" id=\"tile{index}");
        }
        if let Some(tabs) = tabs {
            out.push_str("\" data-tabs=\"");
            out.push_str(&escape(&tabs.join(" ")));
        }
        out.push_str("\"><div class=\"tile-head\" onclick=\"");
        out.push_str(onclick);
        out.push_str("\">");
        out.push_str("<div class=\"tile-reading\" lang=\"ja\">");
        if term.reading != term.expression {
            out.push_str(&escape(&term.reading));
        } else {
            out.push_str("&nbsp;");
        }
        out.push_str("</div>");
        out.push_str("<div class=\"tile-word\" lang=\"ja\">");
        out.push_str(&escape(&term.expression));
        out.push_str("</div>");
        out.push_str("<div class=\"tile-gloss\">");
        out.push_str(&escape(&gloss));
        out.push_str("</div></div>");
    }

    /// A kanji of the text (`character`), as a word's kanji card has it ([Page::kanji_of]): what
    /// its kanji dictionaries' `entries` say of it as one ([Page::kanji_combined]), or each on its
    /// own if they're shown so; its parts, your words with it and its strokes; then, from several
    /// dictionaries, what each says on its own ([Page::kanji_dictionary]). Their `tags` and
    /// frequencies once; `tabs`: the tabs it shows in besides All, if the page has tabs.
    /// Folded to its header and meanings unless no word was found and it's the first kanji.
    fn kanji(&self, out: &mut String, character: &str, entries: &[&KanjiEntry], tags: &[Tag], tabs: Option<&str>) {
        let folded = self.open.is_some() || self.result.kanji.first().is_none_or(|k| k.character != character);
        out.push_str(if folded { "<div class=\"entry kanji folded\"" } else { "<div class=\"entry kanji\"" });
        if let Some(tabs) = tabs {
            out.push_str(" data-tabs=\"");
            out.push_str(&escape(tabs));
            out.push('"');
        }
        out.push_str("><div class=\"header\"><span class=\"character\" lang=\"ja\">");
        out.push_str(&escape(character));
        out.push_str("</span>");
        out.push_str(fold_button(folded));
        out.push_str("</div>");
        // Its first meanings, as the word in short has a kanji's
        let meanings = entries.iter().find(|e| !e.meanings.is_empty()).map(|e| e.meanings.iter().take(result_brief::GLOSSES).cloned().collect::<Vec<_>>().join("; "));
        meanings_in_short(out, &meanings.map(|m| vec![Meaning::new(m, None)]).unwrap_or_default());
        out.push_str("<div class=\"tags\">");
        for t in tags {
            tag_label(out, t, None);
        }
        let mut frequencies: Vec<(&String, &Frequency)> = Vec::new();
        for (d, f) in entries.iter().flat_map(|e| &e.frequencies) {
            if !frequencies.iter().any(|(d2, f2)| *d2 == d && *f2 == f) {
                frequencies.push((d, f));
            }
        }
        let list: Vec<ListFrequency> = frequencies
            .into_iter()
            .map(|(d, f)| ListFrequency {
                dictionary: d.clone(),
                frequency: f.clone(),
                in_kana: false,
            })
            .collect();
        self.frequency_tags(out, &list, true);
        out.push_str("</div>");
        // A kanji no dictionary has (only its parts are known) has no dictionary's entry
        let known: Vec<&KanjiEntry> = entries.iter().copied().filter(|e| !e.dictionary.is_empty()).collect();
        let deck = (self.html.deck_words)(character);
        if !known.is_empty() {
            out.push_str("<div class=\"kanji-summary\">");
            if self.kanji_each {
                for kanji in &known {
                    self.kanji_dictionary(out, &kanji_cards::info(kanji), &deck);
                }
            } else {
                self.kanji_combined(out, character, &known, &deck);
            }
            out.push_str("</div>");
        }
        more_words_row(out, character, &known);
        self.kanji_parts_html(out, character);
        self.deck_words_row(out, character, &deck);
        self.strokes_row(out, character);
        if !self.kanji_each && known.len() > 1 {
            out.push_str("<div class=\"kanji-dictionaries\">");
            for kanji in &known {
                out.push_str("<div class=\"kanji-each\">");
                self.kanji_dictionary(out, &kanji_cards::info(kanji), &deck);
                out.push_str("</div>");
            }
            out.push_str("</div>");
        }
        out.push_str("</div>");
    }

    /// "In your deck": your `words` in Anki with `character` (deck_words), the best known first,
    /// each underlined in its marks' colour; a tap looks one up, as a word in a definition. The
    /// first [DECK_WORDS], the rest folded.
    fn deck_words_row(&self, out: &mut String, character: &str, words: &[(String, i32)]) {
        self.kanji_page_row(out, character, !words.is_empty());
        if words.is_empty() {
            return;
        }
        let word = |out: &mut String, word: &str, color: i32| {
            out.push_str("<span class=\"deck-word\" lang=\"ja\" data-query=\"");
            out.push_str(&escape(word));
            out.push_str("\" style=\"border-bottom-color: ");
            out.push_str(&rgb(color));
            out.push_str("\">");
            out.push_str(&escape(word));
            out.push_str("</span> ");
        };
        let _ = write!(out, "<div class=\"kanji-deck\"><span class=\"kanji-label\">In your deck</span> {} ", words.len());
        for (w, c) in words.iter().take(DECK_WORDS) {
            word(out, w, *c);
        }
        if words.len() > DECK_WORDS {
            let _ = write!(out, "<details class=\"used-in-more\"><summary>+{}</summary>", words.len() - DECK_WORDS);
            for (w, c) in &words[DECK_WORDS..] {
                word(out, w, *c);
            }
            out.push_str("</details>");
        }
        out.push_str("</div>");
    }

    /// "Kanji page N3 · Kanken 6 · ● Mature": where the kanji page has `character`, the sections of
    /// its grid by JLPT level ([kanji_levels::section_of]; `in_deck`: whether your words have it)
    /// and by Kanken level ([kanji_levels::kanken_section_of]), and the rule it's
    /// coloured by there (kanji_rule), in its colour. Nothing if it's in none.
    fn kanji_page_row(&self, out: &mut String, character: &str, in_deck: bool) {
        let sections: Vec<String> = [kanji_levels::section_of(character, in_deck), kanji_levels::kanken_section_of(character)].into_iter().flatten().collect();
        let rule = (self.html.kanji_rule)(character);
        if sections.is_empty() && rule.is_none() {
            return;
        }
        out.push_str("<div class=\"kanji-place\"><span class=\"kanji-label\">Kanji page</span> ");
        out.push_str(&escape(&sections.join(" · ")));
        if !sections.is_empty() && rule.is_some() {
            out.push_str(" · ");
        }
        if let Some((name, color)) = &rule {
            let _ = write!(out, "<span style=\"color: {}\">●</span> ", rgb(*color));
            out.push_str(&escape(name));
        }
        out.push_str("</div>");
    }

    /// What `character` is built from ("Parts 亻(人) + 動") and the kanji built with it ("Used in",
    /// the commonest first, the rest folded), each a link to that kanji's card.
    fn kanji_parts_html(&self, out: &mut String, character: &str) {
        let Some(data) = self.kanji_parts else { return };
        let parts = data.parts(character);
        let used_in = data.used_in(character);
        if parts.is_empty() && used_in.is_empty() {
            return;
        }
        out.push_str("<div class=\"kanji-parts\" lang=\"ja\">");
        if !parts.is_empty() {
            out.push_str("<div><span class=\"kanji-label\">Parts</span> ");
            out.push_str(&parts.iter().map(|p| kanji_link(p.kanji.as_deref(), &p.label())).collect::<Vec<_>>().join(" + "));
            out.push_str("</div>");
        }
        if !used_in.is_empty() {
            out.push_str("<div><span class=\"kanji-label\">Used in</span> ");
            out.push_str(&used_in.iter().take(kanji_cards::USED_IN).map(|k| kanji_link(Some(k), k)).collect::<Vec<_>>().join(" "));
            if used_in.len() > kanji_cards::USED_IN {
                let _ = write!(out, " <details class=\"used-in-more\"><summary>+{}</summary>", used_in.len() - kanji_cards::USED_IN);
                out.push_str(&used_in[kanji_cards::USED_IN..].iter().map(|k| kanji_link(Some(k), k)).collect::<Vec<_>>().join(" "));
                out.push_str("</details>");
            }
            out.push_str("</div>");
        }
        out.push_str("</div>");
    }

    /// An open "Strokes 13" row: once it shows it asks Hiroi for `character`'s stroke order and tree
    /// (watchStrokes), which come as [ResultsHtml::kanji_strokes] (setStrokes), and with them a pencil
    /// beside the count where Hiroi can practise writing it; none if they aren't known.
    fn strokes_row(&self, out: &mut String, character: &str) {
        let Some(kanji) = (self.html.kanji_strokes)().and_then(|s| s.get(character)) else { return };
        let character = escape(character);
        let _ = write!(
            out,
            "<div class=\"kanji-strokes\" data-character=\"{character}\"><div class=\"strokes-head\"><span class=\"kanji-label\">Strokes</span> {} <button class=\"strokes-practise\" aria-label=\"Practise writing {character}\" onclick=\"practiseKanji(this, event)\" hidden>{PRACTISE_ICON}</button></div><div class=\"strokes-body\"></div></div>",
            kanji.strokes.len()
        );
    }
}

/// A kanji's `words`, 、 between them, each looked up whole by a tap, those in your `deck`
/// underlined in their marks' colour
fn kanji_words<W: AsRef<str>>(out: &mut String, words: &[W], deck: &[(String, i32)]) {
    let colors: HashMap<&str, i32> = deck.iter().map(|(w, c)| (w.as_str(), *c)).collect();
    for (i, word) in words.iter().enumerate() {
        let word = word.as_ref();
        if i > 0 {
            out.push('、');
        }
        out.push_str("<span class=\"kanji-word");
        if let Some(color) = colors.get(word) {
            let _ = write!(out, " in-deck\" style=\"border-bottom-color: {}", rgb(*color));
        }
        out.push_str("\" data-query=\"");
        out.push_str(&escape(word));
        out.push_str("\">");
        out.push_str(&escape(word));
        out.push_str("</span>");
    }
}

/// "More words": the word dictionaries' words with `character` in them that its kanji dictionaries'
/// `entries` don't list ("Words" if they list none). Finding them takes a while, so the card comes
/// without them: once the row shows, it asks Hiroi for the first (askMoreWords), which come as
/// [ResultsHtml::more_words] (setMoreWords); it goes if there are none.
fn more_words_row(out: &mut String, character: &str, entries: &[&KanjiEntry]) {
    let listed = entries.iter().any(|e| !kanji_cards::info(e).words.is_empty());
    let _ = write!(
        out,
        "<div class=\"kanji-more-words\" lang=\"ja\" data-character=\"{}\"><span class=\"kanji-label\">{}</span> <span class=\"more-words-body\"></span></div>",
        escape(character),
        if listed { "More words" } else { "Words" }
    );
}

/// The kind of word `tables` conjugate as ("ichidan verb", "する verb · な-adjective"), first in a
/// result's tags: tapped, it opens the result's conjugations ([conjugations_panel]), as 語 and 例
/// open theirs (entryPanel). None for a word that doesn't conjugate.
fn kind_tag(out: &mut String, index: usize, tables: &[Conjugations]) {
    if tables.is_empty() {
        return;
    }
    let _ = write!(
        out,
        "<span class=\"tag kind panel-toggle\" role=\"button\" tabindex=\"0\" title=\"Conjugations\" aria-expanded=\"false\" aria-controls=\"conjugations{index}\" onclick=\"entryPanel(this)\"><span class=\"label\">"
    );
    out.push_str(&escape(&tables.iter().map(|t| t.kind.as_str()).collect::<Vec<_>>().join(" · ")));
    out.push_str("</span></span>");
}

/// The dictionaries' part-of-speech tags that say how a word conjugates (JMdict's v1, v5k, vs-i,
/// adj-i…), which [kind_tag] says for them: not "vs" or "adj-na", which say which of a noun's
/// definitions go with する or な
fn conjugation_class(tag: &str) -> bool {
    matches!(tag, "v1" | "v1-s" | "vk" | "vz" | "vs-i" | "vs-s" | "adj-i" | "adj-ix") || tag.starts_with("v5")
}

/// A result's conjugations, hidden until its kind's tag opens them ([kind_tag]): which form was
/// looked up ("Looked up: Past, negative"), then the word's conjugation table
/// ([conjugation_table]), scrolled to that form, in bold. None for a word that doesn't conjugate.
fn conjugations_panel(out: &mut String, index: usize, term: &TermGroup, tables: &[Conjugations]) {
    if tables.is_empty() {
        return;
    }
    let found = conjugation_table::find(tables, term);
    let _ = write!(out, "<div class=\"entry-panel conjugations\" id=\"conjugations{index}\" hidden>");
    if let Some(found) = &found {
        out.push_str("<div class=\"conjugation-found\"><span class=\"kanji-label\">Looked up</span> <span class=\"form-looked-up\">");
        out.push_str(&escape(&found.name));
        out.push_str("</span></div>");
    }
    let bold: Vec<String> = found.into_iter().map(|f| f.text).collect();
    let pairs = conjugation_table::pairs(term, tables);
    out.push_str(&conjugation_table::html_with(tables, &bold, false, &pairs, &conjugation_table::CARD_DEFAULT, true));
    out.push_str("</div>");
}

/// A result's "Words with 勉強", hidden until 語 opens it: then it asks Hiroi for the other words
/// with `term`'s word in them (entryPanel), which come as [ResultsHtml::words_with] (setWordsWith).
/// Only for a word of more than one kana ([WordsWith::searched]).
fn words_with_panel(out: &mut String, index: usize, term: &TermGroup) {
    let _ = write!(out, "<div class=\"entry-panel words-with\" id=\"words{index}\" data-word=\"");
    out.push_str(&escape(&term.expression));
    out.push_str("\" hidden><div class=\"words-with-head\"><span class=\"kanji-label\">Words with</span> <span lang=\"ja\">");
    out.push_str(&escape(&term.expression));
    out.push_str("</span></div><div class=\"words-with-body\">…</div></div>");
}

/// A result's examples, hidden until 例 opens them. Once 例 has been on screen for a moment, the
/// page asks Hiroi for example sentences of `term`'s word and reading (watchExamples), which come
/// as [ResultsHtml::examples] (setExamples); 例 shows only then, and not if there are none.
fn examples_panel(out: &mut String, index: usize, term: &TermGroup) {
    let _ = write!(out, "<div class=\"entry-panel examples\" id=\"examples{index}\" data-word=\"");
    out.push_str(&escape(&term.expression));
    out.push_str("\" data-reading=\"");
    out.push_str(&escape(&term.reading));
    out.push_str("\" hidden></div>");
}

fn tab(out: &mut String, tab: &str, label: &str, count: usize) {
    out.push_str("<button class=\"tab\" role=\"tab\" data-tab=\"");
    out.push_str(&escape(tab));
    out.push_str("\" onclick=\"selectTab(this)\">");
    // A language's as its flag, which takes less room than EN or 国語
    match result_tabs::flag(label) {
        Some(flag) => {
            out.push_str("<span class=\"flag\" role=\"img\" aria-label=\"");
            out.push_str(&flag.language);
            out.push_str("\">");
            out.push_str(&flag.emoji);
            out.push_str("</span>");
        }
        None => out.push_str(&escape(label)),
    }
    let _ = write!(out, " <span class=\"count\">{count}</span></button>");
}

/// The inflections from the dictionary form to the text, as Yomitan shows them (« -て « -いる);
/// tapping one shows what it means under them, as Yomitan describes it.
fn inflections(out: &mut String, index: usize, names: &[String]) {
    let mut boxes = String::new();
    out.push_str("<div class=\"inflections\">");
    out.push_str("« ");
    for (k, name) in names.iter().enumerate() {
        if k > 0 {
            out.push_str(" « ");
        }
        let Some(description) = deinflector::description(name) else {
            out.push_str(&escape(name));
            continue;
        };
        let id = format!("inflection{index}-{k}");
        let _ = write!(boxes, "<div class=\"inflection-info\" id=\"{id}\" hidden><div class=\"inflection-name\">");
        boxes.push_str(&escape(name));
        boxes.push_str("</div><div class=\"inflection-text\">");
        boxes.push_str(&escape(description));
        boxes.push_str("</div></div>");
        let _ = write!(
            out,
            "<span class=\"inflection\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-controls=\"{id}\" onclick=\"inflection(this, '{id}')\">{}</span>",
            escape(name)
        );
    }
    out.push_str("</div>");
    if !boxes.is_empty() {
        out.push_str("<div class=\"inflection-infos\">");
        out.push_str(&boxes);
        out.push_str("</div>");
    }
}

/// `headword` of result `index` with furigana, each of its kanji that has a card (`kanji`, as
/// [Page::card_kanji] has them) a button that opens that card under the tags ([Page::kanji_of])
/// in place of the one open, or closes it.
fn headword_html(out: &mut String, index: usize, headword: &Headword, kanji: &[String]) {
    for segment in furigana::distribute(&headword.expression, &headword.reading) {
        if segment.reading.is_some() {
            out.push_str("<ruby>");
        }
        let mut buf = [0u8; 4];
        for c in segment.text.chars() {
            let character: &str = c.encode_utf8(&mut buf);
            match kanji.iter().position(|k| k == character) {
                None => out.push_str(&escape(character)),
                Some(card) => {
                    let _ = write!(
                        out,
                        "<span class=\"kanji-link\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-controls=\"kanji{index}-{card}\" "
                    );
                    out.push_str("onclick=\"toggleKanji(this, event)\">");
                    out.push_str(&escape(character));
                    out.push_str("</span>");
                }
            }
        }
        if let Some(reading) = &segment.reading {
            out.push_str("<rt>");
            out.push_str(&escape(reading));
            out.push_str("</rt></ruby>");
        }
    }
}

/// A headword as it's told apart from the others: its spelling, or its reading where the spellings are the same.
fn headword_label(term: &TermGroup, index: usize) -> String {
    let headword = &term.headwords[index];
    if term.headwords.iter().filter(|h| h.expression == headword.expression).count() > 1 {
        headword.reading.clone()
    } else {
        headword.expression.clone()
    }
}

/// Readings as a list: one reading's ways of writing it together (そこ.なう・そこ.ねる), then its share of words
fn kanji_readings(list: &[Readings]) -> String {
    list.iter()
        .map(|reading| {
            let mut s = escape(&reading.texts.join("・"));
            if let Some(share) = &reading.share {
                let _ = write!(s, " <span class=\"kanji-share\">{}</span>", escape(share));
            }
            s
        })
        .collect::<Vec<_>>()
        .join("、")
}

/// `label`, a link to `kanji`'s card (a part without a character has none)
fn kanji_link(kanji: Option<&str>, label: &str) -> String {
    match kanji {
        None => escape(label),
        Some(kanji) => format!("<span class=\"link\" data-kanji=\"{}\">{}</span>", escape(kanji), escape(label)),
    }
}

/// Kotlin's `String.format("#%06X", color and 0xFFFFFF)`
fn rgb(color: i32) -> String {
    format!("#{:06X}", color & 0xFFFFFF)
}

/// A tag like Yomitan's: a coloured label, optionally followed by a value (frequency, pitch).
/// Tapping one with `details` shows them as a tag's notes are shown (showTag); with `title` they're its title too, as Yomitan's dictionary tags have them.
fn tag(out: &mut String, kind: &str, label: &str, value_html: Option<&str>, id: Option<&str>, details: Option<&str>, title: bool) {
    out.push_str("<span class=\"tag ");
    out.push_str(kind);
    out.push('"');
    if let Some(id) = id {
        out.push_str(" id=\"");
        out.push_str(id);
        out.push('"');
    }
    if let Some(details) = details {
        let details = escape(details);
        if title {
            out.push_str(" title=\"");
            out.push_str(&details);
            out.push('"');
        }
        out.push_str(" data-details=\"");
        out.push_str(&details);
        out.push_str("\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"");
    }
    out.push_str("><span class=\"label\">");
    out.push_str(&escape(label));
    out.push_str("</span>");
    if let Some(value) = value_html {
        out.push_str("<span class=\"value\">");
        out.push_str(value);
        out.push_str("</span>");
    }
    out.push_str("</span>");
}

/// The Anki tag of a word whose note a mark rule matches: "✓ Mature" in the rule's colour,
/// with the note's memory level as dots (●●●○○○) and "due" when it is; tapped, the rule's
/// search, the note's spelling if it's the other kana and what's known of its memory. The marks
/// know it from the last sync, so it doesn't wait for Anki, and inAnki() leaves it as it is.
/// A word that's only another spelling of a note's word ([WordRule::form_of]) isn't a note of
/// its own: plainer, "● Learning · 解す", the dot in the rule's colour, and Anki saying the word
/// has a note after all (one added since the sync) makes it "✓ in Anki".
fn rule_tag(out: &mut String, index: usize, rule: &WordRule, word: &str) {
    let name = if rule.name.chars().count() <= RULE_NAME_MAX {
        rule.name.clone()
    } else {
        rule.name.chars().take(RULE_NAME_MAX - 1).collect::<String>().trim_end().to_string() + "…"
    };
    let memory = rule.memory.as_ref();
    let mut details = String::from("In Anki");
    if let Some(form_of) = &rule.form_of {
        let _ = write!(details, " as {form_of}");
    }
    details.push_str(", marked ");
    details.push_str(&rule.name);
    if !rule.query.trim().is_empty() {
        details.push_str(": ");
        details.push_str(&rule.query);
    }
    if rule.form_of.is_some() {
        let _ = write!(details, "\n{word} is one of its other spellings");
    }
    if let Some(note) = &rule.note {
        let _ = write!(details, "\nThe note is {note}, in the other kana");
    }
    if let Some(memory) = memory {
        details.push('\n');
        details.push_str(&memory.details());
    }
    let color = rule.color & 0xFFFFFF;
    if let Some(form_of) = &rule.form_of {
        let _ = write!(out, "<span class=\"tag anki-form\" id=\"anki{index}\" data-details=\"");
        out.push_str(&escape(&details));
        out.push_str("\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\"><span class=\"dot\" aria-hidden=\"true\" style=\"color: ");
        let _ = write!(out, "#{color:06X}\">●</span> ");
        out.push_str(&escape(&name));
        out.push_str(" · <span lang=\"ja\">");
        out.push_str(&escape(form_of));
        out.push_str("</span>");
        memory_level(out, memory);
        out.push_str("</span></span>");
        return;
    }
    // Dark text on a light colour, as on the marks' own swatches
    let light = 0.299 * (color >> 16) as f64 + 0.587 * ((color >> 8) & 0xFF) as f64 + 0.114 * (color & 0xFF) as f64 > 160.0;
    let _ = write!(out, "<span class=\"tag anki rule\" id=\"anki{index}\" data-details=\"");
    out.push_str(&escape(&details));
    out.push_str("\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\" style=\"background: ");
    let _ = write!(out, "#{color:06X}");
    if light {
        out.push_str("; color: #000");
    }
    out.push_str("\">✓ ");
    out.push_str(&escape(&name));
    memory_level(out, memory);
    out.push_str("</span></span>");
}

/// The note's memory level as dots (●●●○○○) and "due" when it is, in its Anki tag
fn memory_level(out: &mut String, memory: Option<&NoteMemory>) {
    if let Some(level) = memory.and_then(|m| m.level) {
        let count = note_memory::LEVEL_DAYS.len();
        let _ = write!(
            out,
            "<span class=\"level\" role=\"img\" aria-label=\"level {} of {count}\">{}{}</span>",
            level + 1,
            "●".repeat(level + 1),
            "○".repeat(count.saturating_sub(level + 1))
        );
    }
    if memory.is_some_and(|m| m.due) {
        out.push_str(" · due");
    }
}

/// A tag from a tag bank ([tags]), coloured by its category as Yomitan colours it. Tapping it
/// shows its notes, or its name without any, at the bottom of the page (showTag), as Yomitan's
/// tag notification; with `headwords_html`, the headwords it's for when it's only for some.
fn tag_label(out: &mut String, tag: &Tag, headwords_html: Option<&str>) {
    let notes = tag.notes.join("\n");
    out.push_str("<span class=\"tag label\" data-category=\"");
    out.push_str(&escape(&tag.category));
    out.push('"');
    if !notes.is_empty() {
        out.push_str(" title=\"");
        out.push_str(&escape(&notes));
        out.push('"');
    }
    out.push_str(" data-details=\"");
    out.push_str(&escape(if notes.is_empty() { &tag.name } else { &notes }));
    out.push('"');
    if let Some(headwords) = headwords_html {
        out.push_str(" data-headwords=\"");
        out.push_str(&escape(headwords));
        out.push('"');
    }
    out.push_str(" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">");
    out.push_str(&escape(&tag.name));
    out.push_str("</span></span>");
}

/// What a word's ⚠ says when tapped: its other `forms` in Anki, as the app's text for it does (LookupText.ANKI_OTHER_FORMS)
fn other_forms_details(forms: &[&String]) -> String {
    format!("Already in Anki as another form: {}", forms.iter().map(|f| f.as_str()).collect::<Vec<_>>().join("、"))
}

fn css_string(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Kotlin's `trimIndent()`: the lines' common indent removed, and the first and last line if blank
pub(crate) fn trim_indent(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let indent = lines
        .iter()
        .filter(|l| !l.chars().all(char::is_whitespace))
        .map(|l| l.chars().take_while(|c| c.is_whitespace()).count())
        .min()
        .unwrap_or(0);
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .filter(|(i, l)| !((*i == 0 || *i == last) && l.chars().all(char::is_whitespace)))
        .map(|(_, l)| l.chars().skip(indent).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The ▾ that folds a result to its header (FOLDING), ▸ if it's `folded`
fn fold_button(folded: bool) -> &'static str {
    if folded {
        "<button class=\"fold\" aria-label=\"Entry\" aria-expanded=\"false\"></button>"
    } else {
        "<button class=\"fold\" aria-label=\"Entry\" aria-expanded=\"true\"></button>"
    }
}

/// A result's meanings in short, as the word in short has them ([result_brief::meanings_of]): a
/// line per language, the first glosses of its first entry in it, after the language's flag
/// (none for English). Under its header, also while it's folded.
fn meanings_in_short(out: &mut String, meanings: &[Meaning]) {
    if meanings.is_empty() {
        return;
    }
    out.push_str("<div class=\"meanings-in-short\">");
    for m in meanings {
        out.push_str("<div class=\"meaning-line\">");
        if let Some(label) = m.label(true) {
            out.push_str("<span class=\"meaning-language\">");
            out.push_str(&escape(&label));
            out.push_str("</span> ");
        }
        out.push_str(&escape(&m.text));
        out.push_str("</div>");
    }
    out.push_str("</div>");
}

/// How many of your words with a kanji its card shows before the rest are folded
const DECK_WORDS: usize = 12;

/// How many words a kanji's "More words" shows to begin with, and how many more a tap on its
/// button adds
const MORE_WORDS: usize = 12;
const MORE_WORDS_NEXT: usize = 100;

/// How much of a rule's name its Anki tag shows, so the tags' row stays short
const RULE_NAME_MAX: usize = 12;

/// The lines more than --long-lines a result's definitions need before they're collapsed ([LONG_RESULTS])
const LONG_SLACK: i32 = 10;

/// A swipe across the results to the next word or the one before: at least this far sideways (CSS px), within this long (ms)
const SWIPE_PX: i32 = 60;
const SWIPE_MS: i32 = 500;

/// In Anki (opens its note): ＋'s card with a star, a ✓ in place of its ＋, in [IN_ANKI_COLOR]
/// (green), so it isn't taken for ＋, which adds one
const ANKI_ICON: &str = concat!(
    "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M5 5.5h8M5 5.5A2.5 2.5 0 0 0 2.5 8v11.5A2.5 2.5 0 0 0 5 22h10a2.5 2.5 0 0 0 2.5-2.5V11\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\"/>",
    "<path d=\"M10 9l1.18 2.98 3.19.2-2.47 2.04.8 3.1L10 15.6l-2.7 1.72.8-3.1-2.47-2.04 3.19-.2z\" fill=\"currentColor\"/>",
    "<path d=\"M15.6 5.2l2.3 2.3 4.5-4.9\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>"
);

/// ＋ and an outlined card with a star, in the accent colour: adds it
const ANKI_ADD_ICON: &str = concat!(
    "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M5 5.5h8M5 5.5A2.5 2.5 0 0 0 2.5 8v11.5A2.5 2.5 0 0 0 5 22h10a2.5 2.5 0 0 0 2.5-2.5V11\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\"/>",
    "<path d=\"M10 9l1.18 2.98 3.19.2-2.47 2.04.8 3.1L10 15.6l-2.7 1.72.8-3.1-2.47-2.04 3.19-.2z\" fill=\"currentColor\"/>",
    "<path d=\"M19 1.8v6.4M15.8 5h6.4\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\"/></svg>"
);

/// The rank tag's label: three bars, rising
/// A pencil writing, a kanji's Strokes row's button to practise writing it
const PRACTISE_ICON: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M3 17h3l9-9a2.1 2.1 0 0 0-3-3l-9 9v3zM10.5 6.5l3 3M12 21c2.5 0 3-2 5-2s2 2 4 2\"/></svg>";

const RANK_ICON: &str = "<svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><path d=\"M1 7.5h2.6V11H1zM4.7 4.5h2.6V11H4.7zM8.4 1.5H11V11H8.4z\"/></svg>";

/// Up to which frequency rank a word's tile is marked as common
pub const COMMON_RANK: i32 = 10_000;

/// The entries of a result whose glosses its tile looks through
pub const TILE_ENTRIES: usize = 4;

/// The most tiles of what was searched itself ([Page::typed_tiles]), the last of them the rest's if there are more
pub const MAX_TYPED_TILES: usize = 5;

/// A raw string of the Kotlin's as its `trimIndent().replace("\n", " ")` gives it
fn one_line(source: &str) -> String {
    trim_indent(source).replace('\n', " ")
}


// ---- The page's script and styles, verbatim from the Kotlin's string constants -------------------
// (each the Kotlin's raw string as it's written there, through `trimIndent()` and, where the
// Kotlin does, `replace("\n", " ")`, its templates filled in)

static NESTED_LOOKUP: LazyLock<String> = LazyLock::new(|| one_line(NESTED_LOOKUP_SOURCE));
static MARKS: LazyLock<String> = LazyLock::new(|| one_line(MARKS_SOURCE));
static TABS: LazyLock<String> = LazyLock::new(|| one_line(TABS_SOURCE).replace("${ResultTabs.KANJI}", result_tabs::KANJI));
static COLLAPSIBLE: LazyLock<String> = LazyLock::new(|| one_line(COLLAPSIBLE_SOURCE));
static LONG_RESULTS: LazyLock<String> = LazyLock::new(|| one_line(LONG_RESULTS_SOURCE).replace("$LONG_SLACK", &LONG_SLACK.to_string()));
static FOLDING: LazyLock<String> = LazyLock::new(|| one_line(FOLDING_SOURCE));
static PANELS: LazyLock<String> = LazyLock::new(|| trim_indent(PANELS_SOURCE));
static EXAMPLES: LazyLock<String> = LazyLock::new(|| one_line(EXAMPLES_SOURCE));
static MORE_WORDS_SCRIPT: LazyLock<String> = LazyLock::new(|| one_line(MORE_WORDS_SOURCE));
static STROKES: LazyLock<String> = LazyLock::new(|| one_line(STROKES_SOURCE));
/// The page's styles before the colours are filled in ([ResultsHtml]'s `css()`)
static CSS: LazyLock<String> = LazyLock::new(|| trim_indent(CSS_SOURCE));

/// The page's functions, for Hiroi to change it once it shows. What's tapped goes to Hiroi
/// with hiroi(): a message, as JSON, to the Hiroi object the platform gives the page.
pub static SCRIPT: LazyLock<String> = LazyLock::new(|| {
    let mut s = String::with_capacity(40_000);
    s.push_str("function hiroi(message) { Hiroi.post(JSON.stringify(message)); }");
    // A card button a tap can't use is blocked rather than disabled, so a long press still opens its dialog
    s.push_str("function blockCard(b, blocked) { b.disabled = false; b.classList.toggle('blocked', blocked); b.setAttribute('aria-disabled', blocked); }");
    // A card button as LookupSession.cardKind says: its icon, hidden (Open in Anki instead), or what it says
    s.push_str("var ADD_ICON = ");
    s.push_str(&quote(ANKI_ADD_ICON));
    s.push(';');
    s.push_str("function cardLook(b, label, kind) { b.setAttribute('aria-label', label); b.title = label; b.hidden = kind === '");
    s.push_str(CARD_IN_ANKI);
    s.push_str("'; ");
    s.push_str("b.classList.toggle('icon', kind === '");
    s.push_str(CARD_ADD);
    s.push_str("'); if (kind === '");
    s.push_str(CARD_ADD);
    s.push_str("') b.innerHTML = ADD_ICON; else b.textContent = label; }");
    s.push_str("function setCard(i, label, enabled, kind) { var b = document.getElementById('card' + i); if (b) { cardLook(b, label, kind); blockCard(b, !enabled); } }");
    // A rule's tag stays; another spelling's ("● Learning · 解す") was the sync's, before this note
    s.push_str("function inAnki(i, label) { var t = document.getElementById('anki' + i); if (t && !t.classList.contains('rule')) { t.className = 'tag anki'; t.firstChild.textContent = label; ");
    s.push_str("['data-details', 'role', 'tabindex', 'onclick'].forEach(function (a) { t.removeAttribute(a); }); } ");
    // The word is in Anki itself: no ⚠ for another form of it
    s.push_str("var w = document.getElementById('forms' + i); if (w) w.hidden = true; ");
    s.push_str("var o = document.getElementById('open' + i); if (o) o.style.display = ''; }");
    // Another form of the word is in Anki: its ⚠ shows, and says which when tapped
    s.push_str("function otherForms(i, details) { var w = document.getElementById('forms' + i); if (w) { w.hidden = false; w.dataset.details = details; } }");
    // A result's comment written or changed (empty: taken away)
    s.push_str("function setComment(i, text) { var c = document.getElementById('comment' + i); if (c) { c.textContent = text; c.hidden = !text; } }");
    // Anki was asked (inAnki() marked the words it has): why it couldn't be, if so
    s.push_str("function ankiChecked(error) { if (error && !document.getElementById('ankiError')) { var e = document.createElement('div'); e.id = 'ankiError'; e.className = 'error'; e.textContent = error; document.body.insertBefore(e, document.body.firstChild); } }");
    // A note with the same first field exists: the add button says what it would do, "Open in Anki" how many there are.
    s.push_str("function duplicate(i, label, enabled, open, kind, count) { var b = document.getElementById('card' + i); ");
    s.push_str("if (b) { b.className = 'card duplicate'; cardLook(b, label, kind); blockCard(b, !enabled); } openNotes(i, open, count); }");
    s.push_str("function openNotes(i, open, count) { var o = document.getElementById('open' + i); if (o) { o.style.display = ''; o.setAttribute('aria-label', open); o.title = open; ");
    s.push_str("o.querySelector('.count').textContent = count > 1 ? count : ''; } }");
    // The word's notes have contexts (CardFormat.contextField): a tag after its Anki tag says how many, tapped which; in a row of tags made for it if there's none
    s.push_str("function contextsTag(i, label, details) { var t = document.getElementById('contexts' + i); if (!t) { var o = document.getElementById('open' + i), e = o && o.closest('.entry'); if (!e) return; ");
    s.push_str("t = document.createElement('span'); t.id = 'contexts' + i; t.className = 'tag contexts'; t.setAttribute('role', 'button'); t.tabIndex = 0; t.setAttribute('onclick', 'showTag(this)'); ");
    s.push_str("t.appendChild(document.createElement('span')).className = 'label'; var a = document.getElementById('anki' + i); if (a) a.after(t); else { var tags = e.querySelector(':scope > .tags'); ");
    s.push_str("if (!tags) { tags = document.createElement('div'); tags.className = 'tags'; var d = document.getElementById('definitions' + i); d.parentNode.insertBefore(tags, d); } tags.insertBefore(t, tags.firstChild); } } ");
    s.push_str("t.firstChild.textContent = label; t.dataset.details = details; }");
    // Anki said which notes the cards would duplicate: the buttons waiting for it show, as duplicate() says for those in [dup] (by index: label, enabled, open)
    s.push_str("function cardsChecked(dup) { document.querySelectorAll('.card.checking').forEach(function (b) { var i = +b.dataset.index; ");
    s.push_str("b.classList.remove('checking'); if (dup[i]) duplicate(i, dup[i][0], dup[i][1], dup[i][2], dup[i][3], dup[i][4]); else b.disabled = false; }); }");
    // A result in the page that stays loaded (Page.show), with the dictionaries' styles it doesn't have yet
    s.push_str("var styled = {};");
    s.push_str("function addStyles(sheets) { for (var name in sheets) { if (styled[name]) continue; styled[name] = true; ");
    s.push_str("var s = document.createElement('style'); s.textContent = sheets[name]; document.head.insertBefore(s, document.getElementById('look')); } }");
    s.push_str("function setLook(css) { document.getElementById('look').textContent = css; }");
    s.push_str("function showResults(sheets, html) { addStyles(sheets); document.body.innerHTML = html; window.scrollTo(0, 0); collapsibleSoon(); }");
    // The rest of a page made in parts (Page.rest): styles, the other definitions of the result it ended in, the other results
    s.push_str("function addDefinitions(i, items) { document.getElementById('definitions' + i).insertAdjacentHTML('beforeend', items); collapsibleSoon(); }");
    // An inflection's description: tapping one shows it in place of another's, tapping it again closes it
    s.push_str("function inflection(step, id) { var box = document.getElementById(id); var show = box.hidden; ");
    s.push_str("step.parentNode.querySelectorAll('.inflection').forEach(function (s) { s.setAttribute('aria-expanded', 'false'); }); ");
    s.push_str("box.parentNode.querySelectorAll('.inflection-info').forEach(function (b) { b.hidden = true; }); ");
    s.push_str("box.hidden = !show; step.setAttribute('aria-expanded', show); }");
    s.push_str("function addResults(html) { document.body.insertAdjacentHTML('beforeend', html); collapsibleSoon(); }");
    // A word's spelling chosen: its result shows instead of the other spellings' (spellingChoices), unfolded
    s.push_str("function spell(c) { document.querySelectorAll('.entry[data-spellings=\"' + c.dataset.spellings + '\"]').forEach(function (e) { var chosen = e.dataset.index === c.dataset.index; e.classList.toggle('unchosen', !chosen); if (chosen && e.classList.contains('folded')) toggleFold(e); }); collapsibleSoon(); }");
    // A tag's notes (and the headwords it's for, if only some) at the bottom of the page, as Yomitan's tag notification; another tag's replace them
    s.push_str("function showTag(t) { var n = document.getElementById('tag-notification'); ");
    s.push_str("if (!n) { n = document.createElement('div'); n.id = 'tag-notification'; n.className = 'footer-notification'; n.setAttribute('role', 'status'); ");
    s.push_str("n.innerHTML = '<div class=\"footer-notification-body\"><div class=\"tag-details\"></div><div class=\"tag-details-disambiguation-list\"></div></div>' + ");
    s.push_str("'<button class=\"footer-notification-close\" aria-label=\"Close\" onclick=\"closeTag()\">✕</button>'; document.body.appendChild(n); } ");
    s.push_str("n.querySelector('.tag-details').textContent = t.dataset.details; n.querySelector('.tag-details-disambiguation-list').innerHTML = t.dataset.headwords || ''; }");
    // The rank frequency tag (the average) shows each list's after it, and hides them again (frequencyTags); its − shows while they do
    s.push_str("function moreTags(t) { var open = t.nextElementSibling.hidden; t.nextElementSibling.hidden = !open; t.setAttribute('aria-expanded', open); }");
    // A result's other pronunciations, a line each under its tags (pronunciations)
    s.push_str("function morePronunciations(b) { var open = b.getAttribute('aria-expanded') !== 'true'; b.closest('.pronunciation-group-list').classList.toggle('all', open); b.setAttribute('aria-expanded', open); ");
    s.push_str("var m = b.querySelector('.more'); if (m) m.textContent = open ? '−' : m.dataset.more; }");
    s.push_str("function closeTag() { var n = document.getElementById('tag-notification'); if (n) n.remove(); }");
    // The 🔊 button while its audio loads, when text-to-speech says the word as no source has a
    // recording (a small ⚠ on it), and when that can't either
    s.push_str("function audioState(i, state) { var b = document.getElementById('audio' + i); if (!b) return; b.className = 'audio ' + state; b.title = state === 'speech' ? 'No recording: text-to-speech' : ''; }");
    // On a touch screen the button takes its touches itself: a tap plays, a long press opens the
    // audio menu, and the page doesn't start selecting the words next to it.
    s.push_str("document.addEventListener('touchstart', function (e) { var b = e.target.closest && e.target.closest('.audio'); if (!b) return; ");
    s.push_str("e.preventDefault(); b.timer = setTimeout(function () { b.timer = null; hiroi({type: 'audioMenu', index: +b.dataset.index}); }, 500); }, {passive: false});");
    s.push_str("document.addEventListener('touchend', function (e) { var b = e.target.closest && e.target.closest('.audio'); if (!b) return; ");
    s.push_str("e.preventDefault(); if (b.timer) { clearTimeout(b.timer); b.timer = null; hiroi({type: 'playAudio', index: +b.dataset.index}); } }, {passive: false});");
    // ＋ Anki the same way: a tap adds the card, a long press chooses its sentence first; a finger
    // that moves off it does neither
    // (Open in Anki too, where cards are made: a tap opens the note, a long press the card dialog)
    s.push_str("function cardButton(e) { var b = e.target.closest && e.target.closest('.card[data-index]'); return b && !b.disabled ? b : null; }");
    s.push_str("document.addEventListener('touchstart', function (e) { var b = cardButton(e); if (!b) return; e.preventDefault(); var i = +b.dataset.index; ");
    s.push_str("b.from = [e.touches[0].clientX, e.touches[0].clientY]; b.timer = setTimeout(function () { b.timer = null; hiroi({type: 'editCard', index: i, marks: marks(i)}); }, 500); }, {passive: false});");
    s.push_str("document.addEventListener('touchmove', function (e) { var b = cardButton(e); if (!b || !b.timer) return; ");
    s.push_str("if (Math.abs(e.touches[0].clientX - b.from[0]) > 16 || Math.abs(e.touches[0].clientY - b.from[1]) > 16) { clearTimeout(b.timer); b.timer = null; } });");
    s.push_str("document.addEventListener('touchend', function (e) { var b = cardButton(e); if (!b) return; ");
    s.push_str("e.preventDefault(); if (b.timer) { clearTimeout(b.timer); b.timer = null; b.click(); } }, {passive: false});");
    // A quick sideways swipe goes to the next word (to the left) or the one before: one finger,
    // not over what scrolls sideways (the tabs, when they don't fit), nor selecting text
    s.push_str("function scrollsSideways(n) { for (; n && n.nodeType === 1; n = n.parentNode) if (n.scrollWidth > n.clientWidth && /auto|scroll/.test(getComputedStyle(n).overflowX)) return true; return false; }");
    s.push_str("var swipe = null;");
    s.push_str("document.addEventListener('touchstart', function (e) { var t = e.touches[0]; swipe = e.touches.length === 1 && !scrollsSideways(e.target) ? {x: t.clientX, y: t.clientY, at: e.timeStamp} : null; }, {passive: true});");
    s.push_str("document.addEventListener('touchmove', function (e) { if (e.touches.length > 1) swipe = null; }, {passive: true});");
    s.push_str("document.addEventListener('touchcancel', function () { swipe = null; });");
    s.push_str("document.addEventListener('touchend', function (e) { var s = swipe; swipe = null; if (!s || e.touches.length) return; var t = e.changedTouches[0], dx = t.clientX - s.x, dy = t.clientY - s.y; ");
    s.push_str("if (e.timeStamp - s.at > ");
    s.push_str(&SWIPE_MS.to_string());
    s.push_str(" || Math.abs(dx) < ");
    s.push_str(&SWIPE_PX.to_string());
    s.push_str(" || Math.abs(dx) < 2 * Math.abs(dy) || String(getSelection())) return; hiroi({type: 'swipe', next: dx < 0}); });");
    // A kanji of a headword opens its card in place of the word's other kanji's, or closes it
    // (every place the word has them says so); not the tile it's in
    s.push_str("function toggleKanji(b, e) { e.stopPropagation(); var k = document.getElementById(b.getAttribute('aria-controls')), open = k.hidden; ");
    s.push_str("var folded = b.closest('.entry.folded'); if (open && folded) toggleFold(folded); ");
    s.push_str("k.parentNode.querySelectorAll('.kanji-card').forEach(function (c) { c.hidden = !(open && c === k); ");
    s.push_str("document.querySelectorAll('[aria-controls=\"' + c.id + '\"]').forEach(function (l) { l.setAttribute('aria-expanded', !c.hidden); }); }); }");
    // Kanji [k] of result [i]'s word opened from outside the page (the word in short), as its headword's kanji opens it; it waits for the entry
    s.push_str("function openKanji(i, k) { var id = 'kanji' + i + '-' + k, until = performance.now() + 3000; (function again() { var c = document.getElementById(id), e = c && c.closest('.entry'); ");
    s.push_str("if (!e) { if (performance.now() < until) requestAnimationFrame(again); return; } if (e.hidden) useTab(''); ");
    s.push_str("var b = e.querySelector('.kanji-link[aria-controls=\"' + id + '\"]'); if (b && c.hidden) toggleKanji(b, {stopPropagation: function () {}}); ");
    s.push_str("toTop(c); })(); }");
    // [el]'s top at the top of the results (under the tabs, if they show), kept there each frame until two seconds
    // after the page's view last changed size, until a finger's on the page or another card opens: the sheet pulled
    // up with it gives the page its view only later (0 high until then, 1.4 s on a busy emulator), and a card
    // scrolled to before that ended up above the view; the page above it may still change too
    s.push_str("function toTop(el) { var h = -1, until = 0, end = performance.now() + 10000, touched = false; toTop.el = el; ");
    s.push_str("document.addEventListener('touchstart', function () { touched = true; }, {once: true, passive: true}); ");
    s.push_str("(function again() { if (touched || toTop.el !== el || !el.isConnected) return; var now = performance.now(); ");
    s.push_str("if (window.innerHeight !== h) { h = window.innerHeight; until = now + 2000; } var bar = document.getElementById('tabs'); ");
    s.push_str("var y = Math.max(0, el.getBoundingClientRect().top + window.scrollY - (bar ? bar.offsetHeight + 8 : 0)); ");
    s.push_str("if (h > 0 && Math.abs(window.scrollY - y) > 1) window.scrollTo(0, y); if ((h === 0 || now < until) && now < end) requestAnimationFrame(again); })(); }");
    // A spelling chosen in a tile's result: that spelling's tile opens in its place (spellingChoices)
    s.push_str("function spellTile(c) { var t = c.closest('.tile'); if (t.id === 'tile' + c.dataset.index) return; t.classList.remove('open'); openTile(c.dataset.index); }");
    // A tile opens into its result (and closes when its headword is tapped)
    s.push_str("function openTile(i) { var t = document.getElementById('tile' + i); t.classList.add('open'); collapsibleSoon(); t.scrollIntoView({block: 'nearest'}); }");
    // A tile of what was searched itself takes you to its entry below (the spelling of it shown, in All if its tab hides it),
    // under the tabs, which stay at the top; it waits for an entry the page doesn't have yet (rest())
    s.push_str("function jumpTo(i) { var until = performance.now() + 3000; (function again() { var d = document.getElementById('definitions' + i), e = d && d.closest('.entry'); ");
    s.push_str("if (!e) { if (performance.now() < until) requestAnimationFrame(again); return; } ");
    s.push_str("var g = e.dataset.spellings; if (g !== undefined) e = document.querySelector('.entry[data-spellings=\"' + g + '\"]:not(.unchosen)') || e; ");
    s.push_str("if (e.hidden) useTab(''); var bar = document.getElementById('tabs'); ");
    s.push_str("window.scrollTo(0, e.getBoundingClientRect().top + window.scrollY - (bar ? bar.offsetHeight + 8 : 0)); })(); }");
    s.push_str("document.addEventListener('click', function (e) { var h = e.target.closest && e.target.closest('.tile.open .headword'); ");
    s.push_str("if (h) h.closest('.tile').classList.remove('open'); });");
    // A result found by meaning unfolds into its whole entry, and folds again
    s.push_str("function toggleMore(b) { var m = document.getElementById(b.getAttribute('aria-controls')); m.hidden = !m.hidden; ");
    s.push_str("b.setAttribute('aria-expanded', !m.hidden); collapsibleSoon(); }");
    // Results looked up from a definition (Yomitan's nested popups) go in place of these, which wait on a stack to come back
    s.push_str("var stack = [];");
    s.push_str("function pushResults() { closeTag(); stack.push({html: document.body.innerHTML, y: window.scrollY}); }");
    s.push_str("function popResults() { var s = stack.pop(); if (!s) return; document.body.innerHTML = s.html; collapsibleSoon(); returnTo(s.y); }");
    // The WebView takes a scroll only a few frames after the page changed under it (a scroll at once
    // left the results at their top), so it's done again each frame for a second, until a finger's on the page
    s.push_str("function returnTo(y) { var until = performance.now() + 1000, touched = false; ");
    s.push_str("document.addEventListener('touchstart', function () { touched = true; }, {once: true, passive: true}); ");
    s.push_str("(function again() { if (touched) return; backToTapped(y); if (performance.now() < until) requestAnimationFrame(again); })(); }");
    s.push_str("function clearStack() { stack = []; }");
    // Its tap as an attribute, as the other buttons' are: a handler set as a property is lost when popResults puts back
    // results that had the bar (two lookups deep), which left it doing nothing
    s.push_str("function backBar(label) { var b = document.createElement('div'); b.className = 'back'; b.setAttribute('role', 'button'); ");
    s.push_str("b.textContent = '‹ ' + label; b.setAttribute('onclick', \"hiroi({type: 'back'})\"); document.body.insertBefore(b, document.body.firstChild); }");
    s.push_str(&MARKS);
    s.push_str(&NESTED_LOOKUP);
    s.push_str(&TABS);
    s.push_str(&COLLAPSIBLE);
    s.push_str(&LONG_RESULTS);
    s.push_str(&FOLDING);
    s.push_str(&STROKES);
    s.push_str(&MORE_WORDS_SCRIPT);
    s.push_str(&EXAMPLES);
    s.push_str(&PANELS);
    s
});

/// A tap in a definition or a kanji's meanings looks up the word starting at the character
/// tapped, in the text of the whole definition (without furigana or hidden parts, a line
/// break between blocks); a tap on a link to another word looks that up. Not while text is selected, nor
/// on buttons, images or the inflections, nor on a link out (a dictionary's to Wikipedia), which
/// the app opens in the browser. (The script is made one line: no `//` comments in it.)
///
/// What a dictionary says about a part of a definition in its title (shown when hovered in
/// Yomitan) is shown at the bottom, as a tag's notes, when that part is tapped somewhere other
/// than on a Japanese letter: Jitendex's ◇ △ ✕ in its table of spellings and readings, its
/// ① and ＊ for the senses they're for, its labels. In that table it's shown wherever it's
/// tapped, since the spellings there are the word's own.
///
/// A link tapped (a word of "Words with", a kanji) is marked: "tapped" until another lookup
/// from these results, which coming back to them scrolls to (backToTapped, rather than to
/// where they were scrolled, which a definition's button may have moved since), and
/// "visited" for good, so the words of a list already looked at show.
const NESTED_LOOKUP_SOURCE: &str = r#"
            document.addEventListener('click', function (e) {
              var t = e.target;
              if (!t.closest || !window.getSelection().isCollapsed) return;
              if (t.closest('a[href]')) return;
              if (toggleMark(e)) return;
              var g = t.closest('.glossary, .kanji-summary, .kanji-dictionaries, .kanji-card, .kanji-parts, .kanji-deck, .kanji-more-words, .example-sentence, .verb-pair, .words-with-body');
              if (!g || t.closest('button, summary, img, .inflection, .tag, .kanji-strokes, .words-with-all')) return;
              var kanji = t.closest('[data-kanji]');
              if (kanji) { markTapped(kanji); hiroi({type: 'lookUpKanji', character: kanji.dataset.kanji}); return; }
              var link = t.closest('[data-query]');
              if (link) { markTapped(link); hiroi({type: 'lookUpIn', text: link.dataset.query, offset: 0}); return; }
              var titled = t.closest('[title]') || (/^T[DH]$/.test(t.tagName) && t.querySelector(':scope > [title]'));
              if (titled && !g.contains(titled)) titled = null;
              var r = document.caretRangeFromPoint(e.clientX, e.clientY);
              var node = r && r.startContainer, at = r ? r.startOffset : -1;
              function hit(o) {
                if (o < 0 || o >= node.length) return false;
                var q = document.createRange(); q.setStart(node, o); q.setEnd(node, o + 1);
                var b = q.getBoundingClientRect();
                return e.clientX >= b.left && e.clientX <= b.right && e.clientY >= b.top && e.clientY <= b.bottom;
              }
              if (!node || node.nodeType !== 3 || !g.contains(node)) node = null;
              else if (!hit(at)) { if (hit(at - 1)) at--; else node = null; }
              if (titled && (!node || titled.closest('[data-sc-content="forms"]') || !/[々〆ぁ-ヿ㐀-鿿豈-﫿]/.test(node.nodeValue.charAt(at)))) {
                showTag({dataset: {details: titled.title}}); return;
              }
              if (!node) return;
              var text = '', offset = -1;
              (function walk(n) {
                if (n.nodeType === 3) { if (n === node) offset = text.length + at; text += n.nodeValue; return; }
                if (n.nodeType !== 1 || n.tagName === 'RT' || n.tagName === 'RP') return;
                if (n.tagName === 'BR') { text += '\n'; return; }
                var display = n === g ? 'block' : getComputedStyle(n).display;
                if (display === 'none') return;
                var block = n !== g && !/^(inline|ruby|contents)/.test(display);
                if (block) text += '\n';
                for (var c = n.firstChild; c; c = c.nextSibling) walk(c);
                if (block) text += '\n';
              })(g);
              if (offset >= 0) { markTapped(null); hiroi({type: 'lookUpIn', text: text, offset: offset}); }
            });
            function markTapped(el) {
              document.querySelectorAll('.tapped').forEach(function (m) { m.classList.remove('tapped'); });
              if (el) el.classList.add('tapped', 'visited');
            }
            function backToTapped(y) {
              var m = document.querySelector('.tapped');
              if (m && m.offsetParent !== null) m.scrollIntoView({block: 'center'}); else window.scrollTo(0, y);
            }
        "#;

/// Marking definitions for a card's {marked-glossary} ([io.github.kvth.hiroi.anki.MarkedGlossary]):
/// a tap beside a definition, on its number, marks it, and a tap beside a list item in one
/// (a sense, as Jitendex's ① and ②, whose definition is the whole entry) marks that item;
/// a tap again unmarks it. marks() says what's marked of result i, for its card: each
/// definition by its place in the result (the Full entry's after the result's own), its
/// glossary item, and the list item by its place among the item's list items.
const MARKS_SOURCE: &str = r#"
            function toggleMark(e) {
              var t = e.target, list = t.tagName === 'LI' ? [t] : (t.tagName === 'OL' || t.tagName === 'UL') ? t.children : [];
              if (!t.closest('ol.definitions')) return false;
              for (var i = 0; i < list.length; i++) {
                var li = list[i];
                if (li.tagName !== 'LI' || getComputedStyle(li).display !== 'list-item') continue;
                var r = li.getBoundingClientRect();
                if (e.clientX < r.left && e.clientY >= r.top && e.clientY < r.bottom) { li.classList.toggle('marked'); return true; }
              }
              return false;
            }
            function marks(i) {
              var list = document.getElementById('definitions' + i), out = [];
              if (!list) return out;
              list.parentNode.querySelectorAll('ol.definitions > li').forEach(function (d, n) {
                if (d.classList.contains('marked')) { out.push({definition: n}); return; }
                d.querySelectorAll('.glossary-item').forEach(function (item) {
                  var all = item.querySelectorAll('li');
                  if (item.classList.contains('marked')) { out.push({definition: n, item: +item.dataset.item}); return; }
                  all.forEach(function (li, k) { if (li.classList.contains('marked')) out.push({definition: n, item: +item.dataset.item, li: k}); });
                });
              });
              return out;
            }
        "#;

/// Tabs (`Tabs`): the one chosen shows the results it has, with only its definitions (漢字:
/// the words' kanji instead of their definitions), as the bar's data-selected says. Choosing
/// one is kept for the next results; useTab() chooses it, or All if the page has no such tab
/// (no results in it).
const TABS_SOURCE: &str = r#"
            function applyTab() {
              var bar = document.getElementById('tabs'), tab = bar ? bar.dataset.selected : '';
              document.body.classList.toggle('kanji-tab', tab === '${ResultTabs.KANJI}');
              if (bar) bar.querySelectorAll('.tab').forEach(function (b) { b.setAttribute('aria-selected', b.dataset.tab === tab); });
              document.querySelectorAll('.entry[data-tabs]').forEach(function (e) {
                e.hidden = tab !== '' && e.dataset.tabs.split(' ').indexOf(tab) < 0;
                var tile = e.closest('.tile'); if (tile) tile.hidden = e.hidden;
              });
              document.querySelectorAll('.tile[data-tabs]').forEach(function (t) { t.hidden = tab !== '' && t.dataset.tabs.split(' ').indexOf(tab) < 0; });
              document.querySelectorAll('ol.definitions > li[data-tab]').forEach(function (li) {
                li.hidden = tab !== '' && tab !== '${ResultTabs.KANJI}' && li.dataset.tab !== tab;
              });
              collapsibleSoon();
              if (bar && bar.classList.contains('picked')) hiroi({type: 'tabs', selected: tab, tabs: Array.prototype.map.call(bar.querySelectorAll('.tab'), function (b) {
                return [b.dataset.tab, +b.querySelector('.count').textContent];
              })});
            }
            function useTab(tab) {
              var bar = document.getElementById('tabs');
              if (!bar) { if (window.tabPicker) hiroi({type: 'tabs', selected: '', tabs: []}); return; }
              var b = Array.prototype.find.call(bar.querySelectorAll('.tab'), function (b) { return b.dataset.tab === tab; });
              bar.dataset.selected = b ? tab : '';
              applyTab();
            }
            function selectTab(b) {
              document.getElementById('tabs').dataset.selected = b.dataset.tab;
              applyTab(); window.scrollTo(0, 0); hiroi({type: 'selectTab', tab: b.dataset.tab});
            }
        "#;

/// Collapsible definitions, as Yomitan's ElementOverflowController: one that may be collapsed
/// ("collapse-check") gets its button if it's longer than its first lines would show, measured
/// while it shows (not in another tab, say) and again when the page's width changes. Collapsing
/// one scrolls back to its top if that's out of sight.
const COLLAPSIBLE_SOURCE: &str = r#"
            function checkCollapsible() {
              var shown = [];
              document.querySelectorAll('ol.definitions > li.collapse-check').forEach(function (li) {
                if (li.offsetParent === null) return;
                li.classList.remove('collapsible'); li.classList.add('collapse-test'); shown.push(li);
              });
              var over = shown.map(function (li) { var g = li.querySelector('.glossary'); return g.scrollHeight > g.clientHeight || g.scrollWidth > g.clientWidth; });
              shown.forEach(function (li, i) { li.classList.remove('collapse-test'); li.classList.toggle('collapsible', over[i]); });
              checkLong(false);
            }
            var collapseFrame = 0;
            function collapsibleSoon() {
              if (!collapseFrame) collapseFrame = requestAnimationFrame(function () { collapseFrame = 0; checkCollapsible(); });
            }
            function toggleCollapsed(b) {
              var li = b.parentNode, collapsed = li.classList.toggle('collapsed');
              b.setAttribute('aria-expanded', !collapsed);
              if (collapsed) { var top = li.getBoundingClientRect().top; if (top < 0) window.scrollBy(0, top); }
            }
            window.addEventListener('resize', collapsibleSoon);
            document.addEventListener('DOMContentLoaded', collapsibleSoon);
        "#;

/// Long results: a result whose definitions are longer than the look's --long-lines shows
/// that many lines of them, fading out, and "Show more" for the rest, so the next result is
/// near; only if the rest is more than a few lines, so the button doesn't hide just one.
/// Measured with the definitions as they show (in the chosen tab, say), which are only laid
/// out once near the screen (content-visibility) and estimated until then: so measured
/// again when scrolling stops, for the results that start on the screen or below it, so
/// that nothing above moves. One that was opened stays open.
const LONG_RESULTS_SOURCE: &str = r#"
            function checkLong(scrolling) {
              var lines = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--long-lines')) || 0;
              document.querySelectorAll('.entry').forEach(function (e) {
                var ol = e.querySelector(':scope > ol.definitions:not(.more)');
                if (!lines || !ol || ol.offsetParent === null) { e.classList.remove('long'); return; }
                if (e.classList.contains('open') || scrolling && ol.getBoundingClientRect().top < 0) return;
                var line = 1.45 * parseFloat(getComputedStyle(ol).fontSize);
                e.classList.toggle('long', ol.scrollHeight > (lines + $LONG_SLACK) * line);
              });
            }
            var longTimer = 0;
            window.addEventListener('scroll', function () { clearTimeout(longTimer); longTimer = setTimeout(function () { checkLong(true); }, 150); });
            function toggleLong(b) {
              var e = b.parentNode, top = b.getBoundingClientRect().top, open = e.classList.toggle('open');
              b.setAttribute('aria-expanded', open);
              if (!open) window.scrollBy(0, b.getBoundingClientRect().top - top);
            }
        "#;

/// Folding a result to its header, to get past it to the next: a tap on its header (its ▾,
/// or anywhere but its other buttons, its ⚠ and its word's kanji) hides the rest of it, a tap
/// again shows it. A tap on a folded result's meanings in short, choosing one of its spellings
/// (spell()) and opening a kanji's card in it unfold it too. Not in a tile,
/// whose word closes it. Folding scrolls back to the header if that's out of sight.
const FOLDING_SOURCE: &str = r#"
            function toggleFold(entry) {
              var folded = entry.classList.toggle('folded');
              entry.querySelectorAll(':scope > .header .fold').forEach(function (b) { b.setAttribute('aria-expanded', !folded); });
              if (!folded) { collapsibleSoon(); return; }
              var top = entry.getBoundingClientRect().top; if (top < 0) window.scrollBy(0, top);
            }
            document.addEventListener('click', function (e) {
              var t = e.target;
              if (!t.closest || !window.getSelection().isCollapsed) return;
              var h = t.closest('.entry > .header, .entry.folded > .meanings-in-short');
              if (!h || h.closest('.tile') || t.closest('button:not(.fold), .kanji-link, .other-form')) return;
              toggleFold(h.parentNode);
            });
        "#;

/// A result's panels under its tags: its conjugations (its kind's tag, `kindTag`), "Words with"
/// (語) and examples (例). A tap on one's button opens it and closes the others; a tap again
/// closes it. Opened, the conjugations scroll to the form looked up, and "Words with" asks
/// Hiroi for its words the first time, which setWordsWith() puts in each of that word's panels.
/// A form's name tapped in a table says what it's for, tapped again hides that. A word in "Words
/// with" tapped is looked up (`NESTED_LOOKUP`); "All ›" searches all of a line's words (a
/// wildcard search), shown as a word in a definition is.
const PANELS_SOURCE: &str = r#"
            function entryPanel(b) {
              var entry = b.closest('.entry'), open = b.getAttribute('aria-expanded') !== 'true';
              entry.querySelectorAll(':scope > .tags .panel-toggle, :scope > .entry-tools .panel-toggle').forEach(function (o) {
                o.setAttribute('aria-expanded', 'false');
                var p = document.getElementById(o.getAttribute('aria-controls')); if (p) p.hidden = true;
              });
              if (!open) return;
              var panel = document.getElementById(b.getAttribute('aria-controls'));
              if (!panel) return;
              b.setAttribute('aria-expanded', 'true'); panel.hidden = false;
              if (panel.classList.contains('conjugations')) {
                var f = panel.querySelector('.looked-up');
                if (f) f.scrollIntoView({block: 'nearest'});
              } else if (panel.classList.contains('words-with') && !panel.dataset.asked) {
                panel.dataset.asked = '1'; hiroi({type: 'wordsWith', word: panel.dataset.word});
              } else if (panel.classList.contains('examples')) exampleImagesIn(panel);
            }
            function formInfo(name) {
              var info = name.closest('tr').nextElementSibling, show = info.hidden;
              info.hidden = !show; name.setAttribute('aria-expanded', show ? 'true' : 'false');
            }
            function setWordsWith(word, html) {
              document.querySelectorAll('.words-with').forEach(function (d) {
                if (d.dataset.word !== word) return;
                d.dataset.asked = '1'; d.querySelector('.words-with-body').innerHTML = html;
              });
            }
            document.addEventListener('click', function (e) {
              var all = e.target.closest && e.target.closest('.words-with-all');
              if (all) { markTapped(all); hiroi({type: 'wildcardIn', query: all.dataset.wildcard}); }
            });
        "#;

/// A result's examples (`examplesPanel`): once its 例 has been on screen for a moment, or just
/// below it (scrolled past quickly, or a page typed over, it isn't), the page asks Hiroi for
/// that word's examples, and setExamples() puts them in each of its panels; 例, kept out of
/// sight until then, shows if there are any and goes if not. An example shown in an open panel
/// asks for its picture, once per page (exampleImages: undefined, not asked; null, on its way;
/// '' none), which setExampleImage() puts in each of its thumbnails (null: there's none, so
/// the thumbnail goes); a tap on one shows it whole until tapped again. "More examples"
/// shows the next example and says how many are left. Buttons are watched as pages put them
/// in; those a page brings back (popResults) that have their examples aren't asked again.
const EXAMPLES_SOURCE: &str = r#"
            var exampleWatch = window.IntersectionObserver && new IntersectionObserver(function (entries) {
              entries.forEach(function (e) {
                var b = e.target; clearTimeout(b.exampleTimer);
                if (e.isIntersecting) b.exampleTimer = setTimeout(function () { askExamples(b); }, 300);
              });
            }, {rootMargin: '0px 0px 48px 0px'});
            var exampleImages = {}, examplesFrame = 0;
            function watchExamples() {
              examplesFrame = 0;
              document.querySelectorAll('.examples-tool.pending').forEach(function (b) {
                if (b.watched) return;
                b.watched = true; if (exampleWatch) exampleWatch.observe(b); else askExamples(b);
              });
            }
            new MutationObserver(function () { if (!examplesFrame) examplesFrame = setTimeout(watchExamples, 50); })
              .observe(document.documentElement, {childList: true, subtree: true});
            function askExamples(b) {
              if (exampleWatch) exampleWatch.unobserve(b);
              var d = document.getElementById(b.getAttribute('aria-controls'));
              if (!b.isConnected || !d || d.asked) return;
              document.querySelectorAll('.examples').forEach(function (o) { if (o.dataset.word === d.dataset.word) o.asked = true; });
              hiroi({type: 'examples', word: d.dataset.word, reading: d.dataset.reading});
            }
            function setExamples(word, html) {
              document.querySelectorAll('.examples').forEach(function (d) {
                if (d.dataset.word !== word) return;
                d.asked = true; d.innerHTML = html;
                var b = document.querySelector('[aria-controls="' + d.id + '"]');
                if (b) { b.classList.remove('pending'); b.hidden = !html; if (exampleWatch) exampleWatch.unobserve(b); }
                if (!d.hidden) exampleImagesIn(d);
              });
            }
            function exampleImagesIn(root) {
              root.querySelectorAll('.example-image').forEach(function (i) {
                if (i.closest('.example').hidden) return;
                var src = exampleImages[i.dataset.url];
                if (src === undefined) { exampleImages[i.dataset.url] = null; hiroi({type: 'exampleImage', url: i.dataset.url}); }
                else if (src !== null) showExampleImage(i, src);
              });
            }
            function showExampleImage(i, src) { if (src) i.style.backgroundImage = 'url("' + src + '")'; else i.remove(); }
            function setExampleImage(url, src) {
              exampleImages[url] = src || '';
              document.querySelectorAll('.example-image').forEach(function (i) { if (i.dataset.url === url) showExampleImage(i, src); });
            }
            function viewExampleImage(i) {
              var src = exampleImages[i.dataset.url];
              if (!src) return;
              var v = document.createElement('div'), img = document.createElement('img');
              v.className = 'image-view'; v.setAttribute('role', 'button'); img.src = src; img.alt = '';
              v.appendChild(img); v.setAttribute('onclick', 'this.remove()'); document.body.appendChild(v);
            }
            function toggleCorpus(b) {
              var sides = b.nextElementSibling, show = sides.hidden;
              sides.hidden = !show; b.setAttribute('aria-expanded', show ? 'true' : 'false');
            }
            function switchExampleSide(b) {
              var sides = b.closest('.example-sides');
              sides.querySelectorAll('.example-switch button').forEach(function (o) { o.setAttribute('aria-selected', o === b ? 'true' : 'false'); });
              sides.querySelectorAll('.example-groups').forEach(function (g) { g.hidden = g.dataset.side !== b.dataset.side; });
            }
            function moreGroupExamples(b) {
              var group = b.closest('.example-group'), row = b.closest('.examples');
              b.disabled = true;
              hiroi({type: 'examplePage', word: row.dataset.word, reading: row.dataset.reading, particle: group.dataset.particle,
                before: b.closest('.example-groups').dataset.side === 'before', from: group.querySelectorAll('.example').length});
            }
            function addExamples(word, reading, side, particle, from, html, left) {
              document.querySelectorAll('.examples').forEach(function (d) {
                if (d.dataset.word !== word || d.dataset.reading !== reading) return;
                d.querySelectorAll('.example-groups[data-side="' + side + '"] .example-group').forEach(function (g) {
                  if (g.dataset.particle !== particle || g.querySelectorAll('.example').length !== from) return;
                  var b = g.querySelector('.example-more');
                  if (b) b.insertAdjacentHTML('beforebegin', html); else g.insertAdjacentHTML('beforeend', html);
                  if (!b) return;
                  if (left > 0) { b.textContent = 'More (' + left + ')'; b.disabled = false; } else b.remove();
                });
              });
            }
            function moreExamples(b) {
              var row = b.parentNode, next = row.querySelector('.example[hidden]');
              if (next) { next.hidden = false; exampleImagesIn(next); }
              var left = row.querySelectorAll('.example[hidden]').length;
              if (left) b.textContent = 'More examples (' + left + ')'; else b.remove();
            }
        "#;

/// A kanji's "Strokes" (`strokesRow`): once it shows, it asks Hiroi for them, and setStrokes()
/// puts them in each of that kanji's rows, with its pencil (practise) if Hiroi can practise
/// writing it. Rows are watched as pages put them in, as examples are. Tapping a part of the
/// tree shows its strokes in the drawing (the root: all, drawn again), tapping it again looks it
/// up; tapping the drawing draws the strokes again.
const STROKES_SOURCE: &str = r#"
            function askStrokes(d) {
              if (d.dataset.asked) return;
              d.dataset.asked = '1'; hiroi({type: 'kanjiStrokes', character: d.dataset.character});
            }
            var strokesWatch = window.IntersectionObserver && new IntersectionObserver(function (entries) {
              entries.forEach(function (e) { if (e.isIntersecting) { strokesWatch.unobserve(e.target); askStrokes(e.target); } });
            }, {rootMargin: '0px 0px 48px 0px'});
            var strokesFrame = 0;
            function watchStrokes() {
              strokesFrame = 0;
              document.querySelectorAll('.kanji-strokes:not([data-asked])').forEach(function (d) {
                if (d.watched) return;
                d.watched = true; if (strokesWatch) strokesWatch.observe(d); else askStrokes(d);
              });
            }
            new MutationObserver(function () { if (!strokesFrame) strokesFrame = setTimeout(watchStrokes, 50); })
              .observe(document.documentElement, {childList: true, subtree: true});
            function setStrokes(character, html, practise) {
              document.querySelectorAll('.kanji-strokes').forEach(function (d) {
                if (d.dataset.character !== character) return;
                d.dataset.asked = '1'; d.querySelector('.strokes-body').innerHTML = html;
                var b = d.querySelector('.strokes-practise'); if (b) b.hidden = !practise;
              });
            }
            function practiseKanji(b, e) {
              e.preventDefault(); e.stopPropagation();
              hiroi({type: 'practise', character: b.closest('.kanji-strokes').dataset.character});
            }
            function drawStrokes(body) {
              var svg = body.querySelector('.stroke-order');
              body.querySelectorAll('.tree-node.chosen').forEach(function (n) { n.classList.remove('chosen'); });
              svg.classList.remove('chosen', 'play'); svg.getBoundingClientRect(); svg.classList.add('play');
            }
            document.addEventListener('click', function (e) {
              var body = e.target.closest && e.target.closest('.strokes-body'); if (!body) return;
              var node = e.target.closest('.tree-node');
              if (!node) { if (e.target.closest('.stroke-order')) drawStrokes(body); return; }
              if (node.dataset.root !== undefined) { drawStrokes(body); return; }
              if (node.classList.contains('chosen')) { if (node.dataset.kanji) hiroi({type: 'lookUpKanji', character: node.dataset.kanji}); return; }
              body.querySelectorAll('.tree-node.chosen').forEach(function (n) { n.classList.remove('chosen'); });
              node.classList.add('chosen');
              var on = node.dataset.strokes.split(' '), svg = body.querySelector('.stroke-order');
              svg.classList.add('chosen');
              svg.querySelectorAll('.stroke').forEach(function (p, i) { p.classList.toggle('on', on.indexOf(String(i + 1)) >= 0); });
            });
        "#;

/// A kanji's "More words" ([more_words_row]): once it shows, it asks Hiroi for the first, without
/// those its kanji dictionaries' entries list (`listed`, the words above it), and setMoreWords()
/// puts them in each of that kanji's rows that has as many as were asked from; its button asks for
/// the next. Rows are watched as pages put them in, as the strokes are; what was asked isn't in the
/// page's HTML, so results left before the answer came ask again when they're back (popResults).
const MORE_WORDS_SOURCE: &str = r#"
            function askMoreWords(d, from) {
              var listed = Array.from(d.parentNode.querySelectorAll('.kanji-words .kanji-word'), function (w) { return w.dataset.query; });
              hiroi({type: 'moreWords', character: d.dataset.character, listed: listed, from: from});
            }
            var moreWordsWatch = window.IntersectionObserver && new IntersectionObserver(function (entries) {
              entries.forEach(function (e) { if (e.isIntersecting) { moreWordsWatch.unobserve(e.target); askMoreWords(e.target, 0); } });
            }, {rootMargin: '0px 0px 48px 0px'});
            var moreWordsFrame = 0;
            function watchMoreWords() {
              moreWordsFrame = 0;
              document.querySelectorAll('.kanji-more-words').forEach(function (d) {
                if (d.watched || d.querySelector('.more-words-body').firstChild) return;
                d.watched = true; if (moreWordsWatch) moreWordsWatch.observe(d); else askMoreWords(d, 0);
              });
            }
            new MutationObserver(function () { if (!moreWordsFrame) moreWordsFrame = setTimeout(watchMoreWords, 50); })
              .observe(document.documentElement, {childList: true, subtree: true});
            function setMoreWords(character, from, html) {
              document.querySelectorAll('.kanji-more-words').forEach(function (d) {
                if (d.dataset.character !== character) return;
                var body = d.querySelector('.more-words-body'), b = body.querySelector('.more-words-next');
                if (from ? !b || b.dataset.from !== String(from) : body.firstChild) return;
                if (b) { b.previousSibling.remove(); b.remove(); }
                if (!from && !html) { d.remove(); return; }
                body.insertAdjacentHTML('beforeend', html);
              });
            }
            document.addEventListener('click', function (e) {
              var b = e.target.closest && e.target.closest('.more-words-next'); if (!b || b.asked) return;
              b.asked = true; askMoreWords(b.closest('.kanji-more-words'), Number(b.dataset.from));
            });
        "#;

const CSS_SOURCE: &str = r#"
        body { margin: 0; color: ${colors.text}; background: transparent; font-family: sans-serif; font-size: 1rem; line-height: 1.45; }
        /* Chrome trims the blank half of 。」 at a line's end but still counts it as overflow, so the page could scroll sideways a bit */
        body { text-spacing-trim: space-all; }
        .error { color: ${colors.secondary}; font-size: 0.85em; margin-bottom: 8px; }
        /* Between the results a tab shows: hidden ones in between don't count */
        .entry:not([hidden]):not(.unchosen) ~ .entry:not([hidden]):not(.unchosen) { margin-top: 14px; padding-top: 12px; border-top: 1px solid ${colors.secondary}40; }
        .tabs.picked { display: none; }
        .tabs { position: sticky; top: 0; z-index: 1; display: flex; gap: 4px; overflow-x: auto; margin: 0 0 8px; padding: 4px 0; background: ${colors.background}; }
        .tab { flex: none; padding: 3px 10px; border: none; border-radius: 14px; background: none; color: ${colors.secondary}; font: inherit; font-size: 0.9em; }
        .tab[aria-selected="true"] { background: ${colors.accent}1f; color: ${colors.accent}; font-weight: bold; }
        .tab .flag { font-size: 1.15em; line-height: 1; }
        .tab .count { font-size: 0.8em; font-weight: normal; opacity: 0.75; }
        /* 漢字: each word with its kanji, open, instead of its definitions */
        .kanji-tab ol.definitions, .kanji-tab .inflections, .kanji-tab .inflection-infos, .kanji-tab .conjugations, .kanji-tab .words-with, .kanji-tab .tag.kind, .kanji-tab .words-tool { display: none; }
        .kanji-tab .kanji-card[hidden] { display: flex; }
        /* Long results (LONG_RESULTS): the first lines of the definitions, fading out, and a button for the rest */
        .entry > .long-toggle { display: none; }
        .entry.long > .long-toggle { display: block; width: 100%; margin-top: 2px; padding: 6px 4px; border: none; border-top: 1px dashed ${colors.secondary}60;
            background: none; color: ${colors.accent}; font: inherit; font-size: 0.9em; text-align: center; }
        .entry.long > .long-toggle::after { content: "Show more ▾"; }
        .entry.long.open > .long-toggle::after { content: "Show less ▴"; }
        .entry.long:not(.open) > ol.definitions:not(.more) { max-height: calc(var(--long-lines) * 1.45em); overflow: hidden;
            -webkit-mask-image: linear-gradient(to bottom, black calc(100% - 4em), transparent);
            mask-image: linear-gradient(to bottom, black calc(100% - 4em), transparent); }
        .section { margin: 18px 0 8px; padding-bottom: 3px; border-bottom: 2px solid ${colors.accent}80; color: ${colors.accent}; font-size: 0.85em; font-weight: bold; }
        .section:first-child { margin-top: 0; }
        .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(8.5em, 1fr)); gap: 4px; }
        .tile-head { padding: 6px 4px; border-radius: 6px; background: ${colors.accent}14; text-align: center; overflow: hidden; }
        .tile.common .tile-head { background: ${colors.accent}33; }
        .tile.typed .tile-head { box-shadow: inset 0 0 0 1.5px ${colors.accent}; }
        .tile.typed.more { display: flex; }
        .tile.typed.more .tile-head { flex: 1; display: flex; align-items: center; justify-content: center; background: transparent; color: ${colors.accent}; font-size: 0.85em; }
        .tile-reading { color: ${colors.secondary}; font-size: 0.75em; line-height: 1.3; }
        .tile-word { font-size: 1.45em; line-height: 1.25; overflow-wrap: anywhere; }
        .tile-gloss { font-size: 0.8em; line-height: 1.3; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
        .tile-full { display: none; }
        .tile.open { grid-column: 1 / -1; padding: 8px 0 12px; border-bottom: 1px solid ${colors.secondary}40; }
        .tile.open .tile-head { display: none; }
        .tile.open .tile-full { display: block; }
        .more-toggle { display: block; margin: 10px 0 0; padding: 4px 0; border: none; background: none; color: ${colors.accent}; font: inherit; font-size: 0.9em; text-align: left; }
        .more-toggle::after { content: " ▾"; }
        .more-toggle[aria-expanded="true"]::after { content: " ▴"; }
        ol.definitions.more { padding-top: 8px; border-top: 1px dashed ${colors.secondary}60; }
        .kanji-card[hidden] { display: none; }
        .kanji-link { cursor: pointer; text-decoration: underline dotted ${colors.accent}80; text-decoration-thickness: 1px; text-underline-offset: 0.15em; }
        .kanji-link[aria-expanded="true"] { color: ${colors.accent}; text-decoration-style: solid; }
        .kanji-card { display: flex; gap: 10px; margin-top: 6px; padding: 6px 8px; border-radius: 6px; background: ${colors.secondary}14; }
        .kanji-character { font-size: 2.2em; line-height: 1.1; }
        .kanji-dictionary { font-size: 0.9em; }
        .kanji-dictionary + .kanji-readings, .kanji-numbers + .kanji-dictionary { margin-top: 2px; }
        .kanji-readings, .kanji-numbers, .kanji-words, .kanji-more-words { color: ${colors.secondary}; font-size: 0.8em; }
        .kanji-word { cursor: pointer; white-space: nowrap; border-bottom: 1px dotted; }
        .in-deck { cursor: pointer; border-bottom: 2px solid; }
        .more-words-body:empty::before { content: "…"; }
        .more-words-next { padding: 2px 8px; margin: -2px 0; border: none; background: none; color: ${colors.accent}; font: inherit; cursor: pointer; }
        .kanji-share { font-size: 0.9em; opacity: 0.8; }
        .kanji-label { font-weight: bold; }
        .kanji-parts { margin-top: 4px; font-size: 0.9em; line-height: 1.7; }
        .kanji-place { margin-top: 4px; font-size: 0.9em; }
        .kanji-deck { margin-top: 4px; font-size: 0.9em; line-height: 1.9; }
        .kanji-deck .deck-word { border-bottom: 2px solid; cursor: pointer; margin-right: 2px; }
        .kanji-parts .kanji-label { color: ${colors.secondary}; font-size: 0.85em; margin-right: 4px; }
        .kanji-parts .link { font-size: 1.2em; text-decoration: none; }
        .used-in-more { display: inline; }
        .used-in-more > summary { display: inline; color: ${colors.accent}; cursor: pointer; }
        .used-in-more[open] > summary { display: none; }
        .kanji-strokes { margin-top: 2px; font-size: 0.9em; }
        .strokes-practise { margin-left: 6px; padding: 2px 12px; border: 1px solid ${colors.accent}80; border-radius: 14px; background: none; color: ${colors.accent}; line-height: 0; vertical-align: middle; }
        .strokes-practise svg { width: 1.3em; height: 1.3em; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
        .strokes-practise[hidden] { display: none; }
        .strokes-head .kanji-label { color: ${colors.secondary}; font-size: 0.85em; margin-right: 4px; }
        .strokes-body { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px 16px; margin-top: 4px; }
        .strokes-body:empty::before { content: "…"; color: ${colors.secondary}; }
        .stroke-order { flex: none; width: 8em; height: 8em; border-radius: 6px; background: ${colors.secondary}14; cursor: pointer; }
        .stroke-order .stroke { stroke-dasharray: 1 1; }
        .stroke-order.play .stroke { animation: stroke-draw ${KanjiDrawings.STROKE_SECONDS * 0.9}s linear both; }
        /* The numbers fade in rather than showing at once: WebView left some of them hidden after a step-start animation */
        .stroke-order.play text { animation: stroke-number ${KanjiDrawings.STROKE_SECONDS * 0.4}s linear both; }
        .stroke-order.chosen .stroke, .stroke-order.chosen text { animation: none; }
        .stroke-order.chosen .stroke { stroke-opacity: 0.3; }
        .stroke-order.chosen .stroke.on { stroke: ${colors.accent}; stroke-opacity: 1; }
        @keyframes stroke-draw { from { stroke-dashoffset: 1; opacity: 0; } 1% { opacity: 1; } to { stroke-dashoffset: 0; opacity: 1; } }
        @keyframes stroke-number { from { opacity: 0; } to { opacity: 1; } }
        .kanji-tree .tree-node { cursor: pointer; }
        .kanji-tree circle { fill: ${colors.accent}; fill-opacity: 0.12; stroke: ${colors.accent}; stroke-opacity: 0.5; }
        .kanji-tree .tree-node.chosen circle { fill-opacity: 1; stroke-opacity: 1; }
        .kanji-tree .tree-node.chosen text { fill: ${colors.background.takeIf { it != "transparent" } ?: "white"}; }
        .kanji-tree .tree-node.chosen .tree-strokes { stroke: ${colors.background.takeIf { it != "transparent" } ?: "white"}; }
        .strokes-hint { flex-basis: 100%; color: ${colors.secondary}; font-size: 0.8em; }
        /* A result's panels (PANELS): its kind's tag and 語, 例 on the tags' right open them under the tags */
        .entry-tools { float: right; display: flex; gap: 4px; margin: 4px 0 0 8px; }
        .entry-tools:has(> :not([hidden])) + .tags { min-height: 1.9em; }
        .entry-tool { width: 2.1em; height: 1.9em; padding: 0; border: 1px solid ${colors.secondary}80; border-radius: 8px; background: none; color: ${colors.secondary}; font: inherit; font-size: 0.9em; line-height: 1; }
        .entry-tool.pending { visibility: hidden; }
        .entry-tool[hidden] { display: none; }
        .entry-tool[aria-expanded="true"] { border-color: ${colors.accent}; background: ${colors.accent}22; color: ${colors.accent}; }
        .tag.kind { border: 1px solid ${colors.accent}; cursor: pointer; }
        .tag.kind .label { background: none; color: ${colors.accent}; font-weight: normal; }
        .tag.kind .label::after { content: " ▸"; }
        .tag.kind[aria-expanded="true"] .label { background: ${colors.accent}22; }
        .tag.kind[aria-expanded="true"] .label::after { content: " ▾"; }
        .entry-panel { margin-top: 8px; padding: 4px 0 4px 8px; border-left: 3px solid ${colors.accent}; font-size: 0.9em; }
        .entry-panel[hidden] { display: none; }
        .entry-panel .kanji-label { color: ${colors.secondary}; font-size: 0.85em; }
        .entry-panel.examples > .example:first-child { margin-top: 0; }
        .conjugation-table { margin-top: 4px; border-collapse: collapse; }
        .conjugation-table th, .conjugation-table td { padding: 3px 12px 3px 0; vertical-align: top; text-align: left; }
        /* The names wrap (Causative-passive at its hyphen) rather than the forms */
        .conjugation-table th { max-width: 6.5em; color: ${colors.secondary}; font-size: 0.85em; font-weight: normal; word-break: keep-all; }
        .conjugation-table tr + tr > * { border-top: 1px solid ${colors.secondary}26; }
        .conjugation-table .polite { color: ${colors.secondary}; }
        .conjugation-table .looked-up { color: ${colors.accent}; }
        .conjugation-kind { margin-top: 6px; color: ${colors.secondary}; font-size: 0.85em; }
        .conjugations .form-looked-up { color: ${colors.accent}; }
        .conjugation-table .form-name { text-decoration: underline dotted; text-underline-offset: 3px; cursor: pointer; }
        .conjugation-table .form-name[aria-expanded="true"] { color: ${colors.accent}; text-decoration-style: solid; }
        .conjugation-table tr.form-info > td { padding: 0 0 6px; border-top: none; color: ${colors.secondary}; font-size: 0.9em; }
        .conjugation-table tr.form-info + tr > * { border-top: 1px solid ${colors.secondary}26; }
        .verb-pair { margin-top: 4px; color: ${colors.secondary}; font-size: 0.9em; }
        .words-with-body { color: ${colors.secondary}; }
        .words-with-line { margin-top: 4px; }
        .words-with-line .kanji-label { color: ${colors.accent}; font-size: 0.85em; font-weight: bold; margin-right: 4px; }
        .word-with { color: ${colors.text}; font-size: 1.1em; cursor: pointer; margin-right: 6px; white-space: nowrap; }
        .words-with-all { color: ${colors.accent}; cursor: pointer; white-space: nowrap; }
        /* Words of a list looked up already, and the one looked up last, which going back returns to */
        .word-with.visited { color: ${colors.secondary}; }
        .word-with.tapped, .words-with-all.tapped { color: ${colors.accent}; text-decoration: underline; text-underline-offset: 3px; }
        .conjugations .guessed { color: ${colors.secondary}; font-size: 0.85em; font-style: italic; }
        .verb-pair .pair-word { color: ${colors.accent}; font-size: 1.1em; cursor: pointer; }
        .conjugation-more { margin-top: 6px; }
        .conjugation-more > summary, .conjugation-more .form-group > summary { cursor: pointer; list-style: none; color: ${colors.secondary}; font-size: 0.85em; }
        .conjugation-more > summary::after, .conjugation-more .form-group > summary::after { content: " ▸"; color: ${colors.accent}; }
        .conjugation-more[open] > summary::after, .conjugation-more .form-group[open] > summary::after { content: " ▾"; }
        .conjugation-more .form-group { margin: 2px 0 0 10px; }
        .conjugation-more .form-group > summary { padding: 4px 0; color: ${colors.accent}; }
        .conjugation-more .form-group[open] { padding-bottom: 4px; }
        .conjugation-more .form-count { padding: 0 5px; border-radius: 8px; background: ${colors.secondary}1F; color: ${colors.secondary}; font-size: 0.85em; }
        .conjugation-more .form-endings { margin-left: 4px; color: ${colors.secondary}; }
        .example { display: flow-root; margin-top: 4px; padding: 5px 8px; border-radius: 6px; background: ${colors.secondary}14; }
        .example[hidden] { display: none; }
        .example-sentence { font-size: 1.1em; line-height: 1.6; }
        .example-sentence rt { color: ${colors.secondary}; font-size: 0.55em; }
        .example-translation { color: ${colors.secondary}; }
        .example-credit { color: ${colors.secondary}; font-size: 0.75em; opacity: 0.8; }
        .example-audio { padding: 0 4px; border: none; background: none; font-size: 0.9em; vertical-align: middle; }
        .example-image { float: right; width: 30%; max-width: 128px; aspect-ratio: 16 / 9; margin: 3px 0 4px 8px; border-radius: 4px; background: ${colors.secondary}26 center / cover no-repeat; cursor: zoom-in; }
        .example-more { margin-top: 2px; padding: 2px 0; border: none; background: none; color: ${colors.accent}; font: inherit; font-size: 0.85em; }
        .example-open::after { content: " ▸"; }
        .example-open[aria-expanded="true"]::after { content: " ▾"; }
        .example-groups { margin-left: 2px; }
        .example-switch { display: flex; gap: 6px; margin: 6px 0 2px; }
        .example-switch button { padding: 2px 10px; border: 1px solid ${colors.secondary}80; border-radius: 12px; background: none; color: ${colors.text}; font: inherit; font-size: 0.8em; }
        .example-switch button[aria-selected="true"] { border-color: ${colors.accent}; background: ${colors.accent}22; }
        .example-group { margin-top: 6px; }
        .example-group-label { color: ${colors.accent}; font-size: 0.85em; font-weight: bold; }
        .example-share { color: ${colors.secondary}; font-weight: normal; }
        .image-view { position: fixed; inset: 0; z-index: 30; display: flex; align-items: center; justify-content: center; background: #000000D9; cursor: zoom-out; }
        .image-view img { max-width: 100%; max-height: 100%; object-fit: contain; }
        /* The buttons go under the word, kept together on the right, when they don't fit beside it */
        .header { display: flex; flex-wrap: wrap; align-items: flex-end; column-gap: 8px; }
        .headword { flex: 1 1 auto; font-size: 2em; line-height: 1.25; }
        .headword .word { display: inline-block; }
        .actions { display: flex; align-items: flex-end; gap: 8px; margin-left: auto; }
        .headword .separator { color: ${colors.secondary}; }
        /* Folded (FOLDING): just the header, the spellings above it, and under it the meanings in short with the frequencies (the average) on their right, or under them once tapped open */
        body:not(.kanji-tab) .entry.folded > :not(.header):not(.spellings):not(.meanings-in-short):not(.tags) { display: none; }
        body:not(.kanji-tab) .entry.folded > .tags > :not(.frequency):not(.more-tags) { display: none; }
        body:not(.kanji-tab) .entry.folded > .tags:not(:has(> .frequency)) { display: none; }
        body:not(.kanji-tab) .entry.folded:not(.unchosen):not([hidden]) { display: grid; grid-template-columns: minmax(0, 1fr) fit-content(50%); column-gap: 8px; align-items: start; }
        body:not(.kanji-tab) .entry.folded > * { grid-column: 1 / -1; }
        body:not(.kanji-tab) .entry.folded > .meanings-in-short:not(:has(~ .tags [aria-expanded="true"])) { grid-column: 1; }
        body:not(.kanji-tab) .entry.folded > .tags:not(:has([aria-expanded="true"])) { grid-column: 2; justify-content: flex-end; margin-top: 2px; }
        .entry.folded > .meanings-in-short { cursor: pointer; }
        .meanings-in-short { margin-top: 2px; line-height: 1.35; }
        .meaning-line { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .meaning-language { margin-right: 2px; }
        .entry:not(.folded) > .meanings-in-short { color: ${colors.secondary}; }
        .kanji-tab .meanings-in-short { display: none; }
        .fold { flex: none; margin-bottom: 4px; padding: 2px 6px; border: none; background: none; color: ${colors.secondary}; font: inherit; font-size: 1.2em; line-height: 1; }
        .fold::after { content: "▾"; }
        .entry.folded .fold::after { content: "▸"; }
        .header > .fold { margin-left: auto; }
        .tile .fold { display: none; }
        .tag.only .label { background: none; color: ${colors.text}; border: 1px solid ${colors.secondary}80; border-radius: 4px; font-weight: normal; }
        .entry.unchosen { display: none; }
        .spellings { display: flex; flex-wrap: wrap; gap: 6px; margin: 2px 0 6px; }
        .spelling { font-size: 1rem; padding: 1px 8px; border: 1px solid ${colors.secondary}80; border-radius: 12px; color: ${colors.text}; cursor: pointer; }
        .spelling.chosen { border-color: ${colors.accent}; background: ${colors.accent}22; }
        .headword rt, .glossary rt { color: ${colors.secondary}; }
        .card { flex: none; margin: 0 1px 4px 0; padding: 4px 10px; border: 1px solid ${colors.accent}; border-radius: 6px;
            background: none; color: ${colors.accent}; font: inherit; font-size: 0.9em; }
        .card:disabled, .card.blocked { opacity: 0.6; }
        .card[hidden] { display: none; }
        .card.icon { display: inline-flex; align-items: center; gap: 1px; padding: 2px 4px; border: none; line-height: 1; }
        .card.icon svg { width: 1.6em; height: 1.6em; }
        .card.icon .count { font-size: 0.8em; }
        .card.icon.open { color: #2E9D4F; }
        .other-form { flex: none; margin-bottom: 4px; padding: 2px 2px; color: #E09B00; font-size: 1.2em; line-height: 1; cursor: pointer; }
        .other-form[hidden] { display: none; }
        .audio { flex: none; margin-bottom: 4px; padding: 2px 6px; border: none; background: none; font-size: 1.3em; line-height: 1;
            -webkit-user-select: none; user-select: none; -webkit-touch-callout: none; }
        .comment-edit { flex: none; margin-bottom: 4px; padding: 2px 6px; border: none; background: none; color: ${colors.accent}; font-size: 1.2em; line-height: 1; }
        .comment { margin: 4px 0 2px; padding: 4px 8px; border-left: 3px solid ${colors.accent}; border-radius: 2px; background: ${colors.accent}14;
            white-space: pre-wrap; overflow-wrap: anywhere; font-size: 0.9em; cursor: pointer; }
        .comment[hidden] { display: none; }
        .audio.loading { opacity: 0.4; }
        .audio.none { opacity: 0.4; filter: grayscale(1); }
        .audio.speech::after { content: '⚠\FE0E'; margin-left: -0.3em; color: #E09B00; font-size: 0.6em; vertical-align: super; }
        .card.duplicate { border-style: dashed; }
        .card.checking { visibility: hidden; }
        .inflections { color: ${colors.secondary}; font-size: 0.85em; font-style: italic; }
        .inflection { padding: 2px 0; text-decoration: underline dotted; text-underline-offset: 3px; }
        .inflection[aria-expanded="true"] { color: ${colors.accent}; text-decoration-style: solid; }
        .inflection-info { margin-top: 4px; padding: 6px 8px; border-radius: 6px; background: ${colors.secondary}14; font-size: 0.85em; }
        .inflection-name { font-weight: bold; }
        .inflection-text { white-space: pre-line; }
        .tags, .definition-tags { display: flex; flex-wrap: wrap; gap: 4px; margin-top: 4px; }
        .tags { align-items: center; }
        .tag { display: inline-flex; border-radius: 4px; overflow: hidden; font-size: 0.75em; line-height: 1.7; white-space: nowrap; }
        .tag > span { padding: 0 6px; }
        .tag .label { background: #8a8a91; color: white; font-weight: bold; }
        .tag .level { margin-left: 0.35em; font-size: 0.8em; letter-spacing: -0.05em; }
        .tag .value { background: ${colors.secondary}26; color: ${colors.text}; }
        .tag .more { background: ${colors.secondary}14; color: ${colors.secondary}; }
        .tag.average[aria-expanded="false"] .more { display: none; }
        .tag.average .label { display: inline-flex; align-items: center; }
        .tag.average .kana-rank { opacity: 0.75; }
        .tag.average .label svg { width: 1.1em; height: 1.1em; fill: currentColor; }
        .more-tags { display: contents; }
        .more-tags[hidden] { display: none; }
        .tag.dictionary .label { background: #9057ad; }
        .tag.frequency .label { background: #489148; }
        .tag.pitch .label { background: #6640be; }
        /* Tag-bank tags by their category, in Yomitan's colours */
        .tag[data-category="name"] .label { background: #992a67; }
        .tag[data-category="expression"] .label { background: #b07f39; }
        .tag[data-category="popular"] .label { background: #025caa; }
        .tag[data-category="frequent"] .label { background: #4490a7; }
        .tag[data-category="archaism"] .label { background: #b04340; }
        .tag[data-category="dictionary"] .label { background: #9057ad; }
        .tag[data-category="frequency"] .label { background: #489148; }
        .tag[data-category="partOfSpeech"] .label { background: #565656; }
        .tag[data-category="pronunciation-dictionary"] .label { background: #6640be; }
        .tag[data-details] { cursor: pointer; }
        .footer-notification { position: fixed; left: 8px; right: 8px; bottom: 8px; z-index: 2; display: flex; align-items: flex-start;
            max-height: calc(1em + 4 * 1.45em); overflow: auto; border: 1px solid ${colors.secondary}40; border-radius: 6px;
            background: ${colors.background.takeIf { it != "transparent" } ?: "white"}; box-shadow: 0 2px 4px #0000004d; font-size: 0.9em; }
        .footer-notification-body { flex: 1 1 auto; padding: 0.5em 0.75em; white-space: pre-line; }
        .footer-notification-close { position: sticky; top: 0; flex: none; padding: 0.5em 0.75em; border: none; background: none; color: inherit; font: inherit; }
        .tag-details-disambiguation:not(:last-child)::after { content: ", "; }
        .pronunciation-group-list, .pronunciation-list { margin: 0; padding: 0; list-style: none; }
        .pronunciation-group-list { margin-top: 4px; }
        /* In the tags' row only the first pronunciation, until "+N" shows them all on lines of their own under it */
        .tags > .pronunciation-group-list { margin: 0 0 0 4px; }
        .tags > .pronunciation-group-list.all { flex-basis: 100%; margin: 0; }
        .pronunciation-group-list:not(.all) .pronunciation-group ~ .pronunciation-group, .pronunciation-group-list:not(.all) .pronunciation ~ .pronunciation { display: none; }
        /* The first, a purple pill that shows them all: alone, without its dictionary or its own tags */
        .pronunciation.first { padding: 0 8px; border: 1px solid #6640be99; border-radius: 999px; background: #6640be26; cursor: pointer; }
        .pronunciation.first > .more { color: ${colors.secondary}; font-size: 0.75em; }
        .tags > .pronunciation-group-list:not(.all) .tag { display: none; }
        button.more { flex: none; padding: 0 6px; border: 1px solid ${colors.secondary}80; border-radius: 4px; background: none; color: ${colors.secondary}; font: inherit; font-size: 0.75em; line-height: 1.7; }
        .pronunciation-group { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 10px; }
        .pronunciation-group + .pronunciation-group { margin-top: 2px; }
        .pronunciation-list { display: contents; }
        .pronunciation { display: inline-flex; align-items: center; gap: 6px; }
        .tag.anki .label, .tag.contexts .label { background: ${colors.accent}; }
        .tag.not-anki { display: none; }
        .tag.anki-form { border: 1px solid ${colors.secondary}80; }
        .tag.anki-form .label { background: none; color: ${colors.text}; font-weight: normal; }
        .tag.lookups .label { background: #c2298a; }
        ol.definitions { margin: 6px 0 0; padding-left: 1.5em; }
        ol.definitions > li + li { margin-top: 8px; }
        /* Marked for the card's {marked-glossary} (MARKS): a definition, or a sense in one */
        ol.definitions li.marked { border-radius: 4px; background: ${colors.accent}1f; box-shadow: 0 0 0 2px ${colors.accent}1f; }
        ol.definitions li.marked::marker { color: ${colors.accent}; font-weight: bold; }
        /* Definitions out of sight aren't laid out or drawn until they come near (the glossary, not the li, so its number isn't clipped) */
        .glossary { margin-top: 3px; content-visibility: auto; contain-intrinsic-size: auto 100px; }
        /* Collapsible definitions, as Yomitan's: three lines of the glossary, fading out, and a button for the rest */
        ol.definitions > li > .expand { display: none; }
        ol.definitions > li.collapsible > .expand { display: block; width: 100%; padding: 0 4px; border: none; background: none; color: ${colors.accent};
            font: inherit; line-height: 1.2; text-align: right; }
        li.collapsible > .expand::after { content: "▴"; }
        li.collapsible.collapsed > .expand::after { content: "▾"; }
        li.collapse-check > .glossary, li.collapsible > .glossary { content-visibility: visible; }
        li.collapsible.collapsed > .glossary { max-height: calc(3 * 1.45em); overflow: hidden;
            -webkit-mask-image: linear-gradient(to bottom, black 50%, transparent); mask-image: linear-gradient(to bottom, black 50%, transparent); }
        li.collapse-test > .glossary { max-height: calc(3 * 1.45em + 0.2em); overflow: hidden; }
        .gloss-image-description { color: ${colors.secondary}; font-size: 0.85em; }
        details.gloss-image > summary { color: ${colors.accent}; }
        .glossary ul, .glossary ol { margin: 2px 0; padding-left: 1.3em; }
        /* Yomitan's theme variables and table styles, which dictionaries' styles.css build on: Jitendex's forms table
           only sets the cells' border widths, and its ◇ and example sentences take the text and background colours */
        .glossary { --text-color: ${colors.text}; --background-color: ${colors.background.takeIf { it != "transparent" } ?: "white"}; }
        .glossary table { table-layout: auto; border-collapse: collapse; }
        .glossary th, .glossary td { padding: 0.25em; border: 1px solid ${colors.secondary}; vertical-align: top; }
        .glossary thead, .glossary tfoot, .glossary th { font-weight: bold; background: ${colors.secondary}14; }
        .kanji .character { font-size: 3em; line-height: 1.1; }
        .back { display: inline-block; margin-bottom: 10px; padding: 3px 12px; border-radius: 14px; background: ${colors.accent}1f; color: ${colors.accent}; font-size: 0.9em; }
        .link { color: ${colors.accent}; text-decoration: underline; text-underline-offset: 2px; }
        .link.external::after { content: "\2197\FE0E"; display: inline-block; margin-left: 0.15em; font-size: 0.8em; text-decoration: none; }
        .kanji-summary { margin-top: 4px; }
        .kanji-each { margin-top: 8px; padding-top: 6px; border-top: 1px solid ${colors.secondary}33; }
    "#;



#[cfg(test)]
#[path = "results_html_tests.rs"]
mod tests;
