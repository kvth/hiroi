//! Port of the Kotlin core's `OcrBlocks.kt`.
//!
//! OCR's lines put together into the blocks they're lines of, as an app's text is: a speech
//! bubble's columns into one box, read from right to left, and a paragraph's rows into one, read
//! from the top, so a sentence runs on from one line to the next (a word across them is found,
//! and a card's sentence is the whole bubble). OCR reads each column or row on its own, and its
//! detector may cut one in pieces at a wide gap (after 、 or ー), which go back together first.
//!
//! Lines are put together only where they look like one block's: the same size of text (not
//! furigana beside its column, at half the size), the same direction, close together (a bubble's
//! columns are less than a character apart, paragraphs and bubbles further, and a row isn't the
//! next one's past an empty line, as in a note) and lined up (a bubble's columns start at the
//! same height or are centred, a wrapped paragraph's rows start at the same place or are
//! centred), turned alike (a sign photographed at a slant) and in alike colours (a sign's lines
//! in blue and in red are two).

use indexmap::IndexMap;

use crate::japanese::japanese::is_japanese;
use crate::ocr::paddle_ocr::OcrLine;
use crate::ocr_check;
use crate::screen_source::BoxF;
use crate::screen_text::{ScreenBlock, TextLook, is_letter_or_digit};
use crate::text_index::utf16_len;

/// The text of a picture read with OCR alone, with no app's text to go by (the desktop's
/// screens, a picture opened): its Japanese lines, not furigana over or beside others
/// ([ocr_check::is_furigana]) nor a Latin line with a symbol read as kana
/// ([ocr_check::is_misread_symbol]), put together into blocks.
pub fn of_picture(lines: &[OcrLine]) -> Vec<ScreenBlock> {
    let blocks: Vec<ScreenBlock> = lines.iter().map(screen_block).collect();
    group(
        &blocks
            .iter()
            .filter(|b| b.has_japanese() && !ocr_check::is_misread_symbol(b) && !ocr_check::is_furigana(b, &blocks))
            .cloned()
            .collect::<Vec<_>>(),
    )
}

pub fn group(lines: &[ScreenBlock]) -> Vec<ScreenBlock> {
    if lines.len() < 2 {
        return lines.to_vec();
    }
    let pieces: Vec<Line> = lines.iter().map(|l| Line::new(vec![l.clone()])).collect();
    let whole: Vec<Line> = connect(&pieces, continues)
        .into_iter()
        .map(|mut group| {
            group.sort_by(|a, b| {
                let key = |l: &Line| if l.vertical == Some(true) { l.r#box.top } else { l.r#box.left };
                key(a).total_cmp(&key(b))
            });
            Line::new(group.into_iter().flat_map(|l| l.pieces.iter().cloned()).collect())
        })
        .collect();
    connect(&whole, reads_on)
        .into_iter()
        .map(|mut group| {
            let vertical = group.iter().find_map(|l| l.vertical).unwrap_or(false);
            group.sort_by(|a, b| {
                let key = |l: &Line| if vertical { -l.r#box.center_x() } else { l.r#box.center_y() };
                key(a).total_cmp(&key(b))
            });
            join(&group.iter().flat_map(|l| l.pieces.iter()).collect::<Vec<_>>())
        })
        .collect()
}

/// A line OCR read as a box of text read from the screenshot
pub fn screen_block(line: &OcrLine) -> ScreenBlock {
    ScreenBlock {
        characters: Some(line.characters.clone()),
        ocr: true,
        look: line.look.clone(),
        ..ScreenBlock::new(line.text.clone(), line.bounds)
    }
}

/// A line of text and its `pieces` as OCR read them, in reading order: `vertical` if a column,
/// None if it can't tell (a single character); `size` a character's, `thickness` the line's
/// across (its box's, as OCR grew it around the text).
struct Line {
    pieces: Vec<ScreenBlock>,
    r#box: BoxF,
    vertical: Option<bool>,
    thickness: f32,
    size: f32,
    /// A Japanese character's size, as wide as it's tall: the middle one's, even of one or two
    /// (OCR grows a row's box around its text, so 轟く's thickness is half as much again), None
    /// if it has none.
    japanese_size: Option<f32>,
    /// How far its rows or columns are turned ([TextLook::angle]), if it has enough characters to say
    slant: Option<f32>,
    /// How its text looks ([TextLook]), if OCR said
    look: Option<TextLook>,
}

impl Line {
    fn new(pieces: Vec<ScreenBlock>) -> Line {
        let r#box = pieces
            .iter()
            .map(|p| p.bounds.to_box_f())
            .reduce(|a, b| BoxF::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom)))
            .expect("a piece");
        let characters: Vec<BoxF> = pieces.iter().flat_map(|p| p.characters.iter().flatten().flatten().copied()).collect();
        let vertical = if characters.len() >= 2 {
            let (first, last) = (characters[0], characters[characters.len() - 1]);
            Some((last.center_y() - first.center_y()).abs() > (last.center_x() - first.center_x()).abs())
        } else if pieces.iter().map(|p| p.text.chars().filter(|c| !c.is_whitespace()).count()).sum::<usize>() >= 2 {
            Some(r#box.height() > r#box.width())
        } else {
            None
        };
        let thickness = match vertical {
            Some(true) => r#box.width(),
            Some(false) => r#box.height(),
            None => r#box.width().min(r#box.height()),
        };
        let mut sizes: Vec<f32> = characters.iter().map(|c| c.width().min(c.height())).collect();
        sizes.sort_by(f32::total_cmp);
        let size = sizes.get(characters.len() / 2).copied().filter(|_| characters.len() >= 3).unwrap_or(thickness * 0.8);
        let mut japanese: Vec<f32> = pieces
            .iter()
            .flat_map(|piece| {
                piece.text.chars().enumerate().filter(|&(_, c)| is_japanese(c)).filter_map(|(i, _)| {
                    piece.characters.as_ref().and_then(|cs| cs.get(piece.text_offset + i).copied().flatten())
                })
            })
            .map(|c| c.width().min(c.height()))
            .collect();
        japanese.sort_by(f32::total_cmp);
        let japanese_size = japanese.get(japanese.len() / 2).copied();
        let look = pieces.iter().find_map(|p| p.look.clone());
        let slant = look.as_ref().map(|l| l.angle).filter(|_| characters.len() >= 3);
        Line { pieces, r#box, vertical, thickness, size, japanese_size, slant, look }
    }
}

/// `lines` in groups: those that `linked` links, directly or through others, in a group, in the order they came
fn connect(lines: &[Line], linked: fn(&Line, &Line) -> bool) -> Vec<Vec<&Line>> {
    let mut parent: Vec<usize> = (0..lines.len()).collect();
    fn root(parent: &[usize], i: usize) -> usize {
        let mut r = i;
        while parent[r] != r {
            r = parent[r];
        }
        r
    }
    for i in 0..lines.len() {
        for j in 0..lines.len() {
            if i != j && root(&parent, i) != root(&parent, j) && linked(&lines[i], &lines[j]) {
                let (ri, rj) = (root(&parent, i), root(&parent, j));
                parent[rj] = ri;
            }
        }
    }
    let mut groups: IndexMap<usize, Vec<&Line>> = IndexMap::new();
    for (i, line) in lines.iter().enumerate() {
        groups.entry(root(&parent, i)).or_default().push(line);
    }
    groups.into_values().collect()
}

/// The direction `a` and `b` are both in, if they can be one block's; None if they can't. Their
/// text is the same size if their characters are or their lines are as thick: a short line's
/// characters say little (した。's 。 is narrow), and a line's box can be wider than its text
/// (……やっぱり、's).
fn direction(a: &Line, b: &Line) -> Option<bool> {
    if let (Some(va), Some(vb)) = (a.vertical, b.vertical)
        && va != vb
    {
        return None;
    }
    if let (Some(sa), Some(sb)) = (a.slant, b.slant)
        && (sa - sb).abs() > SAME_SLANT
    {
        return None;
    }
    if let (Some(la), Some(lb)) = (&a.look, &b.look)
        && !alike(la, lb)
    {
        return None;
    }
    let ratio = |x: f32, y: f32| x.max(y) / 1f32.max(x.min(y));
    if ratio(a.size, b.size).min(ratio(a.thickness, b.thickness)) > SAME_SIZE {
        return None;
    }
    a.vertical.or(b.vertical)
}

/// Whether `b` is the rest of `a`'s line, which OCR's detector cut there: just after it, along the same line
fn continues(a: &Line, b: &Line) -> bool {
    let Some(vertical) = direction(a, b) else { return false };
    let size = a.size.max(b.size);
    let (ab, bb) = (&a.r#box, &b.r#box);
    if vertical {
        overlap(ab.left, ab.right, bb.left, bb.right) >= ab.width().min(bb.width()) * ALONG
            && bb.top >= ab.top + size / 2.0
            && bb.top - ab.bottom <= size * PIECE_GAP
    } else {
        overlap(ab.top, ab.bottom, bb.top, bb.bottom) >= ab.height().min(bb.height()) * ALONG
            && bb.left >= ab.left + size / 2.0
            && bb.left - ab.right <= size * PIECE_GAP
    }
}

/// Whether `b` is the line after `a` in a block: the next column, left of it, or the next row,
/// under it, at most [LINE_GAP] characters away, beside it for at least half the shorter one,
/// and starting where it starts or centred on it. A row's middle is at most [ROW_PITCH]
/// characters below the one before's, its Japanese characters' if it has any: OCR's boxes are
/// grown around their rows, so a row past an empty line can be less than [LINE_GAP] from the
/// one before (a note's lines in GitJournal). A bubble's columns can be further apart.
fn reads_on(a: &Line, b: &Line) -> bool {
    let Some(vertical) = direction(a, b) else { return false };
    let size = a.size.max(b.size);
    let (ab, bb) = (&a.r#box, &b.r#box);
    if vertical {
        bb.center_x() <= ab.center_x() - size / 2.0
            && ab.left - bb.right <= size * LINE_GAP
            && overlap(ab.top, ab.bottom, bb.top, bb.bottom) >= ab.height().min(bb.height()) / 2.0
            && ((ab.top - bb.top).abs() <= size * ALIGNED || (ab.center_y() - bb.center_y()).abs() <= size * CENTRED)
    } else {
        let pitch = match (a.japanese_size, b.japanese_size) {
            (Some(x), Some(y)) => x.max(y),
            (Some(x), None) | (None, Some(x)) => x,
            (None, None) => a.thickness.max(b.thickness) * 0.8,
        };
        bb.center_y() >= ab.center_y() + size / 2.0
            && bb.top - ab.bottom <= size * LINE_GAP
            && bb.center_y() - ab.center_y() <= pitch * ROW_PITCH
            && overlap(ab.left, ab.right, bb.left, bb.right) >= ab.width().min(bb.width()) / 2.0
            && (((ab.left - bb.left).abs() <= size * ALIGNED && ab.right >= bb.right - size * ALIGNED)
                || (ab.center_x() - bb.center_x()).abs() <= size * CENTRED)
    }
}

/// Whether two lines' text looks like one block's: in alike colours, outlined or not alike
fn alike(a: &TextLook, b: &TextLook) -> bool {
    let distance = ((0..3)
        .map(|k| {
            let d = ((a.ink >> (8 * k)) & 0xff) - ((b.ink >> (8 * k)) & 0xff);
            d * d
        })
        .sum::<i32>() as f64)
        .sqrt();
    distance <= SAME_INK && a.outline.is_none() == b.outline.is_none()
}

fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    0f32.max(a1.min(b1) - a0.max(b0))
}

/// `lines` as one block, in that order: a space only between two words in Latin script, never inside Japanese
fn join(lines: &[&ScreenBlock]) -> ScreenBlock {
    if lines.len() == 1 {
        return lines[0].clone();
    }
    let mut text = String::new();
    let mut characters: Vec<Option<BoxF>> = Vec::new();
    let mut glyphs: Vec<Option<BoxF>> = Vec::new();
    let mut alternatives: Vec<Vec<String>> = Vec::new();
    let mut bounds = lines[0].bounds;
    for line in lines {
        let Some(first) = line.text.chars().next() else { continue };
        if let Some(last) = text.chars().next_back()
            && is_letter_or_digit(last)
            && is_letter_or_digit(first)
            && !is_japanese(last)
            && !is_japanese(first)
        {
            text.push(' ');
            characters.push(None);
            glyphs.push(None);
            alternatives.push(Vec::new());
        }
        text.push_str(&line.text);
        for i in 0..line.text.chars().count() {
            let at = line.text_offset + i;
            characters.push(line.characters.as_ref().and_then(|c| c.get(at).copied().flatten()));
            glyphs.push(line.look.as_ref().and_then(|l| l.glyphs.get(at).copied().flatten()));
            alternatives.push(line.look.as_ref().and_then(|l| l.alternatives.get(at).cloned()).unwrap_or_default());
        }
        bounds = bounds.union(&line.bounds);
    }
    // The colours of the line with the most text: a block's lines are alike (Kotlin's maxByOrNull: the first of the longest)
    let mut longest: Option<&ScreenBlock> = None;
    for line in lines.iter().filter(|l| l.look.is_some()) {
        if longest.is_none_or(|l| utf16_len(&line.text) > utf16_len(&l.text)) {
            longest = Some(line);
        }
    }
    let look = longest.and_then(|l| l.look.clone()).map(|look| TextLook { glyphs, alternatives, ..look });
    ScreenBlock {
        characters: Some(characters),
        ocr: lines.iter().all(|l| l.ocr),
        look,
        ..ScreenBlock::new(text, bounds)
    }
}

/// How far one line's colour may be from another's of the same block (red, green and blue as a distance)
const SAME_INK: f64 = 75.0;

/// How many degrees one line may be turned from another of the same block
const SAME_SLANT: f32 = 5.0;

/// How many times thicker one line may be than another of the same block
const SAME_SIZE: f32 = 1.4;
/// How much of the thinner one two pieces of a line overlap across it
const ALONG: f32 = 0.6;
/// How far apart, in characters, two pieces of one line can be
const PIECE_GAP: f32 = 0.5;
/// How far apart, in characters, two lines of one block can be
const LINE_GAP: f32 = 1.2;
/// How far, in characters, the middle of a block's row may be from the one before's: 1.7 on a page set wide apart, 2.4 past an empty line in a note
const ROW_PITCH: f32 = 2.2;
/// How far, in characters, two lines of one block may start from each other
const ALIGNED: f32 = 1.5;
/// How far, in characters, the middles of two centred lines of one block may be from each other
const CENTRED: f32 = 0.75;

#[cfg(test)]
#[path = "ocr_blocks_tests.rs"]
mod tests;
