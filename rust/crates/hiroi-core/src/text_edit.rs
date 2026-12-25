//! Port of the Kotlin core's `TextEdit.kt`.

use std::ops::RangeInclusive;

use crate::screen_source::BoxF;

/// A text corrected by hand, `old` to `new`: which of the old text's characters each new one is
/// or takes the place of, so what was known about the old text's characters (where they are on
/// screen, the furigana and links over them) goes with them. The characters both have in common
/// (the longest run of them in order) are kept; the others between two kept ones take the place
/// of the old ones there, spread over them, and those typed where nothing was replaced go with the
/// character before them (the first, at the start). Indices are char indices.
#[derive(Debug, Clone)]
pub struct TextEdit {
    pub old: String,
    pub new: String,
    origins: Vec<i64>,
    kept: Vec<bool>,
}

/// Beyond this many old characters times new between what both start and end with, the characters aren't matched up
const MAX_CELLS: i64 = 1_000_000;

impl TextEdit {
    /// The old character the new one at `index` is, or takes the place of; None if the old text was empty
    pub fn origin(&self, index: usize) -> Option<usize> {
        let o = self.origins[index];
        (o >= 0).then_some(o as usize)
    }

    /// Whether the new character at `index` is its [origin](Self::origin) as it was
    pub fn kept(&self, index: usize) -> bool {
        self.kept[index]
    }

    /// How many characters the new text has
    pub fn new_len(&self) -> usize {
        self.origins.len()
    }

    /// Where the old text's place `offset` (before its character there) is in the new text
    pub fn offset(&self, offset: usize) -> usize {
        let mut i = 0;
        while i < self.origins.len() && self.origins[i] < offset as i64 {
            i += 1;
        }
        i
    }

    /// The old text's characters `start` to `end` in the new text, if any are left
    pub fn span(&self, start: usize, end: usize) -> Option<RangeInclusive<usize>> {
        let from = self.offset(start);
        let to = self.offset(end);
        (from < to).then(|| from..=to - 1)
    }

    /// The old text's characters `start` to `end` in the new text, if they're all there as they were and nothing was typed among them
    pub fn unchanged(&self, start: usize, end: usize) -> Option<RangeInclusive<usize>> {
        let range = self.span(start, end)?;
        if range.end() - range.start() + 1 != end - start || range.clone().any(|i| !self.kept[i]) {
            return None;
        }
        Some(range)
    }

    /// Where the new text's characters are, from where the old text's are (`old`, one each): where
    /// the one they are or take the place of was, shared out along the line (down it, `vertical`)
    /// among those that take the place of the same one.
    pub fn places(&self, old: &[Option<BoxF>], vertical: bool) -> Vec<Option<BoxF>> {
        let len = self.new_len();
        let mut places: Vec<Option<BoxF>> = vec![None; len];
        let mut i = 0;
        while i < len {
            let origin = self.origin(i);
            let mut n = 1;
            while i + n < len && self.origin(i + n) == origin {
                n += 1;
            }
            if let Some(b) = origin.and_then(|o| old.get(o).copied().flatten()) {
                let nf = n as f32;
                for k in 0..n {
                    let (kf, k1) = (k as f32, (k + 1) as f32);
                    places[i + k] = Some(if vertical {
                        BoxF::new(b.left, b.top + b.height() * kf / nf, b.right, b.top + b.height() * k1 / nf)
                    } else {
                        BoxF::new(b.left + b.width() * kf / nf, b.top, b.left + b.width() * k1 / nf, b.bottom)
                    });
                }
            }
            i += n;
        }
        places
    }

    pub fn of(old: &str, new: &str) -> TextEdit {
        let o: Vec<char> = old.chars().collect();
        let w: Vec<char> = new.chars().collect();
        let mut prefix = 0;
        while prefix < o.len() && prefix < w.len() && o[prefix] == w[prefix] {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < o.len() - prefix && suffix < w.len() - prefix && o[o.len() - 1 - suffix] == w[w.len() - 1 - suffix] {
            suffix += 1;
        }
        // The characters the middles have in common, as pairs of old and new indices, in order
        let mut pairs: Vec<(usize, usize)> = (0..prefix).map(|i| (i, i)).collect();
        pairs.extend(common(&o, prefix, o.len() - suffix, &w, prefix, w.len() - suffix));
        for k in (1..=suffix).rev() {
            pairs.push((o.len() - k, w.len() - k));
        }
        pairs.push((o.len(), w.len()));
        let mut origins = vec![-1i64; w.len()];
        let mut kept = vec![false; w.len()];
        let mut old_at = 0usize;
        let mut new_at = 0usize;
        for (oi, ni) in pairs {
            // Between two kept characters: the new ones take the old ones' places, spread over them
            let replaced = oi - old_at;
            let typed = ni - new_at;
            for k in 0..typed {
                origins[new_at + k] = if replaced > 0 {
                    (old_at + k * replaced / typed) as i64
                } else if old_at > 0 {
                    old_at as i64 - 1
                } else if !o.is_empty() {
                    0
                } else {
                    -1
                };
            }
            if ni < w.len() {
                origins[ni] = oi as i64;
                kept[ni] = true;
            }
            old_at = oi + 1;
            new_at = ni + 1;
        }
        TextEdit {
            old: old.to_string(),
            new: new.to_string(),
            origins,
            kept,
        }
    }
}

/// The longest run of characters `a`'s `a_from` to `a_to` and `b`'s `b_from` to `b_to` have in common, in order, as index pairs
fn common(a: &[char], a_from: usize, a_to: usize, b: &[char], b_from: usize, b_to: usize) -> Vec<(usize, usize)> {
    let m = a_to - a_from;
    let n = b_to - b_from;
    if m == 0 || n == 0 || (m as i64) * (n as i64) > MAX_CELLS {
        return Vec::new();
    }
    // lengths[i][j]: how many of a's characters from i and b's from j have in common
    let mut lengths = vec![vec![0u32; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            lengths[i][j] = if a[a_from + i] == b[b_from + j] {
                lengths[i + 1][j + 1] + 1
            } else {
                lengths[i + 1][j].max(lengths[i][j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m && j < n {
        if a[a_from + i] == b[b_from + j] {
            pairs.push((a_from + i, b_from + j));
            i += 1;
            j += 1;
        } else if lengths[i + 1][j] >= lengths[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

#[cfg(test)]
#[path = "text_edit_tests.rs"]
mod tests;
