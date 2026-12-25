//! Port of the Kotlin core's `KanjiDrawings.kt`.
//!
//! A kanji's strokes ([kanji_strokes]) drawn as SVG, as the results' "Strokes" and the
//! {kanji-strokes} and {kanji-tree} markers show them: in the order they're written, numbered,
//! and the tree of its parts. They're in the text's colour (currentColor), the numbers, lines and
//! circles fainter, so they suit a card's light or dark theme as they are; the results page's CSS
//! colours them by their classes instead. Each says which kanji it is (data-character), for a note
//! type's script to put it with that kanji.

use std::fmt::Write;
use std::sync::LazyLock;

use regex::Regex;

use crate::anki::furigana::html;
use crate::org_json::kotlin_double;
use crate::japanese::kanji_strokes::{self, Kanji, Placed};

/// How long a stroke takes to draw, and the next one waits, in seconds
pub const STROKE_SECONDS: f64 = 0.5;

/// The tree's columns and rows, and its circles' radius, in its own units; and how wide a column is shown, in em
pub const TREE_COLUMN: i32 = 44;
pub const TREE_ROW: i32 = 50;
pub const TREE_RADIUS: i32 = 17;
pub const TREE_EM: f64 = 2.6;

/// How wide a stroke order is on a card, in em
pub const CARD_EM: i32 = 6;

/// Kotlin's `Float.toString()` (shortest digits of the f32, "5.0", "1.0E10")
pub(crate) fn kotlin_float(v: f32) -> String {
    // The f32's shortest digits read as an f64 have the same shortest digits
    kotlin_double(format!("{v}").parse::<f64>().unwrap_or(v as f64))
}

/// Java's `"%.Nf".format(Locale.ROOT, v)`: Java rounds the shortest decimal digits of `v`
/// (those `Double.toString` gives) half up, where Rust's `{:.N}` rounds the exact binary value
/// half to even (0.15 is "0.2" in Java, "0.1" in Rust).
pub(crate) fn java_fixed(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return kotlin_double(v);
    }
    let plain = format!("{}", v.abs());
    let (int, frac) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes().chain(std::iter::repeat(b'0')).take(decimals)).collect();
    if frac.len() > decimals && frac.as_bytes()[decimals] >= b'5' {
        // Carries up through the digits
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let int_len = digits.len() - decimals;
    let mut out = String::new();
    if v.is_sign_negative() {
        out.push('-');
    }
    out.push_str(std::str::from_utf8(&digits[..int_len]).unwrap());
    if decimals > 0 {
        out.push('.');
        out.push_str(std::str::from_utf8(&digits[int_len..]).unwrap());
    }
    out
}

/// `kanji`'s strokes with their numbers in KanjiVG's 109 × 109 box. `animated` (the
/// results'): each drawn after the one before (the "play" class), over the whole kanji in a
/// faint colour, the page's CSS giving its size; else all of them, [CARD_EM] wide.
pub fn stroke_order(kanji: &Kanji, animated: bool) -> String {
    let mut s = String::new();
    s.push_str("<svg class=\"stroke-order");
    s.push_str(if animated { " play" } else { "" });
    s.push_str("\" data-character=\"");
    s.push_str(&html::escape(&kanji.character));
    s.push_str("\" viewBox=\"0 0 109 109\" role=\"img\" aria-label=\"");
    let _ = write!(s, "{}, {} strokes\"", html::escape(&kanji.character), kanji.strokes.len());
    if !animated {
        let _ = write!(s, " style=\"width: {CARD_EM}em; height: {CARD_EM}em; vertical-align: middle;\"");
    }
    s.push_str("><g fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\">");
    if animated {
        s.push_str("<g class=\"ghost\" stroke-opacity=\"0.2\">");
        for d in &kanji.strokes {
            let _ = write!(s, "<path d=\"{}\"/>", html::escape(d));
        }
        s.push_str("</g>");
    }
    for (i, d) in kanji.strokes.iter().enumerate() {
        s.push_str("<path class=\"stroke\"");
        if animated {
            let _ = write!(s, " pathLength=\"1\" style=\"animation-delay: {}s\"", stroke_delay(i));
        }
        let _ = write!(s, " d=\"{}\"/>", html::escape(d));
    }
    s.push_str("</g><g fill=\"currentColor\" fill-opacity=\"0.55\" font-family=\"sans-serif\" font-size=\"8\">");
    for (i, position) in kanji.numbers.iter().enumerate() {
        let Some((x, y)) = position else { continue };
        let _ = write!(s, "<text x=\"{}\" y=\"{}\"", kotlin_float(*x), kotlin_float(*y));
        if animated {
            let _ = write!(s, " style=\"animation-delay: {}s\"", stroke_delay(i));
        }
        let _ = write!(s, ">{}</text>", i + 1);
    }
    s.push_str("</g></svg>");
    s
}

/// When the `index`th stroke starts being drawn, in seconds
fn stroke_delay(index: usize) -> String {
    java_fixed(index as f64 * STROKE_SECONDS, 2)
}

fn x(p: &Placed) -> f64 {
    p.column * TREE_COLUMN as f64 + (TREE_COLUMN / 2) as f64
}

fn y(p: &Placed) -> f64 {
    (p.row * TREE_ROW) as f64 + TREE_COLUMN as f64 / 2.0
}

/// `kanji`'s tree as [kanji_strokes::layout] places its parts, each a circle with its text, or
/// its strokes where they are in the kanji for one without text (fonts may not have it); each
/// with its strokes (data-strokes) and the kanji to look it up as (data-kanji), the root
/// marked (data-root). `interactive`: its parts are buttons (the results', which tap them).
pub fn tree(kanji: &Kanji, interactive: bool) -> String {
    let placed = kanji_strokes::layout(&kanji.tree);
    let columns = placed.iter().filter(|p| p.part.parts.is_empty()).count() as i32;
    let rows = placed.iter().map(|p| p.row).max().unwrap() + 1;
    let mut s = String::new();
    let _ = write!(
        s,
        "<svg class=\"kanji-tree\" data-character=\"{}\" lang=\"ja\" viewBox=\"0 0 {} {}",
        html::escape(&kanji.character),
        columns * TREE_COLUMN,
        (rows - 1) * TREE_ROW + TREE_COLUMN
    );
    let _ = write!(
        s,
        "\" style=\"width: {}em; max-width: 100%; height: auto; vertical-align: middle;\">",
        number(columns as f64 * TREE_EM)
    );
    // Down from each part, across over its parts, and down to each
    s.push_str("<g fill=\"none\" stroke=\"currentColor\" stroke-opacity=\"0.5\" stroke-width=\"1.5\">");
    for (index, p) in placed.iter().enumerate() {
        let own: Vec<&Placed> = placed.iter().filter(|o| o.parent == Some(index)).collect();
        if own.is_empty() {
            continue;
        }
        let bar = y(p) + TREE_ROW as f64 / 2.0;
        let _ = write!(
            s,
            "<path class=\"tree-line\" d=\"M{},{}V{}",
            number(x(p)),
            number(y(p) + TREE_RADIUS as f64),
            number(bar)
        );
        let _ = write!(s, "M{},{}H{}", number(x(own[0])), number(bar), number(x(own[own.len() - 1])));
        for o in &own {
            let _ = write!(s, "M{},{}V{}", number(x(o)), number(bar), number(y(o) - TREE_RADIUS as f64));
        }
        s.push_str("\"/>");
    }
    s.push_str("</g>");
    for p in &placed {
        s.push_str("<g class=\"tree-node\"");
        if interactive {
            s.push_str(" role=\"button\"");
        }
        let strokes: Vec<String> = p.part.strokes.iter().map(|n| n.to_string()).collect();
        let _ = write!(s, " data-strokes=\"{}\"", strokes.join(" "));
        if p.parent.is_none() {
            s.push_str(" data-root=\"\"");
        } else if let Some(k) = &p.part.kanji {
            let _ = write!(s, " data-kanji=\"{}\"", html::escape(k));
        }
        let _ = write!(s, "><circle cx=\"{}\" cy=\"{}\" r=\"{}", number(x(p)), number(y(p)), TREE_RADIUS);
        s.push_str("\" fill=\"currentColor\" fill-opacity=\"0.08\" stroke=\"currentColor\" stroke-opacity=\"0.5\" stroke-width=\"1.5\"/>");
        if !p.part.text.is_empty() {
            let _ = write!(s, "<text x=\"{}\" y=\"{}", number(x(p)), number(y(p)));
            let _ = write!(
                s,
                "\" fill=\"currentColor\" font-size=\"20\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>",
                html::escape(&p.part.text)
            );
        } else {
            // Its strokes, zoomed in to fill a square a little smaller than the circle, as thick as a character's
            let paths: Vec<&str> = p
                .part
                .strokes
                .iter()
                .filter_map(|&n| usize::try_from(n - 1).ok().and_then(|i| kanji.strokes.get(i)).map(String::as_str))
                .collect();
            let side = TREE_RADIUS as f64 * 1.3;
            let (left, top, b) = square(&paths);
            let _ = write!(
                s,
                "<svg class=\"tree-strokes\" viewBox=\"{} {} {} {}",
                number(left),
                number(top),
                number(b),
                number(b)
            );
            let _ = write!(s, "\" x=\"{}\" y=\"{}", number(x(p) - side / 2.0), number(y(p) - side / 2.0));
            let _ = write!(s, "\" width=\"{}\" height=\"{}", number(side), number(side));
            let _ = write!(
                s,
                "\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
                number(b * 7.0 / 109.0)
            );
            for d in &paths {
                let _ = write!(s, "<path d=\"{}\"/>", html::escape(d));
            }
            s.push_str("</svg>");
        }
        s.push_str("</g>");
    }
    s.push_str("</svg>");
    s
}

/// The square (left, top, side) around `paths` in KanjiVG's box, with a margin, at least a
/// third of the box (a dot isn't blown up into a blob); the whole box if there's nothing to measure.
pub(crate) fn square(paths: &[&str]) -> (f64, f64, f64) {
    let bounds: Vec<[f64; 4]> = paths.iter().filter_map(|d| bounds(d)).collect();
    if bounds.is_empty() {
        return (0.0, 0.0, 109.0);
    }
    let min_x = bounds.iter().map(|b| b[0]).fold(f64::INFINITY, f64::min);
    let min_y = bounds.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min);
    let max_x = bounds.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max);
    let max_y = bounds.iter().map(|b| b[3]).fold(f64::NEG_INFINITY, f64::max);
    let side = (max_x - min_x).max(max_y - min_y).max(109.0 / 3.0) + 12.0;
    ((min_x + max_x - side) / 2.0, (min_y + max_y - side) / 2.0, side)
}

static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z]|-?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:e-?[0-9]+)?").unwrap());

/// An SVG path's bounds (left, top, right, bottom), its curves' control points counted (so a
/// little wider than the curves at most); None for one without points. KanjiVG's paths use
/// M, L, H, V, C, S, Q, T and Z, in absolute and relative forms.
pub(crate) fn bounds(d: &str) -> Option<[f64; 4]> {
    let tokens: Vec<&str> = TOKEN.find_iter(d).map(|m| m.as_str()).collect();
    let is_letter = |t: &str| t.starts_with(|c: char| c.is_ascii_alphabetic());
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::MAX, f64::MAX, -f64::MAX, -f64::MAX);
    let mut see = |x: f64, y: f64| {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    };
    let (mut x, mut y, mut start_x, mut start_y) = (0.0, 0.0, 0.0, 0.0);
    let mut command = 'M';
    let mut i = 0;
    let number = |i: &mut usize| -> f64 {
        let v = tokens[*i].parse::<f64>().unwrap_or(0.0);
        *i += 1;
        v
    };
    while i < tokens.len() {
        if is_letter(tokens[i]) {
            command = tokens[i].chars().next().unwrap();
            i += 1;
        }
        let relative = command.is_ascii_lowercase();
        let base_x = if relative { x } else { 0.0 };
        let base_y = if relative { y } else { 0.0 };
        // How many numbers the command takes; each pair is a point, the last the one it ends at
        let count = match command.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            'Z' => 0,
            _ => return None,
        };
        if count == 0 {
            // As the Kotlin: numbers after a Z (none in KanjiVG) would loop here forever
            x = start_x;
            y = start_y;
            continue;
        }
        if i + count > tokens.len() || tokens[i..i + count].iter().any(|t| is_letter(t)) {
            return None;
        }
        match command.to_ascii_uppercase() {
            'H' => x = base_x + number(&mut i),
            'V' => y = base_y + number(&mut i),
            _ => {
                for _ in 0..count / 2 {
                    let px = base_x + number(&mut i);
                    let py = base_y + number(&mut i);
                    see(px, py);
                    x = px;
                    y = py;
                }
            }
        }
        see(x, y);
        if command.eq_ignore_ascii_case(&'M') {
            start_x = x;
            start_y = y;
            command = if relative { 'l' } else { 'L' };
        }
    }
    if min_x == f64::MAX { None } else { Some([min_x, min_y, max_x, max_y]) }
}

/// `value` to a tenth, without ".0"
fn number(value: f64) -> String {
    let s = java_fixed(value, 1);
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

#[cfg(test)]
#[path = "kanji_drawings_tests.rs"]
mod tests;
