//! Port of the Kotlin core's `japanese/KanjiStrokes.kt`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

const APP_DATA: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/japanese/kanji-strokes.txt"
));

/// Each kanji's strokes in the order they're written, and what it's built from as a tree (働: 亻
/// and 動; 動: 重 and 力…), each part with the strokes it has: kanji-strokes.txt (a resource next
/// to the Kotlin class), made by scripts/make-kanji-strokes.py from KanjiVG (CC BY-SA 3.0). `bytes`
/// is that file, as UTF-8; a kanji's line is only read when it's asked for.
pub struct KanjiStrokes {
    bytes: Cow<'static, [u8]>,
    /// Where each kanji's line starts in [bytes]
    starts: HashMap<Box<str>, usize>,
}

/// A kanji's `strokes` as SVG paths in a 109 × 109 box, in the order they're written, with
/// where each one's number goes (`numbers`, None where it isn't known), and its `tree`.
#[derive(Debug, Clone, PartialEq)]
pub struct Kanji {
    pub character: String,
    pub strokes: Vec<String>,
    pub numbers: Vec<Option<(f32, f32)>>,
    pub tree: Part,
}

/// A part of a kanji (`text`: 亻), the kanji to look it up as (`kanji`: 人, the one it's a form
/// of), the `strokes` it has (numbered from 1, in order) and its own `parts`. The kanji itself
/// is the tree's root. A part fonts may not have (𠂊) has no text, and one that isn't a
/// character (KanjiVG's CDP-8BD0) no kanji either: only its strokes show what it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Part {
    pub text: String,
    pub kanji: Option<String>,
    pub strokes: Vec<i32>,
    pub parts: Vec<Part>,
}

/// Where a part of a tree goes when it's drawn, in columns and rows: the parts without parts
/// of their own (the leaves) each in a column of their own, in order, all in the bottom row;
/// the others in the row of their depth, centred over the leaves under them (`column` is then
/// between two), as Akebi draws them. `parent` is where the part it's in is, as an index in the
/// list [`layout`] gives (the Kotlin holds the parent itself); None for the root.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed<'a> {
    pub part: &'a Part,
    pub column: f64,
    pub row: i32,
    pub parent: Option<usize>,
}

static APP: LazyLock<KanjiStrokes> = LazyLock::new(|| KanjiStrokes::new(Cow::Borrowed(APP_DATA)));

impl KanjiStrokes {
    pub fn new(bytes: impl Into<Cow<'static, [u8]>>) -> Self {
        let bytes = bytes.into();
        let mut starts = HashMap::with_capacity(16 * 1024);
        let mut start = 0;
        for line in bytes.split(|&b| b == b'\n') {
            if !line.is_empty() && line[0] != b'#' {
                let tab = line.iter().position(|&b| b == b'\t').unwrap_or(line.len());
                starts.insert(String::from_utf8_lossy(&line[..tab]).into(), start);
            }
            start += line.len() + 1;
        }
        KanjiStrokes { bytes, starts }
    }

    /// The app's kanji strokes, indexed once (Kotlin's `KanjiStrokes.get()`; on a background
    /// thread: it takes a moment)
    pub fn app() -> &'static KanjiStrokes {
        &APP
    }

    /// The kanji whose strokes are known, in no order
    pub fn kanji(&self) -> impl Iterator<Item = &str> {
        self.starts.keys().map(|k| &**k)
    }

    /// Whether `kanji`'s strokes are known
    pub fn has(&self, kanji: &str) -> bool {
        self.starts.contains_key(kanji)
    }

    /// `kanji`'s strokes and parts; None if they aren't known
    pub fn get(&self, kanji: &str) -> Option<Kanji> {
        let start = *self.starts.get(kanji)?;
        let rest = &self.bytes[start..];
        let end = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
        let line = String::from_utf8_lossy(&rest[..end]);
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 {
            return None;
        }
        let strokes: Vec<String> = fields[2].split('|').map(str::to_string).collect();
        let numbers: Vec<Option<(f32, f32)>> = fields
            .get(3)
            .copied()
            .unwrap_or("")
            .split(' ')
            .map(|position| {
                let mut xy = position.split(',').map(|n| n.parse::<f32>().ok());
                match (xy.next().flatten(), xy.next().flatten()) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                }
            })
            .collect();
        let numbers = if numbers.len() == strokes.len() {
            numbers
        } else {
            vec![None; strokes.len()]
        };
        Some(Kanji {
            character: kanji.to_string(),
            strokes,
            numbers,
            tree: parse_tree(fields[1]),
        })
    }
}

/// A tree as kanji-strokes.txt writes it: "働:1-13(亻=人:1-2,動:3-13(…))"
pub fn parse_tree(text: &str) -> Part {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    tree_part(&chars, &mut i)
}

fn tree_part(text: &[char], i: &mut usize) -> Part {
    let name_end = *i + text[*i..].iter().position(|&c| c == ':').expect("a ':' after a part's name");
    let name: String = text[*i..name_end].iter().collect();
    *i = name_end + 1;
    let mut end = *i;
    while end < text.len() && !matches!(text[end], '(' | ',' | ')') {
        end += 1;
    }
    let ranges: String = text[*i..end].iter().collect();
    let strokes: Vec<i32> = ranges
        .split('.')
        .filter(|r| !r.is_empty())
        .flat_map(|range| {
            let numbers: Vec<i32> = range.split('-').map(|n| n.parse().expect("a stroke number")).collect();
            numbers[0]..=numbers[numbers.len() - 1]
        })
        .collect();
    *i = end;
    let mut parts = Vec::new();
    if *i < text.len() && text[*i] == '(' {
        *i += 1;
        loop {
            parts.push(tree_part(text, i));
            let c = text[*i];
            *i += 1;
            if c == ')' {
                break;
            }
        }
    }
    let (text, kanji) = match name.split_once('=') {
        Some((text, kanji)) => (text.to_string(), kanji.to_string()),
        None => (name.clone(), name),
    };
    Part {
        text,
        kanji: if kanji.is_empty() { None } else { Some(kanji) },
        strokes,
        parts,
    }
}

/// Where each part of `tree` goes ([`Placed`]), the root first, then each part before its own parts
pub fn layout(tree: &Part) -> Vec<Placed<'_>> {
    fn depth(part: &Part) -> i32 {
        1 + part.parts.iter().map(depth).max().unwrap_or(0)
    }
    let bottom = depth(tree) - 1;
    // Each part's column is the middle of the first and last leaf under it; equal parts in
    // different places (林's two 木) each get their own, as each is placed where it is.
    fn place<'a>(
        part: &'a Part,
        row: i32,
        parent: Option<usize>,
        bottom: i32,
        leaves: &mut usize,
        placed: &mut Vec<Placed<'a>>,
    ) -> (usize, usize) {
        let me = placed.len();
        placed.push(Placed {
            part,
            column: 0.0,
            row: if part.parts.is_empty() { bottom } else { row },
            parent,
        });
        let span = if part.parts.is_empty() {
            *leaves += 1;
            (*leaves - 1, *leaves - 1)
        } else {
            let spans: Vec<(usize, usize)> = part
                .parts
                .iter()
                .map(|p| place(p, row + 1, Some(me), bottom, leaves, placed))
                .collect();
            (spans[0].0, spans[spans.len() - 1].1)
        };
        placed[me].column = (span.0 + span.1) as f64 / 2.0;
        span
    }
    let mut placed = Vec::new();
    place(tree, 0, None, bottom, &mut 0, &mut placed);
    placed
}

#[cfg(test)]
#[path = "kanji_strokes_tests.rs"]
mod tests;
