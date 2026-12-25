//! Port of the Kotlin core's `japanese/Mazegaki.kt`.
//!
//! Mixed spellings ("mazegaki"): a word written with some of its kanji in kana, as newspapers
//! write kanji outside the jōyō list (改ざん for 改竄, ぼう大 for 膨大, 覚せい剤 for 覚醒剤). JL
//! makes such spellings of its frequency and pitch accent lists' words; here a text is checked
//! against a dictionary's spelling and reading.

use super::japanese;

/// Hiragana, katakana and their marks (ー, ゝ)
pub fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='ヿ')
}

/// The most kana a kanji is read as (承: うけたまわ)
const MAX_KANJI_READING: usize = 5;

/// Whether `text` is `expression` with one or more of its kanji in kana, but not all, as
/// `reading` reads them: its other kanji and its kana as in `expression`, each kanji standing
/// for some of `reading` (a kana run for a kanji run, at least a kana each), kana as in `reading`.
pub fn matches(text: &str, expression: &str, reading: &str) -> bool {
    if text.chars().count() < 2
        || expression == text
        || expression.chars().all(is_kana)
        || text.chars().all(is_kana)
        || !text.chars().any(is_kana)
    {
        return false;
    }
    let t: Vec<char> = japanese::to_hiragana(text).chars().collect();
    let e: Vec<char> = japanese::to_hiragana(expression).chars().collect();
    let r: Vec<char> = japanese::to_hiragana(reading).chars().collect();
    let known = vec![0u8; (t.len() + 1) * (e.len() + 1) * (r.len() + 1)];
    Search {
        t: &t,
        e: &e,
        r: &r,
        known,
    }
    .go(0, 0, 0)
}

struct Search<'a> {
    t: &'a [char],
    e: &'a [char],
    r: &'a [char],
    /// Whether text from i and expression from j can be read as reading from k (0 unknown, 1 yes, 2 no)
    known: Vec<u8>,
}

impl Search<'_> {
    fn go(&mut self, i: usize, j: usize, k: usize) -> bool {
        let (t, e, r) = (self.t, self.e, self.r);
        if j == e.len() {
            return i == t.len() && k == r.len();
        }
        if i == t.len() || k == r.len() {
            return false;
        }
        let at = (i * (e.len() + 1) + j) * (r.len() + 1) + k;
        if self.known[at] != 0 {
            return self.known[at] == 1;
        }
        let c = e[j];
        let yes = if is_kana(c) {
            t[i] == c && r[k] == c && self.go(i + 1, j + 1, k + 1)
        } else {
            // The kanji as written, reading a few kana
            (t[i] == c && (1..=MAX_KANJI_READING).any(|m| k + m <= r.len() && self.go(i + 1, j + 1, k + m)))
                // Or it and the kanji after it in kana: as much of the reading as the text has
                || self.replaced(i, j, k)
        };
        self.known[at] = if yes { 1 } else { 2 };
        yes
    }

    /// Whether some of the kanji run of e at `j` is the kana of t at `i`, read as r at `k`, and the rest [go]es
    fn replaced(&mut self, i: usize, j: usize, k: usize) -> bool {
        let (t, e, r) = (self.t, self.e, self.r);
        let kanji = e[j..].iter().take_while(|&&c| !is_kana(c)).count();
        let kana = t[i..].iter().take_while(|&&c| is_kana(c)).count();
        for a in 1..=kanji {
            for b in a..=kana.min(a * MAX_KANJI_READING) {
                if k + b > r.len() || r[k..k + b] != t[i..i + b] {
                    break;
                }
                if self.go(i + b, j + a, k + b) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "mazegaki_tests.rs"]
mod tests;
