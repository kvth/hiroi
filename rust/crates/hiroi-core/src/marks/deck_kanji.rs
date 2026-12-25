//! Port of the Kotlin core's `marks/DeckKanji.kt`.

use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};

use crate::japanese::japanese;
use crate::marks::mark_sync::Dict;
#[cfg(test)]
use crate::marks::mark_sync::RuleNote;
use crate::text_index::utf16_len;

/// A word of yours with a kanji: the `rule` it's marked by (the first of the rules one of its notes matches) and its `note`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub word: String,
    pub rule: String,
    pub note: i64,
}

/// The words you have in Anki by their kanji, for the kanji page: which of your words each kanji
/// is in and how well you know them, by the marks' rules ([crate::marks::mark_settings::MarkSettings::rules]:
/// Mature, Learning, New…), whose colours show it. `words`: each word in the notes' chosen fields
/// (the expression) with the rules its notes match, as the marks' sync keeps them; not the other
/// spellings the field script adds (擒 of 虜, 大坂 of 大阪), whose kanji aren't the word's.
/// `rules`: the enabled rules' ids, the one that counts most first.
pub struct DeckKanji {
    /// A kanji's words, the best known first, then the shortest
    by_kanji: IndexMap<String, Vec<Word>>,
}

impl DeckKanji {
    pub fn new(words: &Dict, rules: &[String]) -> Self {
        let rank: HashMap<&str, usize> = rules.iter().enumerate().map(|(i, id)| (id.as_str(), i)).collect();
        let mut by_kanji: IndexMap<String, Vec<Word>> = IndexMap::new();
        for (word, notes) in words {
            let Some(best) = notes
                .iter()
                .filter(|n| rank.contains_key(n.rule_id.as_str()))
                .min_by_key(|n| rank[n.rule_id.as_str()])
            else {
                continue;
            };
            let entry = Word {
                word: word.clone(),
                rule: best.rule_id.clone(),
                note: best.note_id,
            };
            let kanji: IndexSet<char> = word.chars().filter(|&c| japanese::is_kanji(c)).collect();
            for c in kanji {
                by_kanji.entry(c.to_string()).or_default().push(entry.clone());
            }
        }
        for list in by_kanji.values_mut() {
            // Kotlin's String length and order: UTF-16
            list.sort_by(|a, b| {
                rank[a.rule.as_str()]
                    .cmp(&rank[b.rule.as_str()])
                    .then(utf16_len(&a.word).cmp(&utf16_len(&b.word)))
                    .then_with(|| a.word.encode_utf16().cmp(b.word.encode_utf16()))
            });
        }
        DeckKanji { by_kanji }
    }

    /// The kanji any of your words has
    pub fn kanji(&self) -> impl Iterator<Item = &str> {
        self.by_kanji.keys().map(String::as_str)
    }

    /// Your words with `kanji`, the best known first
    pub fn words(&self, kanji: &str) -> &[Word] {
        self.by_kanji.get(kanji).map_or(&[], Vec::as_slice)
    }

    /// The rule `kanji` is coloured by: the best known of your words with it; None if none has it
    pub fn rule(&self, kanji: &str) -> Option<&str> {
        self.by_kanji.get(kanji)?.first().map(|w| w.rule.as_str())
    }
}

#[cfg(test)]
#[path = "deck_kanji_tests.rs"]
mod tests;
