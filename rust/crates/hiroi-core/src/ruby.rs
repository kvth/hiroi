//! Port of the Kotlin core's `Ruby.kt`.

use crate::dictionary::translator::{LookupResult, TermGroup};
use crate::japanese::japanese;

/// Characters `start` to `end` (exclusive) of a text, written with `reading` over them: a web page's <ruby>
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ruby {
    pub start: usize,
    pub end: usize,
    pub reading: String,
}

impl Ruby {
    pub fn new(start: usize, end: usize, reading: impl Into<String>) -> Self {
        Ruby {
            start,
            end,
            reading: reading.into(),
        }
    }
}

impl LookupResult {
    /// The results with the words read as the furigana in `text` says first, the others after them
    /// as they were: 今日 as きょう before こんにち where the page wrote きょう over it. A word fits if
    /// its reading starts with the readings of the `rubies` that the text it matched starts with,
    /// and the kana between them. As they were where no ruby starts that text, or no word fits.
    pub fn by_furigana(self, text: &str, rubies: &[Ruby]) -> LookupResult {
        if rubies.is_empty() || !self.sections.is_empty() {
            return self;
        }
        let start = self.start;
        let fits = |term: &TermGroup| {
            furigana(text, rubies, start, start + term.source.chars().count())
                .is_some_and(|reading| japanese::to_hiragana(&term.reading).starts_with(&reading))
        };
        let (fit, rest): (Vec<_>, Vec<_>) = self.terms.iter().cloned().partition(|t| fits(t));
        if fit.is_empty() || rest.is_empty() {
            return self;
        }
        LookupResult {
            terms: fit.into_iter().chain(rest).collect(),
            ..self
        }
    }
}

/// How `text`'s characters `from` to `to` are read, as far as its `rubies` say: their readings
/// and the kana between them, up to the last ruby (what comes after it may be inflected). None if
/// none starts at `from`, or a ruby's base starts before it.
pub(crate) fn furigana(text: &str, rubies: &[Ruby], from: usize, to: usize) -> Option<String> {
    let text: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut known = 0;
    let mut i = from;
    while i < to {
        if let Some(ruby) = rubies.iter().find(|r| r.start == i) {
            if ruby.end > to {
                break;
            }
            out.push_str(&japanese::to_hiragana(&ruby.reading));
            known = out.len();
            i = ruby.end;
            continue;
        }
        // Inside a ruby's base, or a character without one: the rest isn't known
        let Some(&c) = text.get(i) else { break };
        let c = c.to_string();
        if rubies.iter().any(|r| (r.start..r.end).contains(&i)) || !japanese::is_kana_only(&c) {
            break;
        }
        out.push_str(&japanese::to_hiragana(&c));
        i += 1;
    }
    out.truncate(known);
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
#[path = "ruby_tests.rs"]
mod tests;
