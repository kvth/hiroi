//! Port of the Kotlin core's `dictionary/DictionarySettings.kt`.
//!
//! The functions that take Kotlin's `DictionaryDb` also come as ones that take what they read of it (`frequency_sort_of` the
//! dictionaries, `choose_with` the list's order of values, `default_tabs_of`/`tabs_of`/`kinds_of`
//! the detected tabs and kinds).

use std::collections::HashSet;
use std::ops::RangeInclusive;

use indexmap::IndexMap;
use serde_json::{Map, Value as Json};

use crate::anki::pronunciations::PitchForms;
use crate::dictionary::dictionary_db::DictionaryDb;
use crate::dictionary::dictionary_info::DictionaryInfo;
use crate::dictionary::dictionary_kind::DictionaryKind;
use crate::dictionary::headword_mark::HeadwordMark;
use crate::dictionary::result_tabs;
use crate::dictionary::translator::{FrequencySort, Grouping};
use crate::sentence_parsing::SentenceParsing;
use crate::settings::key_value_store::{KeyValueStore, StringSet};

/// Lookups' options, as Yomitan's: per dictionary, `parts_of_speech_filter_off` has "Part of speech
/// filtering" off, `deinflections_off` "Use deinflections"; `scan_length` how many characters from
/// the tapped one are read ("Text scan length"), `max_results` how many results show at most
/// ("Maximum number of results").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictionaryOptions {
    pub parts_of_speech_filter_off: HashSet<String>,
    pub deinflections_off: HashSet<String>,
    pub scan_length: usize,
    pub max_results: usize,
}

impl Default for DictionaryOptions {
    fn default() -> Self {
        DictionaryOptions {
            parts_of_speech_filter_off: HashSet::new(),
            deinflections_off: HashSet::new(),
            scan_length: DEFAULT_SCAN_LENGTH as usize,
            max_results: DEFAULT_MAX_RESULTS as usize,
        }
    }
}

/// [DictionarySettings::sort_dictionary] for sorting by the average of the lists of ranks, which no dictionary is called
pub const AVERAGE: &str = "(average)";

/// The text sizes to choose from, in CSS pixels
pub const FONT_SIZES: RangeInclusive<i32> = 10..=30;

/// The lines a long result can show until its "Show more", besides 0 for all
pub const LONG_LINES: RangeInclusive<i32> = 10..=200;

/// Yomitan's default "Text scan length", and the lengths to choose from
pub const DEFAULT_SCAN_LENGTH: i32 = 16;
pub const SCAN_LENGTHS: RangeInclusive<i32> = 1..=100;

/// Yomitan's default "Maximum number of results", and the numbers to choose from
pub const DEFAULT_MAX_RESULTS: i32 = 32;
pub const MAX_RESULTS: RangeInclusive<i32> = 1..=200;

/// Yomitan's ways a dictionary's definitions can be collapsed: not at all; to their first
/// lines with a button to show the rest, if they have more, shown "expanded" or "collapsed"
/// at first; or with the button whether they have more or not ("force-…").
pub const NOT_COLLAPSIBLE: &str = "not-collapsible";
pub const COLLAPSIBLE: [&str; 5] = [NOT_COLLAPSIBLE, "expanded", "collapsed", "force-expanded", "force-collapsed"];

fn coerce(value: i32, range: &RangeInclusive<i32>) -> i32 {
    value.clamp(*range.start(), *range.end())
}

/// How lookups use the dictionaries: the frequency dictionary results are sorted by, as Yomitan's "Result sorting".
pub struct DictionarySettings<'a> {
    prefs: &'a dyn KeyValueStore,
}

impl<'a> DictionarySettings<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore) -> Self {
        DictionarySettings { prefs }
    }

    /// Title of the frequency dictionary to sort by; "" for none, [AVERAGE] for the lists' average, None until chosen (the average).
    pub fn sort_dictionary(&self) -> Option<String> {
        self.prefs.get_string("sort_dictionary", None)
    }

    pub fn set_sort_dictionary(&self, value: Option<&str>) {
        self.prefs.edit().put_string("sort_dictionary", value).apply()
    }

    /// Lower values first (ranks), or higher first (occurrence counts).
    pub fn sort_ascending(&self) -> bool {
        self.prefs.get_boolean("sort_ascending", true)
    }

    pub fn set_sort_ascending(&self, value: bool) {
        self.prefs.edit().put_boolean("sort_ascending", value).apply()
    }

    /// Lists of words (a kanji card's, "Words with", the kanji page's common words, the words a
    /// search is the start of) sorted by their ranks in kana (㋕) too, not only their spellings'
    /// (off by default: 上手い isn't as common as うまい)
    pub fn kana_ranks_in_word_lists(&self) -> bool {
        self.prefs.get_boolean("kana_ranks_in_word_lists", false)
    }

    pub fn set_kana_ranks_in_word_lists(&self, value: bool) {
        self.prefs.edit().put_boolean("kana_ranks_in_word_lists", value).apply()
    }

    /// One "Average" frequency tag (harmonic mean) instead of one per list, as Yomitan's "Average frequencies"; tapped, it shows them (on by default)
    pub fn average_frequencies(&self) -> bool {
        self.prefs.get_boolean("average_frequencies", true)
    }

    pub fn set_average_frequencies(&self, value: bool) {
        self.prefs.edit().put_boolean("average_frequencies", value).apply()
    }

    /// Check the dictionaries for updates once a week, when the dictionaries page opens (on by default)
    pub fn weekly_update_check(&self) -> bool {
        self.prefs.get_boolean("weekly_update_check", true)
    }

    pub fn set_weekly_update_check(&self, value: bool) {
        self.prefs.edit().put_boolean("weekly_update_check", value).apply()
    }

    /// Pitch accents as the reading with a line over its high part, as Yomitan's "Show downstep notation" (on by default).
    pub fn pitch_accent_text(&self) -> bool {
        self.prefs.get_boolean("pitch_accent_text", true)
    }

    pub fn set_pitch_accent_text(&self, value: bool) {
        self.prefs.edit().put_boolean("pitch_accent_text", value).apply()
    }

    /// Pitch accents as their downstep position, [2], as Yomitan's "Show position notation" (on by default).
    pub fn pitch_accent_position(&self) -> bool {
        self.prefs.get_boolean("pitch_accent_position", true)
    }

    pub fn set_pitch_accent_position(&self, value: bool) {
        self.prefs.edit().put_boolean("pitch_accent_position", value).apply()
    }

    /// Pitch accents as a graph of high and low dots, as Yomitan's "Show graph" (off by default).
    pub fn pitch_accent_graph(&self) -> bool {
        self.prefs.get_boolean("pitch_accent_graph", false)
    }

    pub fn set_pitch_accent_graph(&self, value: bool) {
        self.prefs.edit().put_boolean("pitch_accent_graph", value).apply()
    }

    /// The forms the results show pitch accents in
    pub fn pitch_accents(&self) -> PitchForms {
        PitchForms {
            text: self.pitch_accent_text(),
            position: self.pitch_accent_position(),
            graph: self.pitch_accent_graph(),
        }
    }

    /// The results' text size in CSS pixels, as Yomitan's "Font size" ([FONT_SIZES])
    pub fn font_size(&self) -> i32 {
        coerce(self.prefs.get_int("font_size", Look::DEFAULT_FONT_SIZE), &FONT_SIZES)
    }

    pub fn set_font_size(&self, value: i32) {
        self.prefs.edit().put_int("font_size", coerce(value, &FONT_SIZES)).apply()
    }

    /// The user's own CSS for the results, as Yomitan's "Custom popup CSS"; "" for none
    pub fn custom_css(&self) -> String {
        self.prefs.get_string("custom_css", None).unwrap_or_default()
    }

    pub fn set_custom_css(&self, value: &str) {
        let value = Some(value).filter(|v| !v.trim().is_empty());
        self.prefs.edit().put_string("custom_css", value).apply()
    }

    /// Whether a word's kanji (its Kanji ▸ tag) show each kanji dictionary on its own, as Yomitan
    /// does, instead of what they say combined (`KanjiCards.combine`). Anki's {kanji-glossary}
    /// always has each on its own.
    pub fn kanji_by_dictionary(&self) -> bool {
        self.prefs.get_boolean("kanji_by_dictionary", false)
    }

    pub fn set_kanji_by_dictionary(&self, value: bool) {
        self.prefs.edit().put_boolean("kanji_by_dictionary", value).apply()
    }

    /// How many lines of a long result's definitions show until its "Show more" ([LONG_LINES]); 0 for all
    pub fn long_lines(&self) -> i32 {
        let lines = self.prefs.get_int("long_lines", Look::DEFAULT_LONG_LINES);
        if lines == 0 { 0 } else { coerce(lines, &LONG_LINES) }
    }

    pub fn set_long_lines(&self, value: i32) {
        self.prefs.edit().put_int("long_lines", if value == 0 { 0 } else { coerce(value, &LONG_LINES) }).apply()
    }

    /// How the results look ([Look])
    pub fn look(&self) -> Look {
        Look {
            font_size: self.font_size(),
            css: self.custom_css(),
            long_lines: self.long_lines(),
        }
    }

    /// Yomitan's "Result grouping mode" (see [Grouping]); Yomitan's default groups term-reading pairs.
    pub fn result_grouping(&self) -> String {
        self.prefs
            .get_string("result_grouping", None)
            .filter(|m| Grouping::MODES.contains(&m.as_str()))
            .unwrap_or_else(|| "group".to_string())
    }

    pub fn set_result_grouping(&self, value: &str) {
        self.prefs.edit().put_string("result_grouping", Some(value)).apply()
    }

    /// "Group related terms": the dictionary with related term information (sequences), as Yomitan's "Primary dictionary"
    pub fn main_dictionary(&self) -> String {
        self.prefs.get_string("main_dictionary", None).unwrap_or_default()
    }

    pub fn set_main_dictionary(&self, value: &str) {
        self.prefs.edit().put_string("main_dictionary", Some(value)).apply()
    }

    /// "Group related terms": the dictionaries searched for the related terms' definitions, as Yomitan's "Secondary dictionaries"
    pub fn secondary_dictionaries(&self) -> StringSet {
        self.prefs.get_string_set("secondary_dictionaries", None).unwrap_or_default()
    }

    pub fn set_secondary_dictionaries(&self, value: StringSet) {
        self.prefs.edit().put_string_set("secondary_dictionaries", Some(value)).apply()
    }

    pub fn grouping(&self) -> Grouping {
        Grouping {
            mode: self.result_grouping(),
            main_dictionary: self.main_dictionary(),
            secondary: self.secondary_dictionaries().into_iter().collect(),
        }
    }

    /// The dictionaries with Yomitan's "Part of speech filtering" off: a deinflected word finds
    /// their entries whatever part of speech those have (or don't say). On for all by default.
    pub fn parts_of_speech_filter_off(&self) -> StringSet {
        self.prefs.get_string_set("parts_of_speech_filter_off", None).unwrap_or_default()
    }

    pub fn set_parts_of_speech_filter_off(&self, value: StringSet) {
        self.prefs.edit().put_string_set("parts_of_speech_filter_off", Some(value)).apply()
    }

    /// The dictionaries with Yomitan's "Use deinflections" off: the forms of other words they list
    /// (`Yomitan.FormOf`) don't find those words. On for all by default.
    pub fn deinflections_off(&self) -> StringSet {
        self.prefs.get_string_set("deinflections_off", None).unwrap_or_default()
    }

    pub fn set_deinflections_off(&self, value: StringSet) {
        self.prefs.edit().put_string_set("deinflections_off", Some(value)).apply()
    }

    /// How many characters from the tapped one a lookup reads, as Yomitan's "Text scan length"
    pub fn scan_length(&self) -> i32 {
        coerce(self.prefs.get_int("scan_length", DEFAULT_SCAN_LENGTH), &SCAN_LENGTHS)
    }

    pub fn set_scan_length(&self, value: i32) {
        self.prefs.edit().put_int("scan_length", coerce(value, &SCAN_LENGTHS)).apply()
    }

    /// How many results a lookup shows at most, as Yomitan's "Maximum number of results"
    pub fn max_results(&self) -> i32 {
        coerce(self.prefs.get_int("max_results", DEFAULT_MAX_RESULTS), &MAX_RESULTS)
    }

    pub fn set_max_results(&self, value: i32) {
        self.prefs.edit().put_int("max_results", coerce(value, &MAX_RESULTS)).apply()
    }

    /// The options lookups take: the switches per dictionary, the scan length and the number of results
    pub fn options(&self) -> DictionaryOptions {
        DictionaryOptions {
            parts_of_speech_filter_off: self.parts_of_speech_filter_off().into_iter().collect(),
            deinflections_off: self.deinflections_off().into_iter().collect(),
            scan_length: self.scan_length() as usize,
            max_results: self.max_results() as usize,
        }
    }

    /// How each dictionary's definitions can be collapsed to their first lines, by title, as
    /// Yomitan's per dictionary option ([COLLAPSIBLE]); those not in it aren't collapsible.
    pub fn definitions_collapsible(&self) -> IndexMap<String, String> {
        let mut map = self.string_map("definitions_collapsible");
        map.retain(|_, v| COLLAPSIBLE.contains(&v.as_str()) && v != NOT_COLLAPSIBLE);
        map
    }

    pub fn set_definitions_collapsible(&self, mut value: IndexMap<String, String>) {
        value.retain(|_, v| v != NOT_COLLAPSIBLE);
        self.put_string_map("definitions_collapsible", &value)
    }

    /// Sets how dictionary `title`'s definitions can be collapsed ([COLLAPSIBLE])
    pub fn set_collapsible(&self, title: &str, mode: &str) {
        let mut map = self.definitions_collapsible();
        if mode == NOT_COLLAPSIBLE || !COLLAPSIBLE.contains(&mode) {
            map.shift_remove(title);
        } else {
            map.insert(title.to_string(), mode.to_string());
        }
        self.set_definitions_collapsible(map)
    }

    /// How the sentence around a word is cut out, as Yomitan's "Sentence parsing"
    pub fn sentence_parsing(&self) -> SentenceParsing {
        SentenceParsing::from_json_str(self.prefs.get_string("sentence_parsing", None).as_deref())
    }

    /// Kept only if it isn't Yomitan's default
    pub fn set_sentence_parsing(&self, value: &SentenceParsing) {
        let text = (*value != SentenceParsing::default()).then(|| {
            let mut text = String::new();
            crate::dictionary::yomitan::write_json(&value.to_json(), &mut text);
            text
        });
        self.prefs.edit().put_string("sentence_parsing", text.as_deref()).apply()
    }

    /// The names dictionaries were given (Yomitan's "Rename…", its alias), by title
    pub fn aliases(&self) -> IndexMap<String, String> {
        self.string_map("aliases")
    }

    pub fn set_aliases(&self, value: &IndexMap<String, String>) {
        self.put_string_map("aliases", value)
    }

    /// What dictionary `title` is called where it's shown: the name it was given, or its title
    pub fn name(&self, title: &str) -> String {
        self.aliases().get(title).cloned().unwrap_or_else(|| title.to_string())
    }

    /// Names dictionary `title` `alias`; its own title, blank or None names it by its title again.
    pub fn set_alias(&self, title: &str, alias: Option<&str>) {
        let name = alias.map(str::trim).unwrap_or("");
        let mut aliases = self.aliases();
        if name.is_empty() || name == title {
            aliases.shift_remove(title);
        } else {
            aliases.insert(title.to_string(), name.to_string());
        }
        self.set_aliases(&aliases)
    }

    /// The tabs dictionaries were put in instead of their kind's or language's (`ResultTabs`), by title
    pub fn tab_overrides(&self) -> IndexMap<String, String> {
        self.string_map("tabs")
    }

    pub fn set_tab_overrides(&self, value: &IndexMap<String, String>) {
        self.put_string_map("tabs", value)
    }

    /// Puts dictionary `title` in tab `tab`; its kind's or language's tab (`default`), blank or None puts it back there.
    pub fn set_tab(&self, title: &str, tab: Option<&str>, default: &str) {
        let name = result_tabs::clean(tab);
        let mut tabs = self.tab_overrides();
        match name {
            Some(name) if name != default => {
                tabs.insert(title.to_string(), name);
            }
            _ => {
                tabs.shift_remove(title);
            }
        }
        self.set_tab_overrides(&tabs)
    }

    /// Each term dictionary's tab before any was chosen for it, by title: its kind's ([DictionaryKind::tab]),
    /// or its language's (`DictionaryDb.language_tabs`, here `language_tabs`), the kinds being [DictionarySettings::kinds_of]'s.
    pub fn default_tabs_of(&self, language_tabs: &IndexMap<String, String>, kinds: &IndexMap<String, DictionaryKind>) -> IndexMap<String, String> {
        language_tabs
            .iter()
            .map(|(title, language)| {
                let tab = kinds.get(title).and_then(|k| k.tab()).map_or_else(|| language.clone(), str::to_string);
                (title.clone(), tab)
            })
            .collect()
    }

    /// Each term dictionary's tab, by title: the one it was put in, or its kind's or language's (`defaults`, [DictionarySettings::default_tabs_of])
    pub fn tabs_of(&self, defaults: IndexMap<String, String>) -> IndexMap<String, String> {
        let mut tabs = defaults;
        for (title, tab) in self.tab_overrides() {
            if tabs.contains_key(&title) {
                tabs.insert(title, tab);
            }
        }
        tabs
    }

    /// The kinds dictionaries were set to instead of the detected ones ([DictionaryKind::id]), by title
    pub fn kind_overrides(&self) -> IndexMap<String, String> {
        self.string_map("kinds")
    }

    pub fn set_kind_overrides(&self, value: &IndexMap<String, String>) {
        self.put_string_map("kinds", value)
    }

    /// Sets dictionary `title`'s kind to `kind`; the one `detected` for it, or None, goes back to detecting it.
    pub fn set_kind(&self, title: &str, kind: Option<DictionaryKind>, detected: DictionaryKind) {
        let mut kinds = self.kind_overrides();
        match kind {
            Some(kind) if kind != detected => {
                kinds.insert(title.to_string(), kind.id().to_string());
            }
            _ => {
                kinds.shift_remove(title);
            }
        }
        self.set_kind_overrides(&kinds)
    }

    /// Each term dictionary's kind, by title: the one it was set to, or the `detected` one (`DictionaryDb.detected_kinds`)
    pub fn kinds_of(&self, detected: &IndexMap<String, DictionaryKind>) -> IndexMap<String, DictionaryKind> {
        let overrides = self.kind_overrides();
        detected
            .iter()
            .map(|(title, &kind)| (title.clone(), DictionaryKind::of(overrides.get(title).map(String::as_str)).unwrap_or(kind)))
            .collect()
    }

    /// How dictionaries write their word in their definitions ([HeadwordMark::id]) where it isn't the detected way, by title
    pub fn headword_mark_overrides(&self) -> IndexMap<String, String> {
        self.string_map("headword_marks")
    }

    pub fn set_headword_mark_overrides(&self, value: &IndexMap<String, String>) {
        self.put_string_map("headword_marks", value)
    }

    /// How dictionary `title` writes its word in its definitions: as it was set, else as detected from its title ([HeadwordMark::detect])
    pub fn headword_mark(&self, title: &str) -> HeadwordMark {
        HeadwordMark::of(self.headword_mark_overrides().get(title).map(String::as_str)).unwrap_or_else(|| HeadwordMark::detect(title))
    }

    /// How dictionaries `titles` write their word in their definitions, those that do ([DictionarySettings::headword_mark])
    pub fn headword_marks<'t>(&self, titles: impl IntoIterator<Item = &'t str>) -> IndexMap<String, HeadwordMark> {
        let overrides = self.headword_mark_overrides();
        titles
            .into_iter()
            .map(|t| (t.to_string(), HeadwordMark::of(overrides.get(t).map(String::as_str)).unwrap_or_else(|| HeadwordMark::detect(t))))
            .filter(|(_, m)| *m != HeadwordMark::None)
            .collect()
    }

    /// Sets how dictionary `title` writes its word; the way detected from its title goes back to detecting it.
    pub fn set_headword_mark(&self, title: &str, mark: HeadwordMark) {
        let mut marks = self.headword_mark_overrides();
        if mark == HeadwordMark::detect(title) {
            marks.shift_remove(title);
        } else {
            marks.insert(title.to_string(), mark.id().to_string());
        }
        self.set_headword_mark_overrides(&marks)
    }

    /// The tab results were shown in last ("" for all of them), for the next results that have it
    pub fn last_tab(&self) -> String {
        self.prefs.get_string("last_tab", None).unwrap_or_default()
    }

    pub fn set_last_tab(&self, value: &str) {
        self.prefs.edit().put_string("last_tab", Some(value)).apply()
    }

    /// Settings that name dictionary `old` name `new` instead (an update can change its title).
    pub fn rename(&self, old: &str, new: &str) {
        if old == new {
            return;
        }
        if self.sort_dictionary().as_deref() == Some(old) {
            self.set_sort_dictionary(Some(new));
        }
        if self.main_dictionary() == old {
            self.set_main_dictionary(new);
        }
        let renamed_set = |set: StringSet| -> StringSet {
            let mut set = set;
            set.shift_remove(old);
            set.insert(new.to_string());
            set
        };
        if self.secondary_dictionaries().contains(old) {
            self.set_secondary_dictionaries(renamed_set(self.secondary_dictionaries()));
        }
        if self.parts_of_speech_filter_off().contains(old) {
            self.set_parts_of_speech_filter_off(renamed_set(self.parts_of_speech_filter_off()));
        }
        if self.deinflections_off().contains(old) {
            self.set_deinflections_off(renamed_set(self.deinflections_off()));
        }
        let renamed_map = |mut map: IndexMap<String, String>| -> Option<IndexMap<String, String>> {
            let value = map.shift_remove(old)?;
            map.insert(new.to_string(), value);
            Some(map)
        };
        if let Some(map) = renamed_map(self.aliases()) {
            self.set_aliases(&map);
        }
        if let Some(map) = renamed_map(self.tab_overrides()) {
            self.set_tab_overrides(&map);
        }
        if let Some(map) = renamed_map(self.kind_overrides()) {
            self.set_kind_overrides(&map);
        }
        if let Some(map) = renamed_map(self.headword_mark_overrides()) {
            self.set_headword_mark_overrides(&map);
        }
        if let Some(map) = renamed_map(self.definitions_collapsible()) {
            self.set_definitions_collapsible(map);
        }
    }

    /// The sorting to use, for the `dictionaries` installed (`DictionaryDb.dictionaries`). Until
    /// one is chosen, and if the chosen one was removed, it's the average of the enabled lists of
    /// ranks ([DictionarySettings::average_sort]).
    pub fn frequency_sort_of(&self, all: &[DictionaryInfo]) -> Option<FrequencySort> {
        let lists: Vec<&DictionaryInfo> = all.iter().filter(|d| d.enabled && d.frequencies > 0).collect();
        self.average_for_picked(&lists);
        let chosen = self.sort_dictionary();
        if chosen.as_deref() == Some("") {
            return None;
        }
        // One that's turned off sorts nothing, but stays chosen for when it's on again.
        if let Some(chosen) = chosen.as_deref()
            && chosen != AVERAGE
            && all.iter().any(|d| d.title == chosen)
        {
            if !all.iter().any(|d| d.enabled && d.title == chosen) {
                return None;
            }
            return Some(FrequencySort {
                kana_in_word_lists: self.kana_ranks_in_word_lists(),
                ..FrequencySort::of(vec![chosen.to_string()], self.sort_ascending())
            });
        }
        Self::average_sort(&lists).map(|sort| FrequencySort {
            kana_in_word_lists: self.kana_ranks_in_word_lists(),
            ..sort
        })
    }

    /// The average of `lists`' ranks, as the average frequency tag's (lists of occurrence counts
    /// left out); without lists of ranks, the first list's counts, the highest first.
    fn average_sort(lists: &[&DictionaryInfo]) -> Option<FrequencySort> {
        let ranks: Vec<String> = lists
            .iter()
            .filter(|d| d.frequency_mode.as_deref() != Some("occurrence-based"))
            .map(|d| d.title.clone())
            .collect();
        if ranks.is_empty() {
            return lists.first().map(|d| FrequencySort::new(&d.title, false));
        }
        Some(FrequencySort {
            average: true,
            ..FrequencySort::of(ranks, true)
        })
    }

    /// Before the average, the first list with frequencies was chosen and kept until you chose
    /// another: that sorts by the average instead, once. A list you chose yourself stays chosen,
    /// unless it was that one.
    fn average_for_picked(&self, lists: &[&DictionaryInfo]) {
        if self.prefs.get_boolean("sort_average_offered", false) {
            return;
        }
        self.prefs.edit().put_boolean("sort_average_offered", true).apply();
        let sort = self.sort_dictionary();
        if sort.is_some() && sort.as_deref() == lists.first().map(|d| d.title.as_str()) {
            self.set_sort_dictionary(Some(AVERAGE));
        }
    }

    /// Sorts by `title` (None or "" for none, [AVERAGE] for the lists' average), in the order it
    /// says or Yomitan's check finds (`ascending`: `DictionaryDb.frequency_ascending(title)`).
    pub fn choose_with(&self, title: Option<&str>, ascending: impl FnOnce(&str) -> Option<bool>) {
        self.set_sort_dictionary(Some(title.unwrap_or("")));
        if let Some(title) = title
            && !title.is_empty()
            && title != AVERAGE
        {
            self.set_sort_ascending(ascending(title).unwrap_or(true));
        }
    }

    /// Each term dictionary's tab before any was chosen for it, by title: its kind's ([DictionaryKind::tab]),
    /// or its language's ([DictionaryDb::language_tabs]); those turned on, or all.
    pub fn default_tabs(&self, db: &DictionaryDb, enabled_only: bool) -> IndexMap<String, String> {
        let kinds = self.kinds(db, enabled_only);
        self.default_tabs_of(&db.language_tabs(enabled_only), &kinds)
    }

    /// Each term dictionary's tab, by title: the one it was put in, or its kind's or language's ([DictionarySettings::default_tabs])
    pub fn tabs(&self, db: &DictionaryDb) -> IndexMap<String, String> {
        self.tabs_of(self.default_tabs(db, true))
    }

    /// Each term dictionary's kind, by title: the one it was set to, or the detected one ([DictionaryDb::detected_kinds]); those turned on, or all
    pub fn kinds(&self, db: &DictionaryDb, enabled_only: bool) -> IndexMap<String, DictionaryKind> {
        self.kinds_of(&db.detected_kinds(enabled_only))
    }

    /// The sorting to use ([DictionarySettings::frequency_sort_of] the dictionaries installed)
    pub fn frequency_sort(&self, db: &DictionaryDb) -> Option<FrequencySort> {
        self.frequency_sort_of(&db.dictionaries())
    }

    /// Sorts by `title` (None or "" for none, [AVERAGE] for the lists' average), in the order it says or Yomitan's check finds.
    pub fn choose(&self, db: &DictionaryDb, title: Option<&str>) {
        self.choose_with(title, |t| db.frequency_ascending(t))
    }

    /// The map of strings stored as JSON under `key`; empty if there's none (or one of its values isn't a string)
    fn string_map(&self, key: &str) -> IndexMap<String, String> {
        let Some(json) = self.prefs.get_string(key, None) else { return IndexMap::new() };
        let Ok(Json::Object(o)) = serde_json::from_str::<Json>(&json) else { return IndexMap::new() };
        let mut out = IndexMap::new();
        for (k, v) in o {
            match v {
                Json::String(s) => {
                    out.insert(k, s);
                }
                // org.json's getString throws for anything else, which drops the whole map
                _ => return IndexMap::new(),
            }
        }
        out
    }

    fn put_string_map(&self, key: &str, value: &IndexMap<String, String>) {
        let o: Map<String, Json> = value.iter().map(|(k, v)| (k.clone(), Json::String(v.clone()))).collect();
        let mut text = String::new();
        crate::dictionary::yomitan::write_json(&Json::Object(o), &mut text);
        self.prefs.edit().put_string(key, Some(&text)).apply()
    }
}

// ---- Look (re-exported as results_html::Look) ---------------------------------------------------

/// How the results look besides the theme: `font_size` the text's size in CSS pixels (the
/// headword and tags in proportion), `css` the user's own CSS, which comes after the
/// dictionaries' styles, so it can change theirs too (as Yomitan's "Custom popup CSS").
/// `long_lines`: how many lines of a result's definitions show until its "Show more", if it
/// has more; 0 for all of them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Look {
    pub font_size: i32,
    pub css: String,
    pub long_lines: i32,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            font_size: Look::DEFAULT_FONT_SIZE,
            css: String::new(),
            long_lines: Look::DEFAULT_LONG_LINES,
        }
    }
}

impl Look {
    /// The results' text size in CSS pixels, unless chosen otherwise
    pub const DEFAULT_FONT_SIZE: i32 = 15;

    /// The lines of a result's definitions shown until its "Show more", unless chosen otherwise
    pub const DEFAULT_LONG_LINES: i32 = 70;

    /// Kotlin's `Look(fontSize, css)` with the default lines
    pub fn new(font_size: i32, css: impl Into<String>) -> Self {
        Look {
            font_size,
            css: css.into(),
            long_lines: Look::DEFAULT_LONG_LINES,
        }
    }

    /// As a style sheet; a "</" in the CSS can't end the page's style element
    pub fn sheet(&self) -> String {
        format!(":root {{ font-size: {}px; --long-lines: {}; }}\n{}", self.font_size, self.long_lines, self.css.replace("</", "<\\/"))
    }
}

#[cfg(test)]
#[path = "dictionary_settings_tests.rs"]
mod tests;
