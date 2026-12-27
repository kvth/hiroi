//! Port of the Kotlin core's `OcrCheck.kt`.
//!
//! Checks the app's boxes that don't say where their characters are against what OCR read in the
//! screenshot. Those are mostly what the app says to screen readers rather than text it draws:
//! Instagram has 「いいね！」の数は1621件です。… under a heart and 1,621, and labels its buttons and
//! the whole reel. A box OCR read the same text in (most of it: OCR misreads some characters) is
//! kept, where OCR read it, and with OCR's characters if it read exactly the box's text; one it
//! didn't isn't on screen. A field scrolled through text longer than it shows (a note in GitJournal,
//! a Flutter app) keeps the part OCR read ([shown_part]). A description of a picture (an Instagram
//! post's) has the text OCR reads in several places of it, but not where: it stays where it is,
//! marked as a description, and OCR's lines are boxes of their own over it ([describes]).

use indexmap::IndexSet;
use unicode_normalization::UnicodeNormalization;

use crate::japanese::japanese;
use crate::ocr_blocks;
use crate::paragraphs;
use crate::screen_source::BoxF;
use crate::screen_text::{ScreenBlock, char_len, is_letter_or_digit};

/// Kotlin's `OcrCheck.Result`. `boxes`: each app box as OCR has it: the same one, None (not on
/// screen) or the one placed where OCR read it; `used`: the OCR lines that placed one, which
/// aren't boxes of their own.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckResult {
    pub boxes: Vec<Option<ScreenBlock>>,
    pub used: IndexSet<usize>,
}

/// How tall furigana are at most, of the characters under them (they're about half)
const FURIGANA_SIZE: f64 = 0.7;

/// How much of OCR's line the app's boxes must say, as OCR misreads some characters
const SPELLED: f64 = 0.85;

/// How much of the two texts must be the same, of their length together
const SAME: f64 = 0.6;

/// How many letters OCR must read in a box for the part it shows to be found in its text
const MIN_SHOWN: usize = 8;

/// Whether `common` characters of two texts `a_len` and `b_len` long are too few to be the same
fn differ(common: usize, a_len: usize, b_len: usize) -> bool {
    ((2 * common) as f64) < SAME * (a_len + b_len) as f64
}

pub fn check(app: &[ScreenBlock], lines: &[ScreenBlock]) -> CheckResult {
    let mut used: IndexSet<usize> = IndexSet::new();
    let boxes = app
        .iter()
        .map(|b| {
            if b.ocr || b.characters.is_some() || !b.has_japanese() {
                return Some(b.clone());
            }
            let text = letters(&b.text);
            if text.is_empty() {
                return Some(b.clone());
            }
            let inside: Vec<usize> = (0..lines.len())
                .filter(|&i| {
                    let l = lines[i].bounds;
                    b.bounds.contains_point((l.left + l.right) / 2, (l.top + l.bottom) / 2)
                })
                .collect();
            let read = letters(&inside.iter().map(|&i| lines[i].text.as_str()).collect::<String>());
            let common = common_length(&text, &read);
            if differ(common, text.len(), read.len()) {
                let inside_lines: Vec<ScreenBlock> = inside.iter().map(|&i| lines[i].clone()).collect();
                let (shown, placed) = shown_part(b, &inside_lines)?;
                if describes(b, &inside, lines, paragraphs::split(&shown).len()) {
                    return Some(b.clone());
                }
                used.extend(placed.iter().map(|&p| inside[p]));
                return Some(shown);
            }
            // One that says more than what's drawn there (写真の説明：…), though that's one text
            let says_more = b.description && text.len() - common > 2 && (common as f64) < SPELLED * text.len() as f64;
            if says_more || describes(b, &inside, lines, 1) {
                return Some(b.clone());
            }
            used.extend(inside.iter().copied());
            let line = if inside.len() == 1 { Some(&lines[inside[0]]) } else { None };
            Some(match line {
                Some(line) if line.text == b.text.trim() => {
                    // OCR's text is the box's from its first character on
                    let len = char_len(&line.text);
                    let selection = b.selection.as_ref().and_then(|s| {
                        let first = s.start().checked_sub(b.text_offset)?;
                        let last = s.end().checked_sub(b.text_offset)?;
                        (last < len).then_some(first..=last)
                    });
                    ScreenBlock {
                        characters: line.characters.clone(),
                        selection,
                        ..ScreenBlock::new(line.text.clone(), line.bounds)
                    }
                }
                _ => {
                    let bounds = inside.iter().map(|&i| lines[i].bounds).reduce(|a, c| a.union(&c)).unwrap();
                    ScreenBlock {
                        text_offset: b.text_offset,
                        selection: b.selection.clone(),
                        ..ScreenBlock::new(b.text.clone(), bounds)
                    }
                }
            })
        })
        .collect();
    CheckResult { boxes, used }
}

/// Whether `b` is a description of what's in it rather than text drawn there: it's one the app
/// gives for screen readers, and OCR's lines `inside` it (of `lines`), their furigana aside, are
/// in more blocks than the `paragraphs` its text has. A label's (表示を増やす) are in one.
fn describes(b: &ScreenBlock, inside: &[usize], lines: &[ScreenBlock], paragraphs: usize) -> bool {
    b.description && {
        let read: Vec<ScreenBlock> = inside
            .iter()
            .map(|&i| &lines[i])
            .filter(|line| !is_furigana(line, lines))
            .cloned()
            .collect();
        ocr_blocks::group(&read).len() > paragraphs
    }
}

/// The part of `b`'s text OCR read on screen, in `lines` (those whose middle is in it), if the
/// box has much more: a field scrolled through a note, whose text is all of it. Where the
/// read lines are in it is found first ([find]); each line, top to bottom, is then found in
/// that stretch, and where OCR read a character is where the box's character there is, even
/// one it misread (購く for 轟く). The part is the whole lines of the box's text those are in;
/// the lines OCR read that aren't in it stay OCR's. None if OCR didn't read enough of it
/// ([MIN_SHOWN] letters, [SAME] of the stretch), as a short line can be found anywhere in a
/// long text. Also the indices in `lines` of those found.
fn shown_part(b: &ScreenBlock, lines: &[ScreenBlock]) -> Option<(ScreenBlock, Vec<usize>)> {
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&i| (lines[i].bounds.top, lines[i].bounds.left));
    let read: Vec<char> = order.iter().flat_map(|&i| letters(&lines[i].text)).collect();
    if read.len() < MIN_SHOWN {
        return None;
    }
    let text = Letters::new(&b.text);
    let (from, to) = find(&read, &text.letters);
    let stretch = &text.letters[from..to];
    if differ(common_length(&read, stretch), read.len(), stretch.len()) {
        return None;
    }
    let box_text: Vec<char> = b.text.chars().collect();
    let mut characters: Vec<Option<BoxF>> = vec![None; box_text.len()];
    let mut placed: Vec<usize> = Vec::new();
    let mut at = from;
    let mut first: Option<usize> = None;
    let mut last = 0usize;
    for &i in &order {
        let line = &lines[i];
        let letters = Letters::new(&line.text);
        if letters.letters.is_empty() {
            continue;
        }
        let pairs = align(&letters.letters, &text.letters[at..to]);
        let (Some(&(_, first_t)), Some(&(_, last_t))) = (pairs.first(), pairs.last()) else {
            continue;
        };
        let same = pairs.iter().filter(|&&(l, t)| letters.letters[l] == text.letters[at + t]).count();
        let length = last_t - first_t + 1;
        // Within the stretch, half its letters are enough: a short line OCR misread one of (購く)
        if 2 * same < letters.letters.len() || length > 2 * letters.letters.len() {
            continue;
        }
        for &(l, t) in &pairs {
            characters[text.at[at + t]] = line
                .characters
                .as_ref()
                .and_then(|c| c.get(line.text_offset + letters.at[l]).copied().flatten());
        }
        if first.is_none() {
            first = Some(text.at[at + first_t]);
        }
        last = text.at[at + last_t];
        at += last_t + 1;
        placed.push(i);
    }
    let first = first?;
    // Its whole lines, trimmed
    let mut start = box_text[..=first].iter().rposition(|&c| c == '\n').map_or(0, |p| p + 1);
    let mut end = box_text[last..]
        .iter()
        .position(|&c| c == '\n')
        .map_or(box_text.len(), |p| last + p);
    while box_text[start].is_whitespace() {
        start += 1;
    }
    while box_text[end - 1].is_whitespace() {
        end -= 1;
    }
    let offset = b.text_offset;
    let bounds = placed.iter().map(|&p| lines[p].bounds).reduce(|a, c| a.union(&c)).unwrap();
    let mut all_characters: Vec<Option<BoxF>> = vec![None; offset];
    all_characters.extend_from_slice(&characters[..end]);
    Some((
        ScreenBlock {
            characters: Some(all_characters),
            text_offset: offset + start,
            selection: b.selection.clone(),
            cursor: b.cursor,
            ..ScreenBlock::new(box_text[start..end].iter().collect::<String>(), bounds)
        },
        placed,
    ))
}

/// `text`'s letters ([letters]) and where each is in it (`at`)
struct Letters {
    letters: Vec<char>,
    at: Vec<usize>,
}

impl Letters {
    fn new(text: &str) -> Self {
        let mut letters = Vec::new();
        let mut at = Vec::new();
        for (i, c) in text.chars().enumerate() {
            for n in letters_of(std::iter::once(c)) {
                letters.push(n);
                at.push(i);
            }
        }
        Letters { letters, at }
    }
}

/// Where in `text` `part` is, give or take what OCR misreads: the start and end (exclusive) of
/// the stretch that takes the fewest characters changed, left out or added to be `part`.
/// Kept to two rows, as `text` may be a long note.
fn find(part: &[char], text: &[char]) -> (usize, usize) {
    let mut cost: Vec<usize> = vec![0; text.len() + 1];
    let mut start: Vec<usize> = (0..=text.len()).collect();
    let mut next_cost: Vec<usize> = vec![0; text.len() + 1];
    let mut next_start: Vec<usize> = vec![0; text.len() + 1];
    for (i, &p) in part.iter().enumerate() {
        next_cost[0] = i + 1;
        next_start[0] = 0;
        for (j, &t) in text.iter().enumerate() {
            let changed = cost[j] + usize::from(p != t);
            let left_out = cost[j + 1] + 1;
            let added = next_cost[j] + 1;
            let least = changed.min(left_out).min(added);
            if least == changed {
                next_cost[j + 1] = changed;
                next_start[j + 1] = start[j];
            } else if least == left_out {
                next_cost[j + 1] = left_out;
                next_start[j + 1] = start[j + 1];
            } else {
                next_cost[j + 1] = added;
                next_start[j + 1] = next_start[j];
            }
        }
        std::mem::swap(&mut cost, &mut next_cost);
        std::mem::swap(&mut start, &mut next_start);
    }
    let end = first_min(&cost);
    (start[end], end)
}

/// The index of the first of the least of `values`, as Kotlin's `indices.minBy`
fn first_min(values: &[usize]) -> usize {
    let mut best = 0;
    for (i, &v) in values.iter().enumerate() {
        if v < values[best] {
            best = i;
        }
    }
    best
}

/// `part`'s characters paired with those of `text` they are, in the stretch of `text` that's
/// most like it ([find]): the same character, or the one OCR misread there. Empty if none are.
fn align(part: &[char], text: &[char]) -> Vec<(usize, usize)> {
    let mut cost = vec![vec![0usize; text.len() + 1]; part.len() + 1];
    for (i, row) in cost.iter_mut().enumerate() {
        row[0] = i;
    }
    for i in 1..=part.len() {
        for j in 1..=text.len() {
            cost[i][j] = (cost[i - 1][j - 1] + usize::from(part[i - 1] != text[j - 1]))
                .min(cost[i - 1][j] + 1)
                .min(cost[i][j - 1] + 1);
        }
    }
    let mut j = first_min(&cost[part.len()]);
    let mut i = part.len();
    let mut pairs = Vec::new();
    while i > 0 && j > 0 {
        if cost[i][j] == cost[i - 1][j - 1] + usize::from(part[i - 1] != text[j - 1]) {
            pairs.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if cost[i][j] == cost[i - 1][j] + 1 {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    pairs.reverse();
    pairs
}

/// Whether OCR's `line` is furigana over text of `others` (the app's boxes, OCR's other
/// lines), not text of its own: kana only, right over kanji of one of them (or on their right,
/// in a column of vertical text), and either how the app says they're read (a web page's
/// <ruby>, which OCR reads as lines of their own: あな over 穴) or at most [FURIGANA_SIZE] as
/// tall (as wide, beside a column) as they are. `line` may be one of `others` (by reference),
/// which is passed over.
pub fn is_furigana(line: &ScreenBlock, others: &[ScreenBlock]) -> bool {
    let text: String = letters(&line.text).into_iter().collect();
    if text.is_empty() || !japanese::is_kana_only(&text) {
        return false;
    }
    let b = line.bounds;
    let column = b.height() >= b.width();
    let (left, right, top, bottom) = (b.left as f32, b.right as f32, b.top as f32, b.bottom as f32);
    let (width, height) = (b.width() as f32, b.height() as f32);
    for other in others {
        if std::ptr::eq(other, line) {
            continue;
        }
        let Some(characters) = &other.characters else { continue };
        let other_text: Vec<char> = other.text.chars().collect();
        let kanji_at = |i: usize| -> Option<BoxF> {
            let c = characters.get(other.text_offset + i).copied().flatten()?;
            japanese::is_kanji(other_text[i]).then_some(c)
        };
        // Across from it and reaching well below it, from at most its height under it: a
        // <ruby>'s box has its furigana in it (穴's [320, 1563, 367, 1642] around あな's
        // [325, 1570, 360, 1588]), a picture's kanji start under them
        let under: Vec<usize> = (0..other_text.len())
            .filter(|&i| {
                kanji_at(i).is_some_and(|c| {
                    c.center_x() >= left
                        && c.center_x() <= right
                        && c.bottom >= bottom + height / 2.0
                        && c.top <= (b.bottom + b.height()) as f32
                })
            })
            .collect();
        // In a column, the same on their left: furigana are on the right of vertical text
        let beside: Vec<usize> = if !under.is_empty() || !column {
            Vec::new()
        } else {
            (0..other_text.len())
                .filter(|&i| {
                    kanji_at(i).is_some_and(|c| {
                        c.center_y() >= top
                            && c.center_y() <= bottom
                            && c.left <= left - width / 2.0
                            && c.right >= (b.left - b.width()) as f32
                    })
                })
                .collect()
        };
        let kanji = if under.is_empty() { &beside } else { &under };
        if kanji.is_empty() {
            continue;
        }
        let readings: String = other
            .rubies
            .iter()
            .filter(|r| kanji.iter().any(|k| (r.start..r.end).contains(k)))
            .map(|r| r.reading.as_str())
            .collect();
        if !readings.is_empty() {
            let readings: String = letters(&readings).into_iter().collect();
            if japanese::to_hiragana(&readings) == japanese::to_hiragana(&text) {
                return true;
            }
        }
        let mut sizes: Vec<f32> = kanji
            .iter()
            .map(|&k| {
                let c = characters[other.text_offset + k].unwrap();
                if under.is_empty() { c.width() } else { c.height() }
            })
            .collect();
        sizes.sort_by(f32::total_cmp);
        let size = f64::from(sizes[kanji.len() / 2]);
        let extent = if under.is_empty() { b.width() } else { b.height() };
        if f64::from(extent) <= size * FURIGANA_SIZE {
            return true;
        }
    }
    false
}

/// Whether the app's boxes across OCR's `line` have its text between them, in their order:
/// a web page's line the app gives in pieces ("See also" and a link 穴が開く), and without
/// where their characters are (the assistant's). Only boxes about a line tall count, and
/// only if they say little more: a picture's description says a lot, and its text must count.
pub fn spelled_out(line: &ScreenBlock, app: &[ScreenBlock]) -> bool {
    let text = letters(&line.text);
    if text.is_empty() {
        return false;
    }
    let b = line.bounds;
    let mut across: Vec<&ScreenBlock> = app
        .iter()
        .filter(|other| {
            let o = other.bounds;
            // On the same line: at least half of the line's height
            o.intersects(&b) && o.height() <= b.height() * 3 && (o.bottom.min(b.bottom) - o.top.max(b.top)) * 2 >= b.height()
        })
        .collect();
    if across.is_empty() {
        return false;
    }
    across.sort_by_key(|o| o.bounds.left);
    let said = letters(&across.iter().map(|o| o.text.as_str()).collect::<String>());
    said.len() <= text.len() * 3 && common_length(&text, &said) as f64 >= SPELLED * text.len() as f64
}

/// Whether OCR's `line` is a line in Latin script with a symbol read as one kana: a list's ○
/// as る (る 5-dan intransitive), an icon as ロ. It's no Japanese.
pub fn is_misread_symbol(line: &ScreenBlock) -> bool {
    let text = letters(&line.text);
    let japanese: String = text.iter().filter(|&&c| japanese::is_japanese(c)).collect();
    japanese.chars().count() == 1 && japanese::is_kana_only(&japanese) && text.iter().filter(|c| c.is_ascii_alphabetic()).count() >= 3
}

/// The letters and digits, full-width forms as their usual ones (！ as !, ５ as 5): punctuation is what OCR reads worst
fn letters(text: &str) -> Vec<char> {
    letters_of(text.chars())
}

fn letters_of(text: impl Iterator<Item = char>) -> Vec<char> {
    text.nfkc().filter(|&c| is_letter_or_digit(c)).collect()
}

/// How long the longest sequence of characters both have in that order is
fn common_length(a: &[char], b: &[char]) -> usize {
    let mut previous = vec![0usize; b.len() + 1];
    let mut row = vec![0usize; b.len() + 1];
    for &x in a {
        for (j, &y) in b.iter().enumerate() {
            row[j + 1] = if x == y { previous[j] + 1 } else { previous[j + 1].max(row[j]) };
        }
        std::mem::swap(&mut previous, &mut row);
    }
    previous[b.len()]
}

#[cfg(test)]
#[path = "ocr_check_tests.rs"]
mod tests;
