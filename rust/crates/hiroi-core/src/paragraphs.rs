//! Port of the Kotlin core's `Paragraphs.kt`.
//!
//! An app's box of several paragraphs as a box per paragraph: an article, a chapter of a web novel,
//! a notice with a list in it, which an app gives as one view's text. A paragraph starts where the
//! text has a line break ([starts]): after an empty line; at a line indented with a full-width
//! space, as a novel's paragraphs are; in a text of three lines or more, at a line of dialogue
//! (「…」 on a line of its own, as a novel sets it) or the line after one, after a sentence's
//! end; and at each item of a list of two or more (・, ①, 1., (1)…). A subtitle's or a label's
//! lines stay one box, as do a box OCR read (its block's lines are a speech bubble's) and the
//! field being typed in.
//!
//! Only a box that knows where its characters are is split: each paragraph is a box around its
//! own characters. A paragraph none of whose characters are on screen (scrolled off, under the
//! status bar) is left out, as is one without Japanese.

use std::sync::LazyLock;

use regex::Regex;

use crate::page_markup::PageLink;
use crate::ruby::Ruby;
use crate::screen_source::{Box, BoxF};
use crate::screen_text::{ScreenBlock, is_blank, is_digit};

const LINE_BREAKS: [char; 3] = ['\n', '\u{2028}', '\u{2029}'];
const SENTENCE_ENDS: &str = "。．！？!?」』…‥";
const BULLETS: &str = "・•●○◦◎■□◆◇▪▫▶▷►※★☆✓✔";
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]{1,3}[.．)）]|[(（][0-9]{1,3}[)）])").unwrap());

/// `block` as a box per paragraph; as it is if it's one, or if it can't be split
pub fn split(block: &ScreenBlock) -> Vec<ScreenBlock> {
    if block.ocr || block.cursor.is_some() {
        return vec![block.clone()];
    }
    let Some(characters) = &block.characters else {
        return vec![block.clone()];
    };
    let text: Vec<char> = block.text.chars().collect();
    let starts = starts(&block.text);
    if starts.is_empty() {
        return vec![block.clone()];
    }
    let offset = block.text_offset;
    let froms = std::iter::once(0).chain(starts.iter().copied());
    let ends = starts.iter().copied().chain(std::iter::once(text.len()));
    let pieces: Vec<ScreenBlock> = froms
        .zip(ends)
        .filter_map(|(from, to)| {
            // Without the line breaks and indentation around it
            let mut start = from;
            let mut end = to;
            while start < end && text[start].is_whitespace() {
                start += 1;
            }
            while end > start && text[end - 1].is_whitespace() {
                end -= 1;
            }
            if start == end {
                return None;
            }
            // The source text's characters start..end, as Kotlin's `first until last + 1`
            let (first, last) = (offset + start, offset + end - 1);
            let source = first..=last;
            // Not a line break's: Chrome gives it the whole element's box
            let shown: Vec<BoxF> = source
                .clone()
                .filter(|&i| !text[i - offset].is_whitespace())
                .filter_map(|i| characters.get(i).copied().flatten())
                .collect();
            let bounds = around(&shown).and_then(|b| inside(&b, &block.bounds))?;
            Some(ScreenBlock {
                text: text[start..end].iter().collect(),
                bounds,
                characters: Some(source.clone().map(|i| characters.get(i).copied().flatten()).collect()),
                text_offset: 0,
                selection: block
                    .selection
                    .as_ref()
                    .filter(|s| source.contains(s.start()))
                    .map(|s| s.start() - first..=(*s.end()).min(last) - first),
                rubies: block
                    .rubies
                    .iter()
                    .filter(|r| r.start >= first && r.end <= last + 1)
                    .map(|r| Ruby::new(r.start - first, r.end - first, r.reading.clone()))
                    .collect(),
                links: block
                    .links
                    .iter()
                    .filter(|l| l.start <= last && l.end > first)
                    .map(|l| PageLink::new(l.start.max(first) - first, l.end.min(last + 1) - first, l.url.clone()))
                    .collect(),
                ..block.clone()
            })
        })
        .collect();
    let japanese: Vec<ScreenBlock> = pieces.into_iter().filter(ScreenBlock::has_japanese).collect();
    if japanese.is_empty() { vec![block.clone()] } else { japanese }
}

/// Where in `text` paragraphs start after the first: at the first character of their line (char indices)
pub(crate) fn starts(text: &str) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let lines = lines(&chars);
    if lines.len() < 2 {
        return Vec::new();
    }
    let line_text = |(from, to): (usize, usize)| -> String { chars[from..to].iter().collect() };
    let shown: Vec<String> = lines.iter().map(|&l| line_text(l)).filter(|l| !is_blank(l)).collect();
    let long = shown.len() >= 3;
    let items = shown.iter().filter(|l| is_item(l)).count() >= 2;
    let mut starts = Vec::new();
    for i in 1..lines.len() {
        let line = line_text(lines[i]);
        if is_blank(&line) {
            continue;
        }
        let before = line_text(lines[i - 1]);
        let start = is_blank(&before)
            || line.starts_with('　')
            || (long && ends_sentence(&before) && (is_dialogue(&line) || is_dialogue(&before)))
            || (items && is_item(&line));
        if start {
            starts.push(lines[i].0);
        }
    }
    starts
}

/// Each line of `text`: where it starts and ends, without its line break
fn lines(text: &[char]) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut from = 0;
    for i in 0..text.len() {
        if LINE_BREAKS.contains(&text[i]) {
            lines.push((
                from,
                if text[i] == '\n' && i > from && text[i - 1] == '\r' {
                    i - 1
                } else {
                    i
                },
            ));
            from = i + 1;
        }
    }
    lines.push((from, text.len()));
    lines
}

/// A line of dialogue: in 「」 or 『』
fn is_dialogue(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('「') || t.starts_with('『')
}

/// Whether `line` ends where a sentence does: 。, ！, ？, …, or a quote closed
fn ends_sentence(line: &str) -> bool {
    line.trim_end().chars().next_back().is_some_and(|c| SENTENCE_ENDS.contains(c))
}

/// A list's item: a bullet (・, ※), a circled number, or a number and a full stop or bracket (1., 2）, (3))
pub(crate) fn is_item(line: &str) -> bool {
    item_mark(line).is_some()
}

/// A list item's mark at the start of `line` ([is_item]): how many characters it takes, with the
/// space before it, and its kind (the bullet, ① for a circled number, 1 for a number); None if
/// `line` isn't an item
pub(crate) fn item_mark(line: &str) -> Option<(usize, char)> {
    let indent = line.chars().take_while(|c| c.is_whitespace()).count();
    let text: Vec<char> = line.trim_start().chars().collect();
    let &first = text.first()?;
    if BULLETS.contains(first) {
        return (text.len() > 1).then_some((indent + 1, first));
    }
    if matches!(first, '①'..='⑳' | '⑴'..='⒇' | '❶'..='❿') {
        return (text.len() > 1).then_some((indent + 1, '①'));
    }
    if "-*+".contains(first) {
        return (text.len() > 2 && text[1] == ' ').then_some((indent + 1, first));
    }
    let joined: String = text.iter().collect();
    let number = NUMBERED.find(&joined)?;
    // 1.5倍 is a number, not an item
    let after = number.as_str().chars().count();
    (after < text.len() && !is_digit(text[after])).then_some((indent + after, '1'))
}

/// The box around `characters`; None if there are none
fn around(characters: &[BoxF]) -> Option<Box> {
    if characters.is_empty() {
        return None;
    }
    let min = |f: fn(&BoxF) -> f32| characters.iter().map(f).fold(f32::INFINITY, f32::min);
    let max = |f: fn(&BoxF) -> f32| characters.iter().map(f).fold(f32::NEG_INFINITY, f32::max);
    Some(Box::new(
        min(|c| c.left).floor() as i32,
        min(|c| c.top).floor() as i32,
        max(|c| c.right).ceil() as i32,
        max(|c| c.bottom).ceil() as i32,
    ))
}

/// What of `b` is inside `outer`, where the view shows; None if nothing is
fn inside(b: &Box, outer: &Box) -> Option<Box> {
    let i = Box::new(
        b.left.max(outer.left),
        b.top.max(outer.top),
        b.right.min(outer.right),
        b.bottom.min(outer.bottom),
    );
    (!i.is_empty()).then_some(i)
}

#[cfg(test)]
#[path = "paragraphs_tests.rs"]
mod tests;
