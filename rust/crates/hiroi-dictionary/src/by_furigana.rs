//! `LookupResult::by_furigana`, from the Kotlin core's `Ruby.kt` (hiroi-base's `ruby`, which has
//! `Ruby` and `furigana`): an inherent method, so it's in the crate that has `LookupResult`.

use crate::dictionary::translator::{LookupResult, TermGroup};
use crate::japanese::japanese;
use crate::ruby::{Ruby, furigana};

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

#[cfg(test)]
#[path = "by_furigana_tests.rs"]
mod tests;
