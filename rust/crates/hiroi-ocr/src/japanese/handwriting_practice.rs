//! Writing a character as it's meant to be, one stroke at a time, as writing practice checks it:
//! each stroke, as it's lifted, against the stroke it should be, where the strokes before it were
//! written. [Templates::check] fits everything written in its own box, which a kanji's first
//! strokes don't fill; here the character is placed where the strokes so far say it's being
//! written instead ([fit]): in the pad's square at first, then moved to them, and sized by them as
//! far as they're as big as the character's. A stroke is right if it's near enough to the one
//! meant there, either way round, and there's room in the square for those after it
//! ([no_room]).
//!
//! Every form of the character ([StrokeForms::of]) counts: the strokes so far are checked in each
//! form they fit, so 主 written with its vertical stroke last is right, as KanjiVG's VtLst.

use super::{KANJIVG_SIDE, Point, REVERSED_BY, Shape, apart, polyline, resample};
use crate::japanese::stroke_forms::StrokeForms;

/// How far a stroke may be from the one meant, on average, of the character's size, and still be
/// it: a finger's stroke a little off, not another stroke
const WITHIN: f32 = 0.16;

/// How far the strokes written before may be from theirs for a form to be the one they're
/// written in (they were right in one form, maybe not this one)
const BEFORE_WITHIN: f32 = 0.2;

/// How much of the character's size the strokes so far must span for their size to say fully how
/// big it's written; less, and the pad's square says more
const SPAN: f32 = 0.35;

/// How much smaller and bigger than the pad's square the character may be written
const SCALES: (f32, f32) = (0.3, 1.3);

/// A stroke shorter than this, of the character's size, has no way round to get wrong: a dot
/// tapped. Shorter than handwriting's, so a kana's small strokes (゛) have one.
const DOT: f32 = 0.06;

/// How far out of the pad's square the strokes still to come may go, of its side, and still have
/// room in it: no hand writes them exactly where they'd go
const OUTSIDE: f32 = 0.05;

/// How much smaller than the strokes so far say those after them may be written: as they're
/// certain of a direction (right and left, up and down) they span, and as they aren't
const TIGHTER: (f32, f32) = (0.85, 0.7);

/// A side of the pad's square
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

/// What a stroke written is, as [check_stroke] finds it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The stroke meant, the right way round
    Right,
    /// The stroke meant, the right way round, but so near `side` or so big that the strokes after
    /// it don't fit in the square
    NoRoom { side: Side },
    /// The stroke meant, the other way round
    Direction,
    /// Another of the character's strokes, the `stroke`th (from 0), still to come
    Order { stroke: usize },
    /// None of its strokes still to come
    Shape,
    /// All its strokes were written already
    Extra,
}

/// What [check_stroke] found for the last stroke written: what it is, which of the character's
/// strokes it was meant to be (`stroke`, from 0; for [Verdict::NoRoom] the one to write again: the
/// first, if those before it leave no room either) and where that one goes (`meant`, in the pad),
/// how many strokes the `form` it was checked in has (`total`; `form` as KanjiVG names it, empty
/// for the main one), and whether the character is `done`: its last stroke written right
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeChecked {
    pub verdict: Verdict,
    pub stroke: usize,
    pub meant: Vec<Point>,
    pub form: String,
    pub total: usize,
    pub done: bool,
}

/// A character's form placed in the pad, by [guide]: its `strokes` where they'd be written
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    pub form: String,
    pub strokes: Vec<Vec<Point>>,
}

/// A form's strokes in KanjiVG's box, as lines and taken at points evenly along them, and how big
/// it is (the longer side of its strokes' box)
struct Strokes {
    name: String,
    lines: Vec<Vec<Point>>,
    shapes: Vec<Shape>,
    size: f32,
}

/// Where a form's strokes go in the pad: each point times `scale`, plus `offset`
#[derive(Debug, Clone, Copy, PartialEq)]
struct Frame {
    scale: f32,
    offset: Point,
}

impl Frame {
    fn at(&self, p: Point) -> Point {
        (p.0 * self.scale + self.offset.0, p.1 * self.scale + self.offset.1)
    }

    fn shape(&self, s: &Shape) -> Shape {
        Shape {
            points: s.points.map(|p| self.at(p)),
            length: s.length * self.scale,
        }
    }
}

/// The longer side of the box around `lines`
fn extent<'l>(lines: impl IntoIterator<Item = &'l Vec<Point>>) -> f32 {
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in lines.into_iter().flatten() {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    if left > right { 0.0 } else { (right - left).max(bottom - top) }
}

/// `character`'s forms in `source`, the main one first
fn forms_of(source: &StrokeForms, character: &str) -> Vec<Strokes> {
    source
        .of(character)
        .into_iter()
        .filter_map(|f| {
            let lines: Vec<Vec<Point>> = f.strokes.iter().map(|d| polyline(d)).collect();
            if lines.is_empty() || lines.iter().any(Vec::is_empty) {
                return None;
            }
            let shapes = lines.iter().map(|l| resample(l)).collect();
            let size = extent(&lines).max(1.0);
            Some(Strokes {
                name: f.name,
                lines,
                shapes,
                size,
            })
        })
        .collect()
}

/// KanjiVG's box as the pad's square, in its middle
fn square(width: f32, height: f32) -> Frame {
    let side = width.min(height).max(1.0);
    Frame {
        scale: side / KANJIVG_SIDE,
        offset: ((width - side) / 2.0, (height - side) / 2.0),
    }
}

/// Where `form` goes for strokes written as `pairs` (each one of its strokes, by number, with a
/// stroke written as it, maybe the other way round): moved so their points are where they were
/// written, on average, and sized by them as far as those strokes span the character ([SPAN]),
/// else as `square`
fn fit(form: &Strokes, pairs: &[(usize, &Shape, bool)], square: Frame) -> Frame {
    if pairs.is_empty() {
        return square;
    }
    let points = || {
        pairs.iter().flat_map(|&(j, written, reversed)| {
            let meant = &form.shapes[j].points;
            (0..meant.len()).map(move |k| (meant[k], written.points[if reversed { meant.len() - 1 - k } else { k }]))
        })
    };
    let count = points().count() as f32;
    let (mut mt, mut mw) = ((0.0, 0.0), (0.0, 0.0));
    for (t, w) in points() {
        mt = (mt.0 + t.0 / count, mt.1 + t.1 / count);
        mw = (mw.0 + w.0 / count, mw.1 + w.1 / count);
    }
    let (mut covariance, mut variance) = (0.0, 0.0);
    for (t, w) in points() {
        let (dt, dw) = ((t.0 - mt.0, t.1 - mt.1), (w.0 - mw.0, w.1 - mw.1));
        covariance += dt.0 * dw.0 + dt.1 * dw.1;
        variance += dt.0 * dt.0 + dt.1 * dt.1;
    }
    let fitted = if variance > 1e-6 { covariance / variance } else { square.scale };
    let fitted = fitted.clamp(SCALES.0 * square.scale, SCALES.1 * square.scale);
    let span = extent(pairs.iter().map(|&(j, _, _)| &form.lines[j])) / form.size;
    let scale = square.scale + (span / SPAN).clamp(0.0, 1.0) * (fitted - square.scale);
    Frame {
        scale,
        offset: (mw.0 - scale * mt.0, mw.1 - scale * mt.1),
    }
}

/// The side of the `square` the strokes of `form` after the `k`th would go out of (the one they go
/// out of most), with `pairs` written as in [fit]: as small as those leave it possible, as the
/// rest may still be written a little tighter. None if they fit.
fn no_room(form: &Strokes, pairs: &[(usize, &Shape, bool)], k: usize, square: Frame) -> Option<Side> {
    let placed = fit(form, pairs, square);
    // Where the strokes written are, which stays the same however big the rest is
    let count = (pairs.len() * form.shapes[0].points.len()).max(1) as f32;
    let sum = pairs
        .iter()
        .flat_map(|&(j, _, _)| form.shapes[j].points)
        .fold((0.0, 0.0), |s, p| (s.0 + p.0 / count, s.1 + p.1 / count));
    let middle = placed.at(sum);
    // How sure their size is, of each direction: a short stroke doesn't say how big the character is
    let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for &(x, y) in pairs.iter().flat_map(|&(j, _, _)| &form.lines[j]) {
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
    }
    let sure = |span: f32| (span / form.size / SPAN).clamp(0.0, 1.0);
    let (across, down) = (sure(high.0 - low.0), sure(high.1 - low.1));
    let smallest = SCALES.0 * square.scale;
    let scale = |direction: f32| {
        let tight = placed.scale * (TIGHTER.1 + direction * (TIGHTER.0 - TIGHTER.1));
        smallest + across.max(down) * (tight - smallest).max(0.0)
    };
    let (sx, sy) = (scale(across), scale(down));
    let side = KANJIVG_SIDE * square.scale;
    let mut out = (OUTSIDE * side, None);
    for &(x, y) in form.lines[k + 1..].iter().flatten() {
        let (x, y) = (middle.0 + (x - sum.0) * sx - square.offset.0, middle.1 + (y - sum.1) * sy - square.offset.1);
        for (by, s) in [(-x, Side::Left), (-y, Side::Top), (x - side, Side::Right), (y - side, Side::Bottom)] {
            if by > out.0 {
                out = (by, Some(s));
            }
        }
    }
    out.1
}

/// How far `written` is from `form`'s `j`th stroke placed by `frame`, of the character's size
/// there, forward and the other way round
fn distances(form: &Strokes, j: usize, frame: Frame, written: &Shape) -> (f32, f32) {
    let meant = frame.shape(&form.shapes[j]);
    let size = form.size * frame.scale;
    (apart(written, &meant, false) / size, apart(written, &meant, true) / size)
}

/// Whether the strokes written before the last were right in `form` placed by `frame`
fn fits_before(form: &Strokes, frame: Frame, written: &[Shape]) -> bool {
    written.iter().enumerate().all(|(i, w)| i < form.shapes.len() && distances(form, i, frame, w).0 <= BEFORE_WITHIN)
}

/// The frame for checking stroke `k` written as `written[k]` as `form`'s `j`th: by the strokes
/// before it, and by itself too while those are too small to say how big the character is (the
/// first, a kana's dots), as then only where they are from each other says where it goes
fn frame_for(form: &Strokes, written: &[Shape], k: usize, j: usize, reversed: bool, square: Frame) -> Frame {
    let mut pairs: Vec<(usize, &Shape, bool)> = written[..k].iter().enumerate().map(|(i, w)| (i, w, false)).collect();
    if extent(form.lines[..k].iter()) / form.size < SPAN {
        pairs.push((j, &written[k], reversed));
    }
    fit(form, &pairs, square)
}

/// What the last of `strokes` (written in a pad `width` × `height`, the ones before it right) is
/// for `character`, in the form it fits best; None if its strokes aren't known or nothing's written
pub fn check_stroke(strokes: &[Vec<Point>], width: f32, height: f32, character: &str) -> Option<StrokeChecked> {
    check_stroke_in(StrokeForms::app(), strokes, width, height, character)
}

fn check_stroke_in(source: &StrokeForms, strokes: &[Vec<Point>], width: f32, height: f32, character: &str) -> Option<StrokeChecked> {
    let forms = forms_of(source, character);
    let strokes: Vec<&Vec<Point>> = strokes.iter().filter(|s| !s.is_empty()).collect();
    if forms.is_empty() || strokes.is_empty() {
        return None;
    }
    let written: Vec<Shape> = strokes.iter().map(|s| resample(s)).collect();
    let k = written.len() - 1;
    let square = square(width, height);
    // Each form's: whether the strokes before fit it, the verdict's rank, how far, the result
    let mut best: Option<((u8, u8, f32), StrokeChecked)> = None;
    for form in &forms {
        let total = form.shapes.len();
        let (key, checked) = if k >= total {
            let frame = frame_for(form, &written, total.min(k), 0, false, square);
            let before = fits_before(form, frame, &written[..total]);
            (
                (u8::from(!before), 5, 0.0),
                StrokeChecked {
                    verdict: Verdict::Extra,
                    stroke: k,
                    meant: Vec::new(),
                    form: form.name.clone(),
                    total,
                    done: false,
                },
            )
        } else {
            let forward = frame_for(form, &written, k, k, false, square);
            let backward = frame_for(form, &written, k, k, true, square);
            let before = fits_before(form, forward, &written[..k]);
            let (ahead, _) = distances(form, k, forward, &written[k]);
            let (_, behind) = distances(form, k, backward, &written[k]);
            let near = ahead.min(behind);
            let size = form.size * forward.scale;
            let pairs = |n: usize| -> Vec<(usize, &Shape, bool)> { written[..n].iter().enumerate().map(|(i, w)| (i, w, false)).collect() };
            let dot = written[k].length / size < DOT || form.shapes[k].length / form.size < DOT;
            let (verdict, rank, distance) = if near <= WITHIN {
                if !dot && behind + REVERSED_BY < ahead {
                    (Verdict::Direction, 2, behind)
                } else {
                    match no_room(form, &pairs(k + 1), k, square) {
                        Some(side) => (Verdict::NoRoom { side }, 1, near),
                        None => (Verdict::Right, 0, near),
                    }
                }
            } else {
                // Another stroke still to come, the nearest
                (k + 1..total)
                    .map(|j| {
                        let (a, _) = distances(form, j, frame_for(form, &written, k, j, false, square), &written[k]);
                        let (_, b) = distances(form, j, frame_for(form, &written, k, j, true, square), &written[k]);
                        (j, a.min(b))
                    })
                    .filter(|&(_, d)| d <= WITHIN)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or((Verdict::Shape, 4, near), |(j, d)| (Verdict::Order { stroke: j }, 3, d))
            };
            // Without room, the stroke to write again: this one if those before it leave some
            let over = matches!(verdict, Verdict::NoRoom { .. }) && (k == 0 || no_room(form, &pairs(k), k - 1, square).is_some());
            let (stroke, frame) = if over { (0, square) } else { (k, forward) };
            let meant = form.lines[stroke].iter().map(|&p| frame.at(p)).collect();
            (
                (u8::from(!before), rank, distance),
                StrokeChecked {
                    verdict,
                    stroke,
                    meant,
                    form: form.name.clone(),
                    total,
                    done: verdict == Verdict::Right && k + 1 == total,
                },
            )
        };
        // The forms in order, so the main one wins a tie
        if best.as_ref().is_none_or(|(b, _)| (key.0, key.1) < (b.0, b.1) || ((key.0, key.1) == (b.0, b.1) && key.2 + 1e-6 < b.2)) {
            best = Some((key, checked));
        }
    }
    best.map(|(_, c)| c)
}

/// `character`'s strokes where they'd be written, for `strokes` written so far (right) in a pad
/// `width` × `height`: in the form they fit best, the main one for none; None if they aren't known
pub fn guide(strokes: &[Vec<Point>], width: f32, height: f32, character: &str) -> Option<Guide> {
    guide_in(StrokeForms::app(), strokes, width, height, character)
}

fn guide_in(source: &StrokeForms, strokes: &[Vec<Point>], width: f32, height: f32, character: &str) -> Option<Guide> {
    let forms = forms_of(source, character);
    let written: Vec<Shape> = strokes.iter().filter(|s| !s.is_empty()).map(|s| resample(s)).collect();
    let square = square(width, height);
    let n = written.len();
    let placed = forms
        .iter()
        .map(|form| {
            let frame = if n == 0 || n > form.shapes.len() {
                square
            } else {
                let pairs: Vec<(usize, &Shape, bool)> = written.iter().enumerate().map(|(i, w)| (i, w, false)).collect();
                fit(form, &pairs, square)
            };
            let off: f32 = written
                .iter()
                .enumerate()
                .map(|(i, w)| if i < form.shapes.len() { distances(form, i, frame, w).0 } else { 1.0 })
                .sum();
            (form, frame, n > form.shapes.len(), off)
        })
        .min_by(|a, b| a.2.cmp(&b.2).then(a.3.total_cmp(&b.3)))?;
    let (form, frame, _, _) = placed;
    Some(Guide {
        form: form.name.clone(),
        strokes: form.lines.iter().map(|l| l.iter().map(|&p| frame.at(p)).collect()).collect(),
    })
}

#[cfg(test)]
#[path = "handwriting_practice_tests.rs"]
mod tests;
