//! Port of the Kotlin core's `ResultBrief.kt`.

use std::collections::HashSet;

use indexmap::IndexMap;

use crate::dictionary::dictionary_db::DictionaryDb;
use crate::dictionary::dictionary_settings::DictionarySettings;
use crate::dictionary::meanings;
use crate::dictionary::result_tabs;
use crate::dictionary::translator::{FrequencySort, LookupResult, TermGroup};
use crate::dictionary::wadoku;
use crate::dictionary::yomitan;
use crate::japanese::japanese;

/// How many glosses a line of meanings lists
pub const GLOSSES: usize = 3;

/// A lookup's first result in a line or two, for the panel while a finger slides over the text:
/// its `headword`, its `reading` (empty when it's the headword's own, or none), and its first
/// `meanings` in each language ([meanings_of]), or of its kanji when only kanji were found; its
/// frequency `rank`, if a list ranks it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResultBrief {
    pub headword: String,
    pub reading: String,
    pub meanings: Vec<Meaning>,
    pub rank: Option<i32>,
}

/// A line of meanings: the first glosses of the first entry in a `language` (its code: en, de),
/// None where it isn't known or doesn't need saying (definitions in Japanese, a kanji's)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Meaning {
    pub text: String,
    pub language: Option<String>,
}

impl Meaning {
    pub fn new(text: impl Into<String>, language: Option<&str>) -> Self {
        Meaning {
            text: text.into(),
            language: language.map(str::to_string),
        }
    }

    /// What goes before the line: nothing for English, the language's flag (🇩🇪) if it has one
    /// ([result_tabs::flag]), else its code (DE)
    pub fn label(&self, flag: bool) -> Option<String> {
        let code = self.language.as_deref().filter(|l| *l != "en")?.to_uppercase();
        if flag { Some(result_tabs::flag(&code).map_or(code, |f| f.emoji)) } else { Some(code) }
    }
}

impl ResultBrief {
    pub fn new(headword: impl Into<String>, reading: impl Into<String>, meanings: Vec<Meaning>, rank: Option<i32>) -> Self {
        ResultBrief {
            headword: headword.into(),
            reading: reading.into(),
            meanings,
            rank,
        }
    }

    /// `occurrence_based`: the frequency lists that count occurrences, which aren't ranks;
    /// `languages`: the dictionaries' languages ([languages]), for [meanings_of]
    pub fn of(result: &LookupResult, occurrence_based: &HashSet<String>, languages: &IndexMap<String, String>) -> Option<ResultBrief> {
        if let Some(term) = result.terms.first() {
            let reading = if term.reading != term.expression {
                term.reading.clone()
            } else {
                String::new()
            };
            return Some(ResultBrief::new(
                term.expression.clone(),
                reading,
                meanings_of(term, languages),
                rank(term, occurrence_based),
            ));
        }
        let kanji = result.kanji.first()?;
        let readings: Vec<&str> = kanji
            .onyomi
            .split(' ')
            .chain(kanji.kunyomi.split(' '))
            .filter(|r| !r.trim().is_empty())
            .collect();
        let meanings = kanji.meanings.iter().take(GLOSSES).cloned().collect::<Vec<_>>().join("; ");
        let meanings = if meanings.is_empty() { vec![] } else { vec![Meaning::new(meanings, None)] };
        Some(ResultBrief::new(kanji.character.clone(), readings.join("、"), meanings, None))
    }
}

/// Each term dictionary's language by title, for [meanings_of]: that of the language's tab it
/// was put in ([DictionarySettings::tab_overrides]: DE, 国語), else of its tab by language
/// ([DictionaryDb::language_tabs]); ja for 国語
pub fn languages(db: &DictionaryDb, settings: &DictionarySettings) -> IndexMap<String, String> {
    fn language(tab: &str) -> Option<String> {
        if tab == result_tabs::JAPANESE {
            return Some("ja".into());
        }
        let n = tab.chars().count();
        ((2..=3).contains(&n) && tab.chars().all(|c| c.is_ascii_uppercase())).then(|| tab.to_lowercase())
    }
    let chosen = settings.tab_overrides();
    db.language_tabs(true)
        .into_iter()
        .map(|(title, tab)| {
            let language = chosen.get(&title).and_then(|t| language(t)).or_else(|| language(&tab)).unwrap_or_else(|| "en".into());
            (title, language)
        })
        .collect()
}

/// `term`'s meanings in short: a line for each language its entries are in (English and
/// German), in the dictionaries' order, with the first glosses of its first entry with any in
/// that language (Wadoku's: the first gloss of each of its meanings, [wadoku::glosses]). Japanese
/// definitions only if there are no others, being long. A dictionary not in `languages` counts as
/// English.
pub fn meanings_of(term: &TermGroup, languages: &IndexMap<String, String>) -> Vec<Meaning> {
    let mut first: IndexMap<&str, Vec<String>> = IndexMap::new();
    for entry in &term.entries {
        let language = languages.get(&entry.dictionary).map_or("en", String::as_str);
        if first.contains_key(language) {
            continue;
        }
        let mut glosses = if wadoku::is(&entry.dictionary) { wadoku::glosses(&entry.glossary, &entry.expression) } else { Vec::new() };
        if glosses.is_empty() {
            glosses = meanings::glosses(&entry.glossary);
        }
        if !glosses.is_empty() {
            first.insert(language, glosses);
        }
    }
    let line = |glosses: &[String], language: Option<&str>| Meaning::new(glosses.iter().take(GLOSSES).cloned().collect::<Vec<_>>().join("; "), language);
    let lines: Vec<Meaning> = first.iter().filter(|(l, _)| **l != "ja").map(|(l, g)| line(g, Some(l))).collect();
    if lines.is_empty() {
        first.get("ja").map(|g| line(g, None)).into_iter().collect()
    } else {
        lines
    }
}

/// The word's rank: its lowest in each list of ranks, or with several lists their harmonic
/// mean, as the results' average rank tag has it; None if no list ranks it. Found from text
/// with kanji, its spelling's ranks only, not those in kana (㋕), as results are sorted
/// ([FrequencySort::written]).
fn rank(term: &TermGroup, occurrence_based: &HashSet<String>) -> Option<i32> {
    let written = FrequencySort::written(&term.source) && term.expression.chars().any(japanese::is_kanji);
    let mut lists: IndexMap<&str, Vec<&yomitan::TermMeta>> = IndexMap::new();
    for m in term
        .meta
        .iter()
        .filter(|m| m.expression == term.expression && !occurrence_based.contains(&m.dictionary))
    {
        lists.entry(m.dictionary.as_str()).or_default().push(m);
    }
    let ranks: Vec<i32> = lists
        .values()
        .filter_map(|metas| {
            metas
                .iter()
                .filter_map(|m| {
                    yomitan::frequency(m, Some(&term.reading))
                        .filter(|f| !(written && f.in_kana()))
                        .and_then(|f| f.value)
                        .filter(|&v| v > 0)
                })
                .min()
        })
        .collect();
    match ranks.len() {
        0 => None,
        1 => Some(ranks[0]),
        _ => Some(yomitan::harmonic_mean(&ranks)),
    }
}

#[cfg(test)]
#[path = "result_brief_tests.rs"]
mod tests;
