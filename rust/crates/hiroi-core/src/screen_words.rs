//! Port of the Kotlin core's `ScreenWords.kt`.

use std::ops::RangeInclusive;

use crate::anki::furigana::Segment;
use crate::japanese::japanese;
use crate::ruby::Ruby;

/// A text on screen in words, as the dictionaries split it ([furigana::for_text](crate::anki::furigana::for_text)), for the
/// overlay's and the panel's furigana and their words bracketed one by one: `rubies` are the
/// readings over each word's kanji (食 of 食べた), `words` where each word is (char indices).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScreenWords {
    pub rubies: Vec<Ruby>,
    pub words: Vec<RangeInclusive<usize>>,
}

impl ScreenWords {
    pub fn new(rubies: Vec<Ruby>, words: Vec<RangeInclusive<usize>>) -> Self {
        ScreenWords { rubies, words }
    }

    /// The word after `word` (start and end in the text), or the one before it: the first that
    /// starts at its end or later, or the last that starts before it, so a word looked up from
    /// within one of these (強 of 勉強) goes on to the next and back to that one. Without `word`, the
    /// first or last. None at either end.
    pub fn step(&self, word: Option<(usize, usize)>, next: bool) -> Option<RangeInclusive<usize>> {
        match word {
            None if next => self.words.first().cloned(),
            None => self.words.last().cloned(),
            Some((_, end)) if next => self.words.iter().find(|w| *w.start() >= end).cloned(),
            Some((start, _)) => self.words.iter().rev().find(|w| *w.start() < start).cloned(),
        }
    }

    /// [ScreenWords::of_with] without known words or the page's readings
    pub fn of(segments: &[Vec<Segment>]) -> ScreenWords {
        Self::of_with(segments, &[], &[])
    }

    /// `segments`: the text's words, each in runs of kana and of kanji with their readings,
    /// which together are the whole text. No reading for a word in `known` (the words you
    /// have in Anki), nor over text the page reads already (`given`: a web page's <ruby>,
    /// which it shows). Only words with Japanese in them count as words: the text no word
    /// starts in (Latin, punctuation) doesn't.
    pub fn of_with(segments: &[Vec<Segment>], known: &[RangeInclusive<usize>], given: &[Ruby]) -> ScreenWords {
        let mut rubies = Vec::new();
        let mut words = Vec::new();
        let mut offset = 0;
        for word in segments {
            let start = offset;
            let length: usize = word.iter().map(|s| s.text.chars().count()).sum();
            let end = start + length;
            if word.iter().any(|s| s.text.chars().any(japanese::is_japanese)) {
                words.push(start..=end - 1);
            }
            let is_known = known.iter().any(|k| start >= *k.start() && end <= *k.end() + 1);
            for segment in word {
                let segment_end = offset + segment.text.chars().count();
                let read = given.iter().any(|g| g.start < segment_end && offset < g.end);
                if let Some(reading) = &segment.reading
                    && !is_known
                    && !read
                {
                    rubies.push(Ruby::new(offset, segment_end, reading.clone()));
                }
                offset = segment_end;
            }
        }
        ScreenWords { rubies, words }
    }
}

#[cfg(test)]
#[path = "screen_words_tests.rs"]
mod tests;
