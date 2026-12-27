//! Char (code point) indices ↔ UTF-16 indices (Kotlin's `Char` indices).
//!
//! The port indexes text by char; files and data that leave the process (saved screens, the example
//! corpus…) keep Kotlin's UTF-16 indices, so they're converted when written and read (see
//! rust/PORTING.md). The two differ only after a char outside the BMP (𠮟, emoji), which takes two
//! UTF-16 units: text without one takes a fast path (indices stay as they are).
//!
//! Indices past the text's end go on one for one (a cursor after the end, a position in text the
//! file doesn't hold). A UTF-16 index between a surrogate pair's halves gives the char they make.

use std::ops::Range;

/// Whether every char of `s` is in the BMP (one UTF-16 unit each): only chars outside it take four
/// bytes in UTF-8, so no byte starts one.
#[inline]
pub fn is_bmp(s: &str) -> bool {
    s.bytes().all(|b| b < 0xF0)
}

/// Whether every char of `chars` is in the BMP
#[inline]
pub fn is_bmp_chars(chars: &[char]) -> bool {
    chars.iter().all(|&c| (c as u32) < 0x10000)
}

/// Kotlin's `length` of `s`: its UTF-16 units
pub fn utf16_len(s: &str) -> usize {
    s.chars().count() + s.bytes().filter(|&b| b >= 0xF0).count()
}

/// Kotlin's `length` of `chars`
pub fn utf16_len_chars(chars: &[char]) -> usize {
    chars.iter().map(|c| c.len_utf16()).sum()
}

/// The UTF-16 index of char index `i` in `s`
pub fn char_to_utf16(s: &str, i: usize) -> usize {
    if is_bmp(s) {
        return i;
    }
    let mut chars = 0;
    let mut units = 0;
    for c in s.chars() {
        if chars == i {
            return units;
        }
        chars += 1;
        units += c.len_utf16();
    }
    units + (i - chars)
}

/// The char index of UTF-16 index `u` in `s`
pub fn utf16_to_char(s: &str, u: usize) -> usize {
    if is_bmp(s) {
        return u;
    }
    let mut chars = 0;
    let mut units = 0;
    for c in s.chars() {
        let next = units + c.len_utf16();
        if next > u {
            return chars;
        }
        chars += 1;
        units = next;
    }
    chars + (u - units)
}

/// The UTF-16 index of char index `i` in `chars`
pub fn char_to_utf16_chars(chars: &[char], i: usize) -> usize {
    let n = i.min(chars.len());
    utf16_len_chars(&chars[..n]) + (i - n)
}

/// The char index of UTF-16 index `u` in `chars`
pub fn utf16_to_char_chars(chars: &[char], u: usize) -> usize {
    let mut units = 0;
    for (i, c) in chars.iter().enumerate() {
        let next = units + c.len_utf16();
        if next > u {
            return i;
        }
        units = next;
    }
    chars.len() + (u - units)
}

/// The UTF-16 range of the chars `range` of `s`
pub fn range_to_utf16(s: &str, range: Range<usize>) -> Range<usize> {
    Utf16Indices::new(s).range_to_utf16(range)
}

/// The char range of the UTF-16 range `range` of `s`
pub fn range_to_char(s: &str, range: Range<usize>) -> Range<usize> {
    Utf16Indices::new(s).range_to_char(range)
}

/// Converts many indices of one text: where its chars outside the BMP are, so each index takes a
/// binary search (nothing at all for text in the BMP).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Utf16Indices {
    /// The char indices of the chars outside the BMP, ascending
    wide: Vec<usize>,
}

impl Utf16Indices {
    pub fn new(s: &str) -> Self {
        if is_bmp(s) {
            return Self::default();
        }
        Self::from_iter(s.chars())
    }

    pub fn of_chars(chars: &[char]) -> Self {
        if is_bmp_chars(chars) {
            return Self::default();
        }
        Self::from_iter(chars.iter().copied())
    }

    fn from_iter(chars: impl Iterator<Item = char>) -> Self {
        Self {
            wide: chars.enumerate().filter(|(_, c)| (*c as u32) >= 0x10000).map(|(i, _)| i).collect(),
        }
    }

    /// Whether the text is all in the BMP, so indices are the same both ways
    pub fn is_bmp(&self) -> bool {
        self.wide.is_empty()
    }

    /// The UTF-16 index of char index `i`
    pub fn to_utf16(&self, i: usize) -> usize {
        if self.wide.is_empty() {
            return i;
        }
        i + self.wide.partition_point(|&w| w < i)
    }

    /// The char index of UTF-16 index `u`
    pub fn to_char(&self, u: usize) -> usize {
        if self.wide.is_empty() {
            return u;
        }
        // The j-th wide char starts at UTF-16 index wide[j] + j, which only grows
        let mut j = 0;
        let (mut lo, mut hi) = (0, self.wide.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.wide[mid] + mid < u {
                j = mid + 1;
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        u - j
    }

    /// The UTF-16 range of the chars `range`
    pub fn range_to_utf16(&self, range: Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    /// The char range of the UTF-16 range `range`; an end between a surrogate pair's halves takes
    /// in their char
    pub fn range_to_char(&self, range: Range<usize>) -> Range<usize> {
        let end = self.to_char(range.end);
        let end = if self.to_utf16(end) < range.end { end + 1 } else { end };
        self.to_char(range.start)..end
    }

    /// `items`, one per char of the text (more after its end), as Kotlin has them: one per UTF-16
    /// unit, an item of a char outside the BMP twice
    pub fn per_utf16_unit<T: Clone>(&self, items: &[T]) -> Vec<T> {
        if self.wide.is_empty() {
            return items.to_vec();
        }
        let mut out = Vec::with_capacity(items.len() + self.wide.len());
        let mut wide = self.wide.iter().peekable();
        for (i, item) in items.iter().enumerate() {
            out.push(item.clone());
            if wide.next_if_eq(&&i).is_some() {
                out.push(item.clone());
            }
        }
        out
    }

    /// `items`, one per UTF-16 unit of the text (more after its end), one per char: a char outside
    /// the BMP takes its first unit's
    pub fn per_char<T: Clone>(&self, items: &[T]) -> Vec<T> {
        if self.wide.is_empty() {
            return items.to_vec();
        }
        let mut out = Vec::with_capacity(items.len());
        let mut u = 0;
        let mut i = 0;
        let mut wide = self.wide.iter().peekable();
        while let Some(item) = items.get(u) {
            out.push(item.clone());
            u += if wide.next_if_eq(&&i).is_some() { 2 } else { 1 };
            i += 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "𠮟る😀a";

    #[test]
    fn bmp_text_keeps_its_indices() {
        assert!(is_bmp("日本語abc"));
        assert_eq!(5, char_to_utf16("日本語", 5));
        assert_eq!(2, utf16_to_char("日本語", 2));
        let indices = Utf16Indices::new("日本語");
        assert!(indices.is_bmp());
        assert_eq!(7, indices.to_utf16(7));
        assert_eq!(vec![1, 2, 3], indices.per_utf16_unit(&[1, 2, 3]));
    }

    #[test]
    fn chars_outside_the_bmp_take_two_units() {
        assert!(!is_bmp(TEXT));
        assert_eq!(6, utf16_len(TEXT));
        let chars: Vec<char> = TEXT.chars().collect();
        assert_eq!(6, utf16_len_chars(&chars));
        let indices = Utf16Indices::new(TEXT);
        assert_eq!(indices, Utf16Indices::of_chars(&chars));
        for (i, u) in [(0, 0), (1, 2), (2, 3), (3, 5), (4, 6), (6, 8)] {
            assert_eq!(u, char_to_utf16(TEXT, i), "{i}");
            assert_eq!(u, char_to_utf16_chars(&chars, i), "{i}");
            assert_eq!(u, indices.to_utf16(i), "{i}");
            assert_eq!(i, utf16_to_char(TEXT, u), "{u}");
            assert_eq!(i, utf16_to_char_chars(&chars, u), "{u}");
            assert_eq!(i, indices.to_char(u), "{u}");
        }
        // Between a pair's halves: its char
        assert_eq!(0, indices.to_char(1));
        assert_eq!(0, utf16_to_char(TEXT, 1));
        assert_eq!(2, indices.to_char(4));
        assert_eq!(2, utf16_to_char_chars(&chars, 4));
    }

    #[test]
    fn converts_ranges() {
        assert_eq!(2..5, range_to_utf16(TEXT, 1..3));
        assert_eq!(1..3, range_to_char(TEXT, 2..5));
        assert_eq!(0..1, range_to_char(TEXT, 0..1));
    }

    #[test]
    fn spreads_items_over_units_and_back() {
        let indices = Utf16Indices::new(TEXT);
        let per_char = ['A', 'B', 'C', 'D', 'E'];
        let per_unit = indices.per_utf16_unit(&per_char);
        assert_eq!(vec!['A', 'A', 'B', 'C', 'C', 'D', 'E'], per_unit);
        assert_eq!(per_char.to_vec(), indices.per_char(&per_unit));
        assert_eq!(vec!['A', 'B'], indices.per_char(&['A', 'x', 'B']));
    }
}
