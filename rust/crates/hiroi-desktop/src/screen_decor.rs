//! What's drawn over a block's text besides its box, as the app's overlay draws it (the Kotlin
//! app's ScreenDecor.kt): the furigana over its words' kanji, a bracket under each word, and the
//! marks of the words you have in Anki. Places are in the picture's pixels, a rectangle per line
//! a piece of text is on.

use hiroi_core::anki::furigana::Segment;
use hiroi_core::marks::mark_settings::{self, MarkSettings};
use hiroi_core::marks::mark_sync::RuleNote;
use hiroi_core::marks::word_matcher::WordMatcher;
use hiroi_core::screen_source::BoxF;
use hiroi_core::screen_text::ScreenBlock;
use hiroi_core::screen_words::ScreenWords;
use indexmap::IndexMap;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ScreenDecor {
    pub readings: Vec<Reading>,
    pub words: Vec<Vec<Line>>,
    pub marks: Vec<Mark>,
    pub vertical: bool,
}

/// A rectangle as the page draws it: left, top, right, bottom
pub type Line = [f32; 4];

fn line(b: &BoxF) -> Line {
    [b.left, b.top, b.right, b.bottom]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reading {
    pub lines: Vec<Line>,
    pub text: String,
}

/// A mark over `start` to `end` of the block's text
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mark {
    pub lines: Vec<Line>,
    pub color: i32,
    pub rule: String,
    pub start: usize,
    pub end: usize,
}

/// `block`'s decor from its words (`segments`, as the dictionaries split it): readings if
/// `furigana` (with [mark_settings::FURIGANA_UNKNOWN], not over the words in Anki), brackets if
/// `brackets`, marks by `matcher` in `colors` if `marks`
pub fn of(
    block: &ScreenBlock,
    segments: &[Vec<Segment>],
    settings: &MarkSettings<'_>,
    matcher: Option<&WordMatcher<RuleNote>>,
    colors: &IndexMap<String, i32>,
    furigana: bool,
    brackets: bool,
    marks: bool,
) -> ScreenDecor {
    let found = matcher.map(|it| it.find(&block.text)).unwrap_or_default();
    let known: Vec<_> = if settings.furigana() == mark_settings::FURIGANA_UNKNOWN {
        found
            .iter()
            .filter(|it| it.entry.rule_id != mark_settings::LOOKED_UP && it.end > it.start)
            .map(|it| it.start..=it.end - 1)
            .collect()
    } else {
        Vec::new()
    };
    let screen = ScreenWords::of_with(segments, &known, &[]);
    let vertical = is_vertical(block);
    let lines_of = |start: usize, end: usize| lines(block, start, end, vertical);
    ScreenDecor {
        readings: if furigana {
            screen
                .rubies
                .iter()
                .filter_map(|r| {
                    let lines = lines_of(r.start, r.end);
                    (!lines.is_empty()).then(|| Reading {
                        lines: lines.iter().map(line).collect(),
                        text: r.reading.clone(),
                    })
                })
                .collect()
        } else {
            Vec::new()
        },
        words: if brackets {
            screen
                .words
                .iter()
                .map(|w| lines_of(*w.start(), *w.end() + 1))
                .filter(|it| !it.is_empty())
                .map(|it| it.iter().map(line).collect())
                .collect()
        } else {
            Vec::new()
        },
        marks: if marks {
            found
                .iter()
                .filter_map(|m| {
                    let color = *colors.get(&m.entry.rule_id)?;
                    let lines = lines_of(m.start, m.end);
                    (!lines.is_empty()).then(|| Mark {
                        lines: lines.iter().map(line).collect(),
                        color,
                        rule: m.entry.rule_id.clone(),
                        start: m.start,
                        end: m.end,
                    })
                })
                .collect()
        } else {
            Vec::new()
        },
        vertical,
    }
}

/// Whether `block`'s characters run down a column, as most of each one's next is below it rather than beside it
pub fn is_vertical(block: &ScreenBlock) -> bool {
    let boxes: Vec<&BoxF> = block.characters.iter().flatten().flatten().collect();
    if boxes.len() < 2 {
        return block.bounds.height() as f32 > block.bounds.width() as f32 * 1.5;
    }
    let down = boxes
        .windows(2)
        .filter(|it| (it[1].center_y() - it[0].center_y()).abs() > (it[1].center_x() - it[0].center_x()).abs())
        .count();
    down * 2 > boxes.len() - 1
}

/// The characters `start` to `end` (exclusive) of `block`'s text, a rectangle for each line (row or column) they're on
pub fn lines(block: &ScreenBlock, start: usize, end: usize, vertical: bool) -> Vec<BoxF> {
    let Some(characters) = &block.characters else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut current: Option<BoxF> = None;
    for i in start..end {
        let Some(Some(b)) = characters.get(block.text_offset + i) else {
            continue;
        };
        current = Some(match current {
            Some(line) if same_line(&line, b, vertical) => BoxF::new(
                line.left.min(b.left),
                line.top.min(b.top),
                line.right.max(b.right),
                line.bottom.max(b.bottom),
            ),
            other => {
                out.extend(other);
                *b
            }
        });
    }
    out.extend(current);
    out
}

fn same_line(line: &BoxF, b: &BoxF, vertical: bool) -> bool {
    if vertical {
        (b.center_x() - line.center_x()).abs() < line.width() / 2.0
    } else {
        (b.center_y() - line.center_y()).abs() < line.height() / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiroi_core::screen_source::Box as PixelBox;

    /// `text` in rows of `per_row` characters, 40 pixels each
    fn rows(text: &str, per_row: usize) -> ScreenBlock {
        let n = text.chars().count();
        ScreenBlock {
            characters: Some(
                (0..n)
                    .map(|i| {
                        let (x, y) = ((i % per_row) as f32, (i / per_row) as f32);
                        Some(BoxF::new(x * 40.0, y * 50.0, (x + 1.0) * 40.0, y * 50.0 + 40.0))
                    })
                    .collect(),
            ),
            ocr: true,
            ..ScreenBlock::new(text, PixelBox::new(0, 0, (per_row * 40) as i32, n.div_ceil(per_row) as i32 * 50))
        }
    }

    /// `text` in a column, 40 pixels a character
    fn column(text: &str) -> ScreenBlock {
        let n = text.chars().count();
        ScreenBlock {
            characters: Some(
                (0..n)
                    .map(|i| Some(BoxF::new(0.0, i as f32 * 40.0, 40.0, (i + 1) as f32 * 40.0)))
                    .collect(),
            ),
            ocr: true,
            ..ScreenBlock::new(text, PixelBox::new(0, 0, 40, n as i32 * 40))
        }
    }

    #[test]
    fn rows_and_columns_are_told_apart() {
        assert!(!is_vertical(&rows("朝の駅前は", 5)));
        assert!(is_vertical(&column("入口")));
    }

    #[test]
    fn text_across_two_rows_is_a_line_on_each() {
        // 通勤客 from the end of the first row of four into the second
        let lines_of = lines(&rows("朝の駅通勤客で", 4), 3, 6, false);
        assert_eq!(lines_of, vec![BoxF::new(120.0, 0.0, 160.0, 40.0), BoxF::new(0.0, 50.0, 80.0, 90.0)]);
        assert_eq!(lines(&column("入口です"), 1, 3, true), vec![BoxF::new(0.0, 40.0, 40.0, 120.0)]);
    }
}
