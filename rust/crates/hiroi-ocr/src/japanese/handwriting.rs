//! Kanji written by hand, found by their strokes: each form KanjiVG has of a kanji ([StrokeForms]:
//! its main one, written by hand as in 楷書, the shapes of other lists, the same strokes in another
//! order) is a template of its strokes in the order they're written, and what's written is compared
//! with the templates of about as many strokes, a kanji as near as its nearest form. Both are fitted in a box of side 1 (each its own box made
//! square around its middle), each stroke taken at [POINTS] points evenly along it, and a stroke
//! is as far from another as those points are on average.
//!
//! The strokes are paired as they match best, whatever order they were written in and either way
//! round (the Hungarian method on their distances), a stroke left over costing [UNMATCHED]. In
//! strict mode each stroke written out of order or the wrong way round costs [STRICT] more, so a
//! kanji written as it's meant to be comes before one that isn't; [Templates::check] says which
//! strokes those were, in the form they were nearest to; kana have templates for it too, but aren't
//! found. [practice] checks one stroke at a time, as it's written.
//!
//! [picture] draws what's written for OCR's recognizer to read instead (`PaddleOcr::read_character`).

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

#[cfg(test)]
use crate::japanese::kanji_strokes::KanjiStrokes;
use crate::japanese::stroke_forms::StrokeForms;
use crate::japanese::written_kanji;
use crate::ocr::paddle_ocr::Picture;

/// A point where it was written: x to the right, y down
pub type Point = (f32, f32);

/// How many points along each stroke it's compared at
const POINTS: usize = 16;

/// How many strokes more or fewer than a kanji has what's written is still compared with it
const STROKES_OFF: usize = 2;

/// What a stroke without one to pair it with costs, in the box of side 1: about as much as a stroke
/// in the wrong place
const UNMATCHED: f32 = 0.3;

/// What each stroke written out of order or the wrong way round costs more in strict mode: as much
/// as a kanji that looks a little different (古 for 右), more than a shaky hand's (0.03 to 0.04)
const STRICT: f32 = 0.15;

/// A stroke shorter than this (of the box's side) is a dot, which has no way round to get wrong
const DOT: f32 = 0.15;

/// How far a stroke paired with one of the kanji's may be from it on average (of the box's side)
/// and still be that stroke: more than a shaky hand's, less than another stroke's
const SHAPE: f32 = 0.2;

/// How much nearer a stroke must be to its pair the other way round to be written so
const REVERSED_BY: f32 = 0.05;

/// The box's smallest side, of the pad's (a template's: of KanjiVG's 109): a dot or a short line
/// isn't blown up to fill the box
const SMALLEST: f32 = 0.15;

/// How many points each piece of a curve is taken at
const CURVE_STEPS: usize = 8;

/// The margin around what's written in [picture], of its box's side
const MARGIN: f32 = 0.15;

/// How thick the strokes are drawn in [picture], of its height
const PEN: f32 = 1.0 / 14.0;

/// KanjiVG's box
const KANJIVG_SIDE: f32 = 109.0;

/// A stroke at [POINTS] points evenly along it, in the box of side 1, and how long it is there
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    points: [Point; POINTS],
    length: f32,
}

/// Strokes fitted in the box of side 1: their box made square (at least `smallest` wide) around
/// its middle, which goes to the box's
#[derive(Debug, Clone)]
struct Fitted {
    shapes: Vec<Shape>,
    middle: Point,
    side: f32,
}

impl Fitted {
    fn new(strokes: &[Vec<Point>], smallest: f32) -> Fitted {
        let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in strokes.iter().flatten() {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        let side = (right - left).max(bottom - top).max(smallest).max(f32::EPSILON);
        let mut fitted = Fitted {
            shapes: Vec::new(),
            middle: ((left + right) / 2.0, (top + bottom) / 2.0),
            side,
        };
        fitted.shapes = strokes
            .iter()
            .map(|s| resample(&s.iter().map(|&p| fitted.inside(p)).collect::<Vec<_>>()))
            .collect();
        fitted
    }

    /// Where `p` is in the box of side 1
    fn inside(&self, p: Point) -> Point {
        ((p.0 - self.middle.0) / self.side + 0.5, (p.1 - self.middle.1) / self.side + 0.5)
    }

    /// Where `p` of the box of side 1 is where these strokes were written
    fn outside(&self, p: Point) -> Point {
        ((p.0 - 0.5) * self.side + self.middle.0, (p.1 - 0.5) * self.side + self.middle.1)
    }
}

/// A form of a character's strokes, fitted
#[derive(Debug, Clone)]
struct Template {
    kanji: String,
    /// Its place among the character's forms ([StrokeForms::of]), 0 for the main one
    form: usize,
    /// Whether handwriting finds it: a kanji or radical, not a kana
    found: bool,
    strokes: Fitted,
}

/// A stroke written wrongly, as [Templates::check] finds it, its strokes counted from 0
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mistake {
    /// Written as the `written`th stroke, it's the kanji's `stroke`th
    Order { written: usize, stroke: usize },
    /// The `written`th stroke, the kanji's `stroke`th, was written the other way round
    Direction { written: usize, stroke: usize },
    /// The `written`th stroke isn't one of the kanji's
    Extra { written: usize },
    /// The kanji's `stroke`th stroke wasn't written
    Missing { stroke: usize },
    /// The `written`th stroke, paired with the kanji's `stroke`th, doesn't look like it
    Shape { written: usize, stroke: usize },
}

/// A kanji [Templates::candidates] found, and how many strokes were written wrongly for it: out of
/// order or the other way round
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub kanji: String,
    pub mistakes: usize,
}

/// What [Templates::check] found: the `mistakes` (by the stroke written, those missing last), the
/// kanji's `strokes` in order as they'd be written where the strokes were, to show them, and the
/// `form` they were compared with, as KanjiVG names it (empty for the main one)
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub mistakes: Vec<Mistake>,
    pub strokes: Vec<Vec<Point>>,
    pub form: String,
}

/// The strokes written paired with a kanji's
struct Comparison {
    /// How far apart they are on average, a stroke left over counting [UNMATCHED]
    distance: f32,
    /// Each stroke written's pair among the kanji's, if it has one
    pairs: Vec<Option<usize>>,
    /// How far each stroke written is from its pair, either way round
    apart: Vec<f32>,
    /// The strokes written out of order (not in the longest run of pairs in the kanji's order)
    out_of_order: Vec<usize>,
    /// The strokes written the other way round
    reversed: Vec<usize>,
}

impl Comparison {
    fn mistakes(&self) -> usize {
        self.out_of_order.len() + self.reversed.len()
    }
}

/// The characters KanjiVG has strokes for, each form a template: the kanji and radicals to find
/// one written by hand among them, and the kana to check
pub struct Templates<'a> {
    source: &'a StrokeForms,
    /// By character, each one's forms in order
    templates: Vec<Template>,
    /// Where each character's are in `templates`
    by_character: HashMap<String, Range<usize>>,
    /// How many kanji and radicals there are
    found: usize,
}

static APP: LazyLock<Templates<'static>> = LazyLock::new(|| Templates::new(StrokeForms::app()));

impl<'a> Templates<'a> {
    /// The characters in `source`, each form a template
    pub fn new(source: &'a StrokeForms) -> Templates<'a> {
        Templates::of(source, source.characters())
    }

    /// Only `characters` of `source`, each form a template: to check one quickly, without making
    /// them all
    pub fn of<'c>(source: &'a StrokeForms, characters: impl IntoIterator<Item = &'c str>) -> Templates<'a> {
        let mut characters: Vec<&str> = characters.into_iter().collect();
        characters.sort_unstable();
        characters.dedup();
        let mut templates = Vec::new();
        let mut by_character = HashMap::new();
        let mut found = 0;
        for c in characters {
            let start = templates.len();
            let kanji = written_kanji::of(c).as_deref() == Some(c);
            for (form, f) in source.of(c).iter().enumerate() {
                let strokes: Vec<Vec<Point>> = f.strokes.iter().map(|d| polyline(d)).collect();
                if !strokes.is_empty() && strokes.iter().all(|s| !s.is_empty()) {
                    templates.push(Template {
                        kanji: c.to_string(),
                        form,
                        found: kanji,
                        strokes: Fitted::new(&strokes, SMALLEST * KANJIVG_SIDE),
                    });
                }
            }
            if templates.len() > start {
                by_character.insert(c.to_string(), start..templates.len());
                found += usize::from(kanji);
            }
        }
        Templates {
            source,
            templates,
            by_character,
            found,
        }
    }

    /// The app's ([StrokeForms::app]), made once (on a background thread: it takes a moment)
    pub fn app() -> &'static Templates<'static> {
        &APP
    }

    /// How many kanji and radicals there are to find
    pub fn len(&self) -> usize {
        self.found
    }

    pub fn is_empty(&self) -> bool {
        self.found == 0
    }

    /// Whether `character`'s strokes are known, to check
    pub fn has(&self, character: &str) -> bool {
        self.by_character.contains_key(character)
    }

    /// The `count` kanji the `strokes` written in a pad `width` × `height` are likeliest to be,
    /// the likeliest first; in `strict` mode those written in their order and each stroke the right
    /// way round before others ([Templates::candidates])
    pub fn recognize(&self, strokes: &[Vec<Point>], width: f32, height: f32, strict: bool, count: usize) -> Vec<String> {
        self.candidates(strokes, width, height, strict, count)
            .into_iter()
            .map(|c| c.kanji)
            .collect()
    }

    /// As [Templates::recognize], each kanji with how many strokes were written wrongly for it. In
    /// `strict` mode the kanji the strokes look most like comes second at the latest, though it was
    /// written wrongly, so that it can be checked ([Templates::check]).
    pub fn candidates(&self, strokes: &[Vec<Point>], width: f32, height: f32, strict: bool, count: usize) -> Vec<Candidate> {
        let strokes: Vec<Vec<Point>> = strokes.iter().filter(|s| !s.is_empty()).cloned().collect();
        if strokes.is_empty() || count == 0 {
            return Vec::new();
        }
        let written = Fitted::new(&strokes, SMALLEST * width.max(height));
        let n = written.shapes.len();
        // Each form's score, how far its strokes are, how many were written wrongly
        let mut scored: Vec<(f32, f32, usize, &str)> = self
            .templates
            .iter()
            .filter(|t| t.found && t.strokes.shapes.len().abs_diff(n) <= STROKES_OFF)
            .map(|t| {
                let c = compare(&written.shapes, &t.strokes.shapes);
                let mistakes = c.mistakes();
                let score = if strict {
                    c.distance + STRICT * mistakes as f32
                } else {
                    c.distance
                };
                (score, c.distance, mistakes, t.kanji.as_str())
            })
            .collect();
        let nearest = scored
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.3.cmp(b.3)))
            .map(|s| s.3);
        scored.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.3.cmp(b.3)));
        // A kanji as its nearest form
        let mut seen = HashSet::new();
        scored.retain(|s| seen.insert(s.3));
        let mut found: Vec<Candidate> = scored
            .iter()
            .map(|s| Candidate {
                kanji: s.3.to_string(),
                mistakes: s.2,
            })
            .collect();
        if strict && let Some(nearest) = nearest {
            let at = found.iter().position(|c| c.kanji == nearest).unwrap_or(0);
            if at > 1 {
                let candidate = found.remove(at);
                found.insert(1, candidate);
            }
        }
        found.truncate(count);
        found
    }

    /// How the `strokes` written in a pad `width` × `height` differ from `kanji`'s as it's meant to
    /// be written, in the form they make the fewest mistakes in (the nearer one where they make as
    /// many, the main one before others); None if its strokes aren't known
    pub fn check(&self, strokes: &[Vec<Point>], width: f32, height: f32, kanji: &str) -> Option<Checked> {
        let templates = &self.templates[self.by_character.get(kanji)?.clone()];
        let strokes: Vec<Vec<Point>> = strokes.iter().filter(|s| !s.is_empty()).cloned().collect();
        if strokes.is_empty() {
            return Some(Checked {
                mistakes: Vec::new(),
                strokes: Vec::new(),
                form: String::new(),
            });
        }
        let written = Fitted::new(&strokes, SMALLEST * width.max(height));
        let (template, mistakes, _) = templates
            .iter()
            .map(|t| {
                let c = compare(&written.shapes, &t.strokes.shapes);
                (t, mistakes(&c, t.strokes.shapes.len()), c.distance)
            })
            .min_by(|a, b| a.1.len().cmp(&b.1.len()).then(a.2.total_cmp(&b.2)))?;
        let form = self.source.of(kanji).into_iter().nth(template.form)?;
        let strokes = form
            .strokes
            .iter()
            .map(|d| polyline(d).iter().map(|&p| written.outside(template.strokes.inside(p))).collect())
            .collect();
        Some(Checked {
            mistakes,
            strokes,
            form: form.name,
        })
    }
}

/// The strokes written wrongly in `c`, for a kanji of `strokes` strokes: by the stroke written,
/// those missing last
fn mistakes(c: &Comparison, strokes: usize) -> Vec<Mistake> {
    let mut mistakes = Vec::new();
    for (i, pair) in c.pairs.iter().enumerate() {
        match *pair {
            None => mistakes.push(Mistake::Extra { written: i }),
            Some(j) if c.apart[i] > SHAPE => mistakes.push(Mistake::Shape { written: i, stroke: j }),
            Some(j) if c.out_of_order.contains(&i) => mistakes.push(Mistake::Order { written: i, stroke: j }),
            Some(j) if c.reversed.contains(&i) => mistakes.push(Mistake::Direction { written: i, stroke: j }),
            Some(_) => {}
        }
    }
    for j in 0..strokes {
        if !c.pairs.contains(&Some(j)) {
            mistakes.push(Mistake::Missing { stroke: j });
        }
    }
    mistakes
}

/// The strokes written paired with the kanji's as they match best, either way round
fn compare(written: &[Shape], template: &[Shape]) -> Comparison {
    let (n, m) = (written.len(), template.len());
    let size = n.max(m);
    let mut forward = vec![0f32; n * m];
    let mut backward = vec![0f32; n * m];
    let mut cost = vec![UNMATCHED as f64; size * size];
    for i in 0..n {
        for j in 0..m {
            forward[i * m + j] = apart(&written[i], &template[j], false);
            backward[i * m + j] = apart(&written[i], &template[j], true);
            cost[i * size + j] = forward[i * m + j].min(backward[i * m + j]) as f64;
        }
    }
    let columns = assignment(&cost, size);
    let distance = (0..size).map(|i| cost[i * size + columns[i]]).sum::<f64>() as f32 / size as f32;
    let pairs: Vec<Option<usize>> = (0..n).map(|i| Some(columns[i]).filter(|&j| j < m)).collect();
    let apart = (0..n).map(|i| pairs[i].map_or(0.0, |j| cost[i * size + j] as f32)).collect();
    let out_of_order = out_of_order(&pairs);
    let reversed = (0..n)
        .filter(|&i| {
            pairs[i].is_some_and(|j| {
                forward[i * m + j] - backward[i * m + j] > REVERSED_BY && written[i].length >= DOT && template[j].length >= DOT
            })
        })
        .collect();
    Comparison {
        distance,
        pairs,
        apart,
        out_of_order,
        reversed,
    }
}

/// The strokes written whose pairs aren't in the longest run of pairs in the kanji's order (the
/// first such run, where there are several)
fn out_of_order(pairs: &[Option<usize>]) -> Vec<usize> {
    let paired: Vec<(usize, usize)> = pairs.iter().enumerate().filter_map(|(i, p)| p.map(|j| (i, j))).collect();
    // The longest run ending at each pair, and the pair before it in that run
    let mut length = vec![1usize; paired.len()];
    let mut before = vec![None; paired.len()];
    for k in 0..paired.len() {
        for l in 0..k {
            if paired[l].1 < paired[k].1 && length[l] + 1 > length[k] {
                length[k] = length[l] + 1;
                before[k] = Some(l);
            }
        }
    }
    let mut in_order = vec![false; paired.len()];
    let mut k = (0..paired.len()).max_by_key(|&k| (length[k], std::cmp::Reverse(k)));
    while let Some(i) = k {
        in_order[i] = true;
        k = before[i];
    }
    paired.iter().zip(in_order).filter(|(_, ok)| !ok).map(|((i, _), _)| *i).collect()
}

/// How far apart two strokes are on average along them, `b` taken the other way round if `reversed`
fn apart(a: &Shape, b: &Shape, reversed: bool) -> f32 {
    let mut sum = 0.0;
    for k in 0..POINTS {
        let p = a.points[k];
        let q = b.points[if reversed { POINTS - 1 - k } else { k }];
        sum += ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt();
    }
    sum / POINTS as f32
}

/// The cheapest way to give each row of the square matrix `cost` (`n` × `n`, row by row) a column
/// of its own (the Hungarian method, with potentials): each row's column
fn assignment(cost: &[f64], n: usize) -> Vec<usize> {
    // 1-based inside, 0 a column no row has yet
    let mut u = vec![0f64; n + 1];
    let mut v = vec![0f64; n + 1];
    let mut row_of = vec![0usize; n + 1];
    let mut way = vec![0usize; n + 1];
    for i in 1..=n {
        row_of[0] = i;
        let mut j0 = 0;
        let mut least = vec![f64::INFINITY; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = row_of[j0];
            let mut delta = f64::INFINITY;
            let mut j1 = 0;
            for j in 1..=n {
                if !used[j] {
                    let reduced = cost[(i0 - 1) * n + (j - 1)] - u[i0] - v[j];
                    if reduced < least[j] {
                        least[j] = reduced;
                        way[j] = j0;
                    }
                    if least[j] < delta {
                        delta = least[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[row_of[j]] += delta;
                    v[j] -= delta;
                } else {
                    least[j] -= delta;
                }
            }
            j0 = j1;
            if row_of[j0] == 0 {
                break;
            }
        }
        while j0 != 0 {
            let j1 = way[j0];
            row_of[j0] = row_of[j1];
            j0 = j1;
        }
    }
    let mut columns = vec![0; n];
    for j in 1..=n {
        if row_of[j] > 0 {
            columns[row_of[j] - 1] = j - 1;
        }
    }
    columns
}

/// `points` at [POINTS] points evenly along them
fn resample(points: &[Point]) -> Shape {
    let segment = |k: usize| {
        let (a, b) = (points[k], points[k + 1]);
        ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt()
    };
    let total: f32 = (0..points.len().saturating_sub(1)).map(segment).sum();
    let Some(&first) = points.first() else {
        return Shape {
            points: [(0.0, 0.0); POINTS],
            length: 0.0,
        };
    };
    if total < 1e-6 {
        return Shape {
            points: [first; POINTS],
            length: 0.0,
        };
    }
    let mut out = [first; POINTS];
    let (mut k, mut walked) = (0, 0.0);
    for (n, point) in out.iter_mut().enumerate() {
        let target = total * n as f32 / (POINTS - 1) as f32;
        while k < points.len() - 2 && walked + segment(k) < target {
            walked += segment(k);
            k += 1;
        }
        let length = segment(k);
        let t = if length > 0.0 {
            ((target - walked) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (a, b) = (points[k], points[k + 1]);
        *point = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    }
    Shape {
        points: out,
        length: total,
    }
}

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z]|-?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:e-?[0-9]+)?").unwrap());

/// The points along an SVG path, each piece of a curve at [CURVE_STEPS] points: KanjiVG's M, L, H,
/// V, C, S, Q, T and Z, absolute and relative. Empty for one that can't be read.
fn polyline(d: &str) -> Vec<Point> {
    let tokens: Vec<&str> = TOKEN.find_iter(d).map(|m| m.as_str()).collect();
    let is_letter = |t: &str| t.starts_with(|c: char| c.is_ascii_alphabetic());
    let mut out: Vec<Point> = Vec::new();
    let (mut x, mut y, mut start) = (0f32, 0f32, (0f32, 0f32));
    // The last curve's second control point, and whether it was a cubic one (C, S) or a quadratic one (Q, T)
    let mut control: Option<(Point, bool)> = None;
    let mut command = 'M';
    let mut i = 0;
    while i < tokens.len() {
        if is_letter(tokens[i]) {
            command = tokens[i].chars().next().unwrap_or('M');
            i += 1;
        }
        let upper = command.to_ascii_uppercase();
        if upper == 'Z' {
            (x, y) = start;
            out.push(start);
            control = None;
            // Numbers after a Z (none in KanjiVG) would be read again and again
            if tokens.get(i).is_some_and(|t| !is_letter(t)) {
                break;
            }
            continue;
        }
        let count = match upper {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            _ => return Vec::new(),
        };
        if i + count > tokens.len() || tokens[i..i + count].iter().any(|t| is_letter(t)) {
            break;
        }
        let n: Vec<f32> = tokens[i..i + count].iter().map(|t| t.parse().unwrap_or(0.0)).collect();
        i += count;
        let (bx, by) = if command.is_ascii_lowercase() { (x, y) } else { (0.0, 0.0) };
        let here = (x, y);
        // The control point the last curve's mirrors, for S and T
        let mirrored = |cubic: bool| match control {
            Some((c, was_cubic)) if was_cubic == cubic => (2.0 * x - c.0, 2.0 * y - c.1),
            _ => here,
        };
        match upper {
            'M' => {
                (x, y) = (bx + n[0], by + n[1]);
                start = (x, y);
                out.push(start);
                command = if command.is_ascii_lowercase() { 'l' } else { 'L' };
                control = None;
            }
            'L' | 'H' | 'V' => {
                match upper {
                    'L' => (x, y) = (bx + n[0], by + n[1]),
                    'H' => x = bx + n[0],
                    _ => y = by + n[0],
                }
                out.push((x, y));
                control = None;
            }
            'C' | 'S' => {
                let (c1, c2, end) = if upper == 'C' {
                    ((bx + n[0], by + n[1]), (bx + n[2], by + n[3]), (bx + n[4], by + n[5]))
                } else {
                    (mirrored(true), (bx + n[0], by + n[1]), (bx + n[2], by + n[3]))
                };
                for s in 1..=CURVE_STEPS {
                    let t = s as f32 / CURVE_STEPS as f32;
                    let r = 1.0 - t;
                    let (a, b, c, e) = (r * r * r, 3.0 * r * r * t, 3.0 * r * t * t, t * t * t);
                    out.push((
                        a * here.0 + b * c1.0 + c * c2.0 + e * end.0,
                        a * here.1 + b * c1.1 + c * c2.1 + e * end.1,
                    ));
                }
                (x, y) = end;
                control = Some((c2, true));
            }
            _ => {
                let (q, end) = if upper == 'Q' {
                    ((bx + n[0], by + n[1]), (bx + n[2], by + n[3]))
                } else {
                    (mirrored(false), (bx + n[0], by + n[1]))
                };
                for s in 1..=CURVE_STEPS {
                    let t = s as f32 / CURVE_STEPS as f32;
                    let r = 1.0 - t;
                    out.push((
                        r * r * here.0 + 2.0 * r * t * q.0 + t * t * end.0,
                        r * r * here.1 + 2.0 * r * t * q.1 + t * t * end.1,
                    ));
                }
                (x, y) = end;
                control = Some((q, false));
            }
        }
    }
    out
}

/// `kanji`'s strokes as KanjiVG has them (in its 109 × 109 box), each the points along it, in its
/// main form; None if they aren't known
pub fn kanjivg_strokes(kanji: &str) -> Option<Vec<Vec<Point>>> {
    Some(StrokeForms::app().of(kanji).first()?.strokes.iter().map(|d| polyline(d)).collect())
}

/// What's written in a pad `width` × `height`, drawn as OCR reads text: black strokes on white,
/// in a square `side` pixels wide around them with a margin
pub fn picture(strokes: &[Vec<Point>], width: f32, height: f32, side: i32) -> Picture {
    let side = side.max(8);
    let strokes: Vec<&Vec<Point>> = strokes.iter().filter(|s| !s.is_empty()).collect();
    let mut pixels = vec![-1i32; (side * side) as usize];
    if strokes.is_empty() {
        return Picture::new(side, side, pixels);
    }
    let fitted = Fitted::new(
        &strokes.iter().map(|s| (*s).clone()).collect::<Vec<_>>(),
        SMALLEST * width.max(height),
    );
    let scale = side as f32 / (fitted.side * (1.0 + 2.0 * MARGIN));
    let at = |p: Point| {
        (
            (p.0 - fitted.middle.0) * scale + side as f32 / 2.0,
            (p.1 - fitted.middle.1) * scale + side as f32 / 2.0,
        )
    };
    let segments: Vec<(Point, Point)> = strokes
        .iter()
        .flat_map(|s| {
            let points: Vec<Point> = s.iter().map(|&p| at(p)).collect();
            if points.len() == 1 {
                vec![(points[0], points[0])]
            } else {
                points.windows(2).map(|w| (w[0], w[1])).collect()
            }
        })
        .collect();
    let radius = side as f32 * PEN / 2.0;
    for y in 0..side {
        for x in 0..side {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let d = segments.iter().map(|&(a, b)| to_segment(p, a, b)).fold(f32::INFINITY, f32::min);
            let ink = (radius + 0.5 - d).clamp(0.0, 1.0);
            let grey = (255.0 * (1.0 - ink)).round() as i32;
            pixels[(y * side + x) as usize] = (0xff << 24) | (grey << 16) | (grey << 8) | grey;
        }
    }
    Picture::new(side, side, pixels)
}

/// How far `p` is from the segment from `a` to `b`
fn to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

#[path = "handwriting_practice.rs"]
pub mod practice;

#[cfg(test)]
#[path = "handwriting_tests.rs"]
mod tests;
