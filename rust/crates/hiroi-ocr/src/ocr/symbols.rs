//! List marks and note marks the recognizer can't read, told from their glyphs' ink.
//!
//! PP-OCRv5's recognizer has no ※, ○ or ◆ among its characters (it has ・ ● ■ ① and 米). On
//! pages rendered in sans and serif fonts from 11 to 28 px, bold or not, it read every ※ as
//! nothing (※1 as 1, ※ご注意 as ご注意, 始まった※1が as 始まった1が), never as 米; a ○ as 〇 or as
//! nothing, a ◆ as ●, as ` or as nothing. So a glyph read as nothing, or as a character that looks
//! like it, is checked against the mark's shape: ※ is an X with four dots apart from it, one in
//! each space between its arms (米's two dots are both at the top, its strokes crossing at the
//! middle in one piece); ○ a round ring, nothing in its corners; ◆ a filled diamond, half its box,
//! nothing in its corners. A ring read as 〇 is ○ only at the start of a line and not before a
//! number (〇〇さん, 二〇二〇 keep it). Only those few characters are looked at, and only glyphs
//! the recognizer didn't read, so real text (米国) is never changed.

/// The ink of a picture cut out for a line, `width` pixels a row
pub(crate) struct Mask<'a> {
    pub ink: &'a [bool],
    pub width: i32,
}

impl Mask<'_> {
    fn at(&self, x: i32, y: i32) -> bool {
        self.ink[(y * self.width + x) as usize]
    }

    /// The box around the ink in columns `x0..x1`, rows `y0..y1`: [left, right, top, bottom), None if it has none
    fn ink_box(&self, x0: i32, x1: i32, y0: i32, y1: i32) -> Option<[i32; 4]> {
        let mut b: Option<[i32; 4]> = None;
        for y in y0..y1 {
            for x in x0..x1 {
                if self.at(x, y) {
                    let c = b.get_or_insert([x, x + 1, y, y + 1]);
                    *c = [c[0].min(x), c[1].max(x + 1), c[2].min(y), c[3].max(y + 1)];
                }
            }
        }
        b
    }
}

/// The mark the ink in `cell` ([left, right, top, bottom) of `mask`) is drawn as, if it's one of them
pub(crate) fn mark(mask: &Mask<'_>, cell: [i32; 4]) -> Option<char> {
    let b = mask.ink_box(cell[0], cell[1], cell[2], cell[3])?;
    let (w, h) = (b[1] - b[0], b[3] - b[2]);
    if w.min(h) < MIN_SIDE || w as f32 > h as f32 * SQUARE || h as f32 > w as f32 * SQUARE {
        return None;
    }
    let parts = parts(mask, b);
    if is_reference(&parts, b) {
        Some('※')
    } else if parts.len() == 1 && is_ring(mask, b) {
        Some('○')
    } else if parts.len() == 1 && is_diamond(mask, b) {
        Some('◆')
    } else {
        None
    }
}

/// A piece of ink: how many pixels, the box around it ([left, right, top, bottom)) and its middle
struct Part {
    pixels: i32,
    r#box: [i32; 4],
    x: f32,
    y: f32,
}

/// The pieces of ink in `b`, touching ones (diagonally too) one piece, biggest first, without specks
fn parts(mask: &Mask<'_>, b: [i32; 4]) -> Vec<Part> {
    let (w, h) = (b[1] - b[0], b[3] - b[2]);
    let mut seen = vec![false; (w * h) as usize];
    let mut parts = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        let (sx, sy) = (b[0] + start % w, b[2] + start / w);
        if seen[start as usize] || !mask.at(sx, sy) {
            continue;
        }
        seen[start as usize] = true;
        stack.push((sx, sy));
        let mut part = Part {
            pixels: 0,
            r#box: [sx, sx + 1, sy, sy + 1],
            x: 0.0,
            y: 0.0,
        };
        while let Some((x, y)) = stack.pop() {
            part.pixels += 1;
            part.x += x as f32 + 0.5;
            part.y += y as f32 + 0.5;
            part.r#box = [
                part.r#box[0].min(x),
                part.r#box[1].max(x + 1),
                part.r#box[2].min(y),
                part.r#box[3].max(y + 1),
            ];
            for (nx, ny) in [
                (x - 1, y - 1),
                (x, y - 1),
                (x + 1, y - 1),
                (x - 1, y),
                (x + 1, y),
                (x - 1, y + 1),
                (x, y + 1),
                (x + 1, y + 1),
            ] {
                if nx < b[0] || ny < b[2] || nx >= b[1] || ny >= b[3] {
                    continue;
                }
                let i = ((ny - b[2]) * w + nx - b[0]) as usize;
                if !seen[i] && mask.at(nx, ny) {
                    seen[i] = true;
                    stack.push((nx, ny));
                }
            }
        }
        part.x /= part.pixels as f32;
        part.y /= part.pixels as f32;
        parts.push(part);
    }
    let speck = 2.max(w * h / SPECK);
    parts.retain(|p| p.pixels > speck);
    parts.sort_by_key(|p| -p.pixels);
    parts
}

/// ※: an X from corner to corner, crossing at the middle, and four dots apart from it, one in each
/// space between its arms (above, below, left and right of the middle)
fn is_reference(parts: &[Part], b: [i32; 4]) -> bool {
    if parts.len() != 5 {
        return false;
    }
    let (w, h) = ((b[1] - b[0]) as f32, (b[3] - b[2]) as f32);
    let (cx, cy) = ((b[0] + b[1]) as f32 / 2.0, (b[2] + b[3]) as f32 / 2.0);
    let x = &parts[0];
    let spans = (x.r#box[1] - x.r#box[0]) as f32 >= w * X_SPAN && (x.r#box[3] - x.r#box[2]) as f32 >= h * X_SPAN;
    let crosses = (x.x - cx).abs() <= w * NEAR_MIDDLE && (x.y - cy).abs() <= h * NEAR_MIDDLE;
    if !spans || !crosses {
        return false;
    }
    let mut sides = [false; 4];
    for dot in &parts[1..] {
        if (dot.r#box[1] - dot.r#box[0]) as f32 > w * DOT || (dot.r#box[3] - dot.r#box[2]) as f32 > h * DOT {
            return false;
        }
        let (dx, dy) = ((dot.x - cx) / (w / 2.0), (dot.y - cy) / (h / 2.0));
        if dx.hypot(dy) < DOT_OUT {
            return false;
        }
        let side = if dx.abs() > dy.abs() {
            usize::from(dx > 0.0)
        } else {
            2 + usize::from(dy > 0.0)
        };
        sides[side] = true;
    }
    sides.iter().all(|&s| s)
}

/// Whether `b`'s corners ([CORNER] of its sides) have no ink
fn empty_corners(mask: &Mask<'_>, b: [i32; 4]) -> bool {
    let cw = (((b[1] - b[0]) as f32 * CORNER) as i32).max(1);
    let chh = (((b[3] - b[2]) as f32 * CORNER) as i32).max(1);
    [(b[0], b[2]), (b[1] - cw, b[2]), (b[0], b[3] - chh), (b[1] - cw, b[3] - chh)]
        .iter()
        .all(|&(x0, y0)| mask.ink_box(x0, x0 + cw, y0, y0 + chh).is_none())
}

/// ○: a ring, round (nothing in its corners), thin, around a hole that doesn't reach its edges
fn is_ring(mask: &Mask<'_>, b: [i32; 4]) -> bool {
    let (w, h) = (b[1] - b[0], b[3] - b[2]);
    let inked = (b[2]..b[3])
        .flat_map(|y| (b[0]..b[1]).map(move |x| (x, y)))
        .filter(|&(x, y)| mask.at(x, y))
        .count();
    if inked as f32 > (w * h) as f32 * RING_FILL || !empty_corners(mask, b) || !diagonals(mask, b, ROUND) {
        return false;
    }
    // The hole: what's not ink reached from the middle, never the box's edge
    let (cx, cy) = ((b[0] + b[1]) / 2, (b[2] + b[3]) / 2);
    if mask.at(cx, cy) {
        return false;
    }
    let mut seen = vec![false; (w * h) as usize];
    let mut stack = vec![(cx, cy)];
    seen[((cy - b[2]) * w + cx - b[0]) as usize] = true;
    let mut hole = 0;
    while let Some((x, y)) = stack.pop() {
        if x == b[0] || y == b[2] || x == b[1] - 1 || y == b[3] - 1 {
            return false;
        }
        hole += 1;
        for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            let i = ((ny - b[2]) * w + nx - b[0]) as usize;
            if !seen[i] && !mask.at(nx, ny) {
                seen[i] = true;
                stack.push((nx, ny));
            }
        }
    }
    hole as f32 >= (w * h) as f32 * RING_HOLE
}

/// ◆: a filled diamond, about half its box, nothing in its corners, widest at the middle and half as
/// wide a quarter of the way down
fn is_diamond(mask: &Mask<'_>, b: [i32; 4]) -> bool {
    let (w, h) = (b[1] - b[0], b[3] - b[2]);
    let width_at = |y: i32| (b[0]..b[1]).filter(|&x| mask.at(x, y)).count() as f32 / w as f32;
    let inked: f32 = (b[2]..b[3]).map(&width_at).sum::<f32>() / h as f32;
    let middle = width_at(b[2] + h / 2);
    let quarter = (width_at(b[2] + h / 4) + width_at(b[3] - 1 - h / 4)) / 2.0;
    (DIAMOND_FILL.0..=DIAMOND_FILL.1).contains(&inked)
        && middle >= DIAMOND_MIDDLE
        && (DIAMOND_QUARTER.0..=DIAMOND_QUARTER.1).contains(&quarter)
        && empty_corners(mask, b)
        && diagonals(mask, b, DIAMOND)
}

/// Whether the ink, along each of `b`'s diagonals from its corner to its middle, starts between
/// `reach`'s parts of the way: 0.29 for a circle, 0.5 for a diamond, 0 for a square
fn diagonals(mask: &Mask<'_>, b: [i32; 4], reach: (f32, f32)) -> bool {
    let (w, h) = ((b[1] - b[0]) as f32, (b[3] - b[2]) as f32);
    let steps = (w.max(h) as i32).max(8);
    [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
        .iter()
        .all(|&(fx, fy): &(f32, f32)| {
            let first = (0..=steps).find(|&i| {
                let t = i as f32 / steps as f32 / 2.0;
                let x = b[0] as f32 + w * (fx + (0.5 - fx) * 2.0 * t);
                let y = b[2] as f32 + h * (fy + (0.5 - fy) * 2.0 * t);
                mask.at((x as i32).clamp(b[0], b[1] - 1), (y as i32).clamp(b[2], b[3] - 1))
            });
            first.is_some_and(|i| (reach.0..=reach.1).contains(&(i as f32 / steps as f32)))
        })
}

/// Spans of columns, [from, to), of glyphs in a row that the recognizer read nothing at: runs of
/// columns with ink (`profile`, ink pixels a column) none of which is near a character read
/// (`centres`, where along the row), side by side, as wide as a glyph of the row's `size` together
pub(crate) fn unread(profile: &[i32], centres: &[f32], size: f32) -> Vec<(i32, i32)> {
    let mut runs: Vec<(i32, i32)> = Vec::new();
    let mut x = 0;
    while x < profile.len() {
        if profile[x] == 0 {
            x += 1;
            continue;
        }
        let from = x;
        while x < profile.len() && profile[x] > 0 {
            x += 1;
        }
        runs.push((from as i32, x as i32));
    }
    let reach = size * CLAIM;
    let claimed = |&(from, to): &(i32, i32)| centres.iter().any(|&c| c >= from as f32 - reach && c <= to as f32 + reach);
    let mut spans: Vec<(i32, i32)> = Vec::new();
    let mut open: Option<(i32, i32)> = None;
    for run in runs {
        if claimed(&run) {
            spans.extend(open.take());
            continue;
        }
        open = match open {
            Some((from, to)) if (run.0 - to) as f32 <= size * RUN_GAP && (run.1 - from) as f32 <= size * GLYPH_WIDTH.1 => {
                Some((from, run.1))
            }
            Some(span) => {
                spans.push(span);
                Some(run)
            }
            None => Some(run),
        };
    }
    spans.extend(open);
    spans.retain(|&(from, to)| (to - from) as f32 >= size * GLYPH_WIDTH.0 && (to - from) as f32 <= size * GLYPH_WIDTH.1);
    spans
}

/// Characters a ※ is misread as
pub(crate) const LIKE_REFERENCE: &[&str] = &["米", "*", "＊", "✱", "⁎", "×", "✕"];
/// Characters a ◆ is misread as
pub(crate) const LIKE_DIAMOND: &[&str] = &["●", "`", "´", "'", "‘", "’", "▲", "▼", "■"];

/// What a character read as `text` at `cell` is: the mark its glyph is, if it's read as one that
/// looks like it ([LIKE_REFERENCE], [LIKE_DIAMOND])
pub(crate) fn misread(text: &str, mask: &Mask<'_>, cell: [i32; 4]) -> Option<char> {
    let expected = if LIKE_REFERENCE.contains(&text) {
        '※'
    } else if LIKE_DIAMOND.contains(&text) {
        '◆'
    } else {
        return None;
    };
    mark(mask, cell).filter(|&m| m == expected)
}

/// Whether a ring read as 〇 (`first`, a line's first character) is ○: before anything but a
/// number (`next`, the character after it)
pub(crate) fn ring_at_start(first: &str, next: Option<char>) -> bool {
    first == "〇"
        && next.is_some_and(|c| !c.is_ascii_digit() && !('０'..='９').contains(&c) && !"〇一二三四五六七八九十百千万億".contains(c))
}

/// The smallest glyph, in pixels, whose shape says anything
const MIN_SIDE: i32 = 8;
/// How many times longer than wide a mark's glyph may be
const SQUARE: f32 = 1.4;
/// A speck: a piece of ink at most this part of the glyph's box
const SPECK: i32 = 400;
/// How much of the glyph's width and height ※'s X spans
const X_SPAN: f32 = 0.75;
/// How far from the glyph's middle ※'s X's middle may be, in parts of its sides
const NEAR_MIDDLE: f32 = 0.15;
/// How big a part of the glyph's side ※'s dot may be at most
const DOT: f32 = 0.4;
/// How far out from the middle ※'s dot is at least, in halves of its sides
const DOT_OUT: f32 = 0.4;
/// What part of a glyph's sides its corners are, which ○ and ◆ leave empty
const CORNER: f32 = 0.12;
/// How much of its box a ring may fill at most, and its hole fill at least
const RING_FILL: f32 = 0.45;
const RING_HOLE: f32 = 0.2;
/// How much of its box a diamond fills, how wide it is at its middle, and a quarter of the way down
const DIAMOND_FILL: (f32, f32) = (0.35, 0.65);
const DIAMOND_MIDDLE: f32 = 0.8;
const DIAMOND_QUARTER: (f32, f32) = (0.3, 0.7);
/// Where, from a corner to the middle, a ring's and a diamond's ink starts ([diagonals])
const ROUND: (f32, f32) = (0.18, 0.4);
const DIAMOND: (f32, f32) = (0.4, 0.62);
/// How far, in parts of the row's size, ink is from a character read for it to be that character's
const CLAIM: f32 = 0.15;
/// How far apart, in parts of the row's size, two runs of one glyph's ink may be
const RUN_GAP: f32 = 0.35;
/// How wide, in parts of the row's size, a mark's glyph is
const GLYPH_WIDTH: (f32, f32) = (0.5, 1.3);

#[cfg(test)]
#[path = "symbols_tests.rs"]
mod tests;
