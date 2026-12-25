//! Port of the Kotlin core's `ocr/TextLooks.kt`.
//!
//! How a line of text looks in its picture, so what OCR read can be drawn over it alike (Google
//! Lens does this): the colour of its strokes, of an outline or shadow around them, how thick they
//! are, and where each character's ink is.
//!
//! The text's colours are those far more common along the middle of the line than along its
//! edges: a busy picture (leaves behind a subtitle, the board a sign is on) is at both, the text
//! mostly in the middle. Of two such colours, the outline is the one around the other, which the
//! picture is around; a colour between the text's and the picture's is only their blend at a
//! stroke's edge. Around strokes without an outline, a ring darker (or lighter) than the picture
//! is their shadow.

use crate::ocr::paddle_ocr::{Picture, round_f32};
use crate::screen_source::BoxF;
use crate::screen_text::TextLook;

/// `crop`'s text: `mask` is where it differs from the crop's edges' usual colour, `background`;
/// `neighbours` is ink of the lines beside it reaching in, left out; `cells` each character's
/// part of the crop (left, right, top, bottom; None for a space). The crop is a row's, or a
/// column's (`sides`: its neighbours are left and right of it). The glyphs' boxes are in the
/// crop's coordinates. None without any ink.
pub(crate) fn measure(
    crop: &Picture,
    mask: &[bool],
    neighbours: &[bool],
    background: i32,
    cells: &[Option<[i32; 4]>],
    sides: bool,
) -> Option<TextLook> {
    let w = crop.width;
    let h = crop.height;
    let pixels = &crop.pixels;
    let across = if sides { w } else { h };
    let present: Vec<&[i32; 4]> = cells.iter().flatten().collect();
    if present.is_empty() {
        return None;
    }
    // Along the line, where its characters are; across it, its middle and its edges
    let from = present.iter().map(|c| if sides { c[2] } else { c[0] }).min().unwrap_or(0).max(0);
    let to = present.iter().map(|c| if sides { c[3] } else { c[1] }).max().unwrap_or(0).min(if sides { h } else { w });
    let size = (w * h) as usize;
    let mut middle = vec![0i32; size];
    let mut inside = 0i32;
    let mut outside = 0i32;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if neighbours[i] {
                continue;
            }
            let a = if sides { x } else { y };
            let b = if sides { y } else { x };
            let a_f = a as f32;
            if a_f >= across as f32 * MIDDLE && a_f < across as f32 * (1.0 - MIDDLE) && (from..to).contains(&b) {
                middle[i] = 1;
                inside += 1;
            } else if a_f < across as f32 * EDGE || a_f >= across as f32 * (1.0 - EDGE) {
                middle[i] = -1;
                outside += 1;
            }
        }
    }
    if inside == 0 || outside == 0 {
        return fallback(crop, mask, background, cells);
    }
    let mut within = vec![0i32; BINS];
    let mut without = vec![0i32; BINS];
    for (i, &m) in middle.iter().enumerate() {
        match m {
            1 => within[bin(pixels[i])] += 1,
            -1 => without[bin(pixels[i])] += 1,
            _ => {}
        }
    }
    // The picture's usual colour at the line's edges
    let edge_bin = first_max(&blur(&without.iter().map(|&n| n as f32).collect::<Vec<_>>()));
    let around = refine(pixels, &middle, -1, centre(edge_bin), &[]);
    // How much more common each colour is in the middle than at the edges
    let ratio = inside as f32 / outside as f32;
    let near = blur(&(0..BINS).map(|k| within[k] as f32 - without[k] as f32 * ratio).collect::<Vec<_>>());
    let top = first_max(&near);
    if near[top] < inside as f32 * STANDS_OUT {
        return fallback(crop, mask, background, cells);
    }
    let first = refine(pixels, &middle, 1, centre(top), &[around]);
    // Another colour of the text's, not a blend of its and the picture's
    let mut second: Option<i32> = None;
    let mut best = (near[top] * SECOND).max(inside as f32 * STANDS_OUT);
    for (k, &n) in near.iter().enumerate() {
        if n < best || distance(centre(k), first) < APART {
            continue;
        }
        best = n;
        second = Some(centre(k));
    }
    let second = second
        .map(|s| refine(pixels, &middle, 1, s, &[first, around]))
        .filter(|&s| distance(s, first) >= APART && from_segment(s, first, around) > BLEND);
    // Which is around which: the outline's around the fill, the picture around the outline
    let mut fill = first;
    let mut outline: Option<i32> = None;
    if let Some(second) = second {
        let limit = LABEL.min(distance(first, second) / 2);
        let label: Vec<u8> = (0..size)
            .map(|i| {
                let p = pixels[i];
                let d1 = distance(p, first);
                let d2 = distance(p, second);
                if neighbours[i] {
                    NONE
                } else if d1 <= limit && d1 <= d2 {
                    FIRST
                } else if d2 <= limit {
                    SECOND_COLOUR
                } else if from_segment(p, first, second) <= BLEND {
                    NONE
                } else {
                    PICTURE
                }
            })
            .collect();
        let one = surrounded(&label, w, h, FIRST, SECOND_COLOUR);
        let two = surrounded(&label, w, h, SECOND_COLOUR, FIRST);
        let first_inside = one.share <= two.share;
        let (inner, outer) = if first_inside { (&one, &two) } else { (&two, &one) };
        if inner.share < INNER && outer.share > inner.share + OUTER && outer.count as f32 >= inner.count as f32 * MIN_OUTLINE {
            fill = if first_inside { first } else { second };
            outline = Some(if first_inside { second } else { first });
        }
    }
    // Thin strokes are mostly their edges' blend with the picture: their colour is that of their middles
    if outline.is_none() {
        fill = purest(pixels, &middle, fill, around);
    }
    // The fill's strokes: the pixels at least half its colour, and more it than the picture's, in the
    // characters' cells; those of the lines beside it are told by touching the crop's edges in it
    let mut in_cells = vec![false; size];
    for cell in &present {
        for y in cell[2].max(0)..cell[3].min(h) {
            for x in cell[0].max(0)..cell[1].min(w) {
                in_cells[(y * w + x) as usize] = true;
            }
        }
    }
    let half = MIN_HALF.max(distance(fill, outline.unwrap_or(around)) / 2);
    let mut strokes: Vec<bool> = (0..size)
        .map(|i| {
            in_cells[i] && {
                let d = distance(pixels[i], fill);
                d <= half && d < distance(pixels[i], around)
            }
        })
        .collect();
    drop_touching(&mut strokes, w, h, sides);
    let mut area = 0i32;
    let mut edge = 0i32;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if !strokes[i] {
                continue;
            }
            area += 1;
            let wu = w as usize;
            if x == 0 || x == w - 1 || y == 0 || y == h - 1 || !strokes[i - 1] || !strokes[i + 1] || !strokes[i - wu] || !strokes[i + wu] {
                edge += 1;
            }
        }
    }
    if area == 0 {
        return fallback(crop, mask, background, cells);
    }
    // Each pixel of a stroke's edge has a stroke's width of fill beside it, halved by the edge across
    let stroke = if edge > 0 { 1f32.max(2.0 * area as f32 / edge as f32) } else { 1.0 };
    // The outline: rings around the strokes, as many as are mostly its colour
    let mut width = 0f32;
    let mut text = strokes.clone();
    let mut shadow: Option<i32> = None;
    if let Some(colour) = outline {
        // Nearer the outline than a third of the way to the fill: dark leaves around a black outline aren't it
        let outline_half = distance(fill, colour) / 3;
        let mut ring = strokes.clone();
        for step in 1..=MAX_RINGS {
            let grown = grow(&ring, w, h, step % 2 == 0);
            let mut count = 0i32;
            let mut coloured = 0i32;
            for i in 0..size {
                if grown[i] && !ring[i] {
                    count += 1;
                    // Next to the strokes, their blend with the outline is it too
                    if distance(pixels[i], colour) <= outline_half || (step == 1 && from_segment(pixels[i], fill, colour) <= BLEND) {
                        coloured += 1;
                    }
                }
            }
            if count == 0 {
                break;
            }
            let share = coloured as f32 / count as f32;
            if share < RING {
                // Part of a pixel: how much of this ring is still outline
                width += (share / RING).clamp(0.0, 1.0) * 0.5;
                break;
            }
            width += 1.0;
            ring = grown;
        }
        if width < MIN_OUTLINE_WIDTH {
            outline = None;
        } else {
            for step in 1..=round_f32(width) {
                text = grow(&text, w, h, step % 2 == 0);
            }
        }
    }
    if outline.is_none() {
        // A shadow: the ring a little way out from the strokes unlike the picture, as the fill is
        let mut ring = strokes.clone();
        for _ in 0..SHADOW_FROM {
            ring = grow(&ring, w, h, false);
        }
        let mut outer = ring.clone();
        for _ in 0..SHADOW_RINGS {
            outer = grow(&outer, w, h, false);
        }
        let (mut r, mut g, mut b, mut n) = (0i64, 0i64, 0i64, 0i64);
        for i in 0..size {
            if outer[i] && !ring[i] && !neighbours[i] {
                let p = pixels[i];
                r += ((p >> 16) & 0xff) as i64;
                g += ((p >> 8) & 0xff) as i64;
                b += (p & 0xff) as i64;
                n += 1;
            }
        }
        if n > 0 {
            let mean = (((r / n) as i32) << 16) | (((g / n) as i32) << 8) | (b / n) as i32;
            let towards = lightness(mean) - lightness(around);
            let away = lightness(fill) - lightness(around);
            if towards.abs() >= SHADOW && towards * away < 0 {
                shadow = Some(mean);
            }
        }
    }
    let glyphs: Vec<Option<BoxF>> = cells.iter().map(|cell| cell.as_ref().and_then(|c| bounds(&text, w, c)).map(to_box)).collect();
    if glyphs.iter().all(Option::is_none) {
        return fallback(crop, mask, background, cells);
    }
    Some(TextLook {
        ink: opaque(fill),
        background: opaque(around),
        glyphs,
        stroke,
        outline: outline.map(opaque),
        outline_width: if outline.is_some() { width } else { 0.0 },
        shadow: shadow.map(opaque),
        ..Default::default()
    })
}

/// A cell's bounds (left, right, top, bottom) as a box
fn to_box(b: [i32; 4]) -> BoxF {
    BoxF::new(b[0] as f32, b[2] as f32, b[1] as f32, b[3] as f32)
}

/// `fill` as the middle's pixels most like it have it, the further from `around` the more: of
/// the pixels on the way from the picture's colour to the text's and beyond it, the fifth
/// furthest along, as its strokes' middles are.
fn purest(pixels: &[i32], middle: &[i32], fill: i32, around: i32) -> i32 {
    let dr = ((fill >> 16) & 0xff) as f32 - ((around >> 16) & 0xff) as f32;
    let dg = ((fill >> 8) & 0xff) as f32 - ((around >> 8) & 0xff) as f32;
    let db = (fill & 0xff) as f32 - (around & 0xff) as f32;
    let length = dr * dr + dg * dg + db * db;
    if length < (MIN_HALF * MIN_HALF * 4) as f32 {
        return fill;
    }
    let mut steps = [0i32; PURE_STEPS as usize];
    let mut along = vec![-1f32; pixels.len()];
    let mut count = 0i32;
    for i in 0..pixels.len() {
        if middle[i] != 1 {
            continue;
        }
        let p = pixels[i];
        let pr = ((p >> 16) & 0xff) as f32 - ((around >> 16) & 0xff) as f32;
        let pg = ((p >> 8) & 0xff) as f32 - ((around >> 8) & 0xff) as f32;
        let pb = (p & 0xff) as f32 - (around & 0xff) as f32;
        let t = (pr * dr + pg * dg + pb * db) / length;
        if t < 0.5 || t >= PURE_MAX {
            continue;
        }
        let er = pr - t * dr;
        let eg = pg - t * dg;
        let eb = pb - t * db;
        // On the way, not off it (another colour of the picture's)
        if er * er + eg * eg + eb * eb > length * PURE_OFF * PURE_OFF + BLEND * BLEND {
            continue;
        }
        along[i] = t;
        steps[((t / PURE_MAX * PURE_STEPS as f32) as i32).clamp(0, PURE_STEPS - 1) as usize] += 1;
        count += 1;
    }
    if count < PURE_COUNT {
        return fill;
    }
    let mut from = PURE_STEPS - 1;
    let mut seen = 0i32;
    while from > 0 && ((seen + steps[from as usize]) as f32) < count as f32 * PURE_SHARE {
        seen += steps[from as usize];
        from -= 1;
    }
    let threshold = from as f32 * PURE_MAX / PURE_STEPS as f32;
    let (mut r, mut g, mut b, mut n) = (0i64, 0i64, 0i64, 0i64);
    for i in 0..pixels.len() {
        if along[i] >= threshold {
            let p = pixels[i];
            r += ((p >> 16) & 0xff) as i64;
            g += ((p >> 8) & 0xff) as i64;
            b += (p & 0xff) as i64;
            n += 1;
        }
    }
    if n == 0 { fill } else { (((r / n) as i32) << 16) | (((g / n) as i32) << 8) | (b / n) as i32 }
}

/// How many pixels of `own` there are, and what share of what's just around them (a few pixels out) is picture rather than `other`
struct Surround {
    count: i32,
    share: f32,
}

fn surrounded(label: &[u8], w: i32, h: i32, own: u8, other: u8) -> Surround {
    let mine: Vec<bool> = label.iter().map(|&l| l == own).collect();
    let count = mine.iter().filter(|&&m| m).count() as i32;
    let mut grown = mine.clone();
    for _ in 0..AROUND {
        grown = grow(&grown, w, h, false);
    }
    let mut picture = 0i32;
    let mut theirs = 0i32;
    for i in 0..label.len() {
        if grown[i] && !mine[i] {
            if label[i] == PICTURE {
                picture += 1;
            } else if label[i] == other {
                theirs += 1;
            }
        }
    }
    Surround { count, share: picture as f32 / 1.max(picture + theirs) as f32 }
}

/// Each bin's count with its neighbours', so a colour on a bin's edge counts as one
fn blur(counts: &[f32]) -> Vec<f32> {
    let mut out = vec![0f32; BINS];
    for r in 0..LEVELS {
        for g in 0..LEVELS {
            for b in 0..LEVELS {
                let mut sum = 0f32;
                for dr in -1..=1 {
                    for dg in -1..=1 {
                        for db in -1..=1 {
                            let (rr, gg, bb) = (r + dr, g + dg, b + db);
                            if (0..LEVELS).contains(&rr) && (0..LEVELS).contains(&gg) && (0..LEVELS).contains(&bb) {
                                sum += counts[((rr * LEVELS + gg) * LEVELS + bb) as usize];
                            }
                        }
                    }
                }
                out[((r * LEVELS + g) * LEVELS + b) as usize] = sum;
            }
        }
    }
    out
}

/// Kotlin's `indices.maxBy { values[it] }`: the first index of the largest
fn first_max(values: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in values.iter().enumerate() {
        if v > values[best] {
            best = i;
        }
    }
    best
}

fn lightness(c: i32) -> i32 {
    (((c >> 16) & 0xff) * 299 + ((c >> 8) & 0xff) * 587 + (c & 0xff) * 114) / 1000
}

/// When no colour stands out in the glyphs: the ink is the median, channel by channel, of the
/// half of `mask`'s pixels least like the `background` (not those blending into it at a
/// stroke's edge), and the glyphs the mask's ink in each cell.
fn fallback(crop: &Picture, mask: &[bool], background: i32, cells: &[Option<[i32; 4]>]) -> Option<TextLook> {
    let glyphs: Vec<Option<BoxF>> = cells.iter().map(|cell| cell.as_ref().and_then(|c| bounds(mask, crop.width, c)).map(to_box)).collect();
    if glyphs.iter().all(Option::is_none) {
        return None;
    }
    let pixels = &crop.pixels;
    let mut distances = [0i32; 256];
    let mut inked = 0i32;
    for (i, &m) in mask.iter().enumerate() {
        if m {
            distances[distance(pixels[i], background) as usize] += 1;
            inked += 1;
        }
    }
    if inked == 0 {
        return None;
    }
    let mut threshold = distances.len() - 1;
    let mut count = 0;
    while threshold > 0 && count + distances[threshold] <= inked / 2 {
        count += distances[threshold];
        threshold -= 1;
    }
    let mut channels = [[0i32; 256]; 3];
    let mut strong = 0;
    for (i, &m) in mask.iter().enumerate() {
        if !m || (distance(pixels[i], background) as usize) < threshold {
            continue;
        }
        let p = pixels[i];
        channels[0][((p >> 16) & 0xff) as usize] += 1;
        channels[1][((p >> 8) & 0xff) as usize] += 1;
        channels[2][(p & 0xff) as usize] += 1;
        strong += 1;
    }
    let median = |histogram: &[i32; 256]| -> i32 {
        let mut seen = 0;
        for (v, &n) in histogram.iter().enumerate() {
            seen += n;
            if seen > strong / 2 {
                return v as i32;
            }
        }
        255
    };
    let ink = (0xff << 24) | (median(&channels[0]) << 16) | (median(&channels[1]) << 8) | median(&channels[2]);
    Some(TextLook { ink, background: opaque(background), glyphs, ..Default::default() })
}

/// The mean of the pixels in `region` `part` of it near `colour` (and nearer it than the colours `not`), again from there, till it settles
fn refine(pixels: &[i32], region: &[i32], part: i32, colour: i32, not: &[i32]) -> i32 {
    let mut c = colour;
    for _ in 0..4 {
        let (mut r, mut g, mut b, mut n) = (0i64, 0i64, 0i64, 0i64);
        for (i, &p) in pixels.iter().enumerate() {
            if region[i] != part {
                continue;
            }
            let d = distance(p, c);
            if d > LABEL || not.iter().any(|&o| distance(p, o) < d) {
                continue;
            }
            r += ((p >> 16) & 0xff) as i64;
            g += ((p >> 8) & 0xff) as i64;
            b += (p & 0xff) as i64;
            n += 1;
        }
        if n == 0 {
            return c;
        }
        let next = (((r / n) as i32) << 16) | (((g / n) as i32) << 8) | (b / n) as i32;
        if distance(next, c) <= 1 {
            return next;
        }
        c = next;
    }
    c
}

/// The bounds (left, right, top, bottom, ends excluded) of `mask`'s pixels in `cell`; None if there are none
fn bounds(mask: &[bool], w: i32, cell: &[i32; 4]) -> Option<[i32; 4]> {
    let h = mask.len() as i32 / w;
    let (mut left, mut top, mut right, mut bottom) = (i32::MAX, i32::MAX, -1, -1);
    for y in cell[2].max(0)..cell[3].min(h) {
        for x in cell[0].max(0)..cell[1].min(w) {
            if !mask[(y * w + x) as usize] {
                continue;
            }
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
    }
    if right < 0 { None } else { Some([left, right + 1, top, bottom + 1]) }
}

/// `mask` a pixel bigger all round: its four neighbours, or its eight (`diagonal`); taking turns, it grows round
fn grow(mask: &[bool], w: i32, h: i32, diagonal: bool) -> Vec<bool> {
    let w = w as usize;
    let h = h as usize;
    (0..mask.len())
        .map(|i| {
            let x = i % w;
            let left = x > 0;
            let right = x < w - 1;
            let up = i >= w;
            let down = i < (h - 1) * w;
            mask[i]
                || (left && mask[i - 1])
                || (right && mask[i + 1])
                || (up && mask[i - w])
                || (down && mask[i + w])
                || (diagonal
                    && ((left && up && mask[i - w - 1])
                        || (right && up && mask[i - w + 1])
                        || (left && down && mask[i + w - 1])
                        || (right && down && mask[i + w + 1])))
        })
        .collect()
}

/// Leaves out of `mask` what touches the crop's top or bottom, or its sides
fn drop_touching(mask: &mut [bool], w: i32, h: i32, sides: bool) {
    let starts: Vec<i32> =
        if sides { (0..h).flat_map(|y| [y * w, y * w + w - 1]).collect() } else { (0..w).flat_map(|x| [x, (h - 1) * w + x]).collect() };
    let mut stack = vec![0i32; mask.len()];
    for start in starts {
        if !mask[start as usize] {
            continue;
        }
        let mut top = 0;
        stack[top] = start;
        top += 1;
        mask[start as usize] = false;
        while top > 0 {
            top -= 1;
            let i = stack[top];
            let cx = i % w;
            let cy = i / w;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let nx = cx + dx;
                    let ny = cy + dy;
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let j = ny * w + nx;
                    if mask[j as usize] {
                        mask[j as usize] = false;
                        stack[top] = j;
                        top += 1;
                    }
                }
            }
        }
    }
}

fn bin(p: i32) -> usize {
    (((((p >> 16) & 0xff) >> SHIFT) * LEVELS + (((p >> 8) & 0xff) >> SHIFT)) * LEVELS + ((p & 0xff) >> SHIFT)) as usize
}

fn centre(bin: usize) -> i32 {
    let bin = bin as i32;
    let half = (1 << SHIFT) / 2;
    let r = bin / (LEVELS * LEVELS);
    let g = bin / LEVELS % LEVELS;
    let b = bin % LEVELS;
    (((r << SHIFT) + half) << 16) | (((g << SHIFT) + half) << 8) | ((b << SHIFT) + half)
}

/// How unlike two colours are: by the channel they differ most in
fn distance(a: i32, b: i32) -> i32 {
    (((a >> 16) & 0xff) - ((b >> 16) & 0xff)).abs().max((((a >> 8) & 0xff) - ((b >> 8) & 0xff)).abs().max(((a & 0xff) - (b & 0xff)).abs()))
}

/// How far `p` is from the colours between `a` and `b` (a blend of the two)
fn from_segment(p: i32, a: i32, b: i32) -> f32 {
    let ar = ((a >> 16) & 0xff) as f32;
    let ag = ((a >> 8) & 0xff) as f32;
    let ab = (a & 0xff) as f32;
    let dr = ((b >> 16) & 0xff) as f32 - ar;
    let dg = ((b >> 8) & 0xff) as f32 - ag;
    let db = (b & 0xff) as f32 - ab;
    let pr = ((p >> 16) & 0xff) as f32 - ar;
    let pg = ((p >> 8) & 0xff) as f32 - ag;
    let pb = (p & 0xff) as f32 - ab;
    let length = dr * dr + dg * dg + db * db;
    let t = if length > 0.0 { ((pr * dr + pg * dg + pb * db) / length).clamp(0.0, 1.0) } else { 0.0 };
    let er = pr - t * dr;
    let eg = pg - t * dg;
    let eb = pb - t * db;
    (er * er + eg * eg + eb * eb).sqrt()
}

fn opaque(c: i32) -> i32 {
    c | 0xFF000000u32 as i32
}

/// Colours counted in bins of 16 levels a channel
const SHIFT: i32 = 4;
const LEVELS: i32 = 256 >> SHIFT;
const BINS: usize = (LEVELS * LEVELS * LEVELS) as usize;

/// The middle of a line: from this share of its thickness to as much from the other side; its edges this much from either
const MIDDLE: f32 = 0.3;
const EDGE: f32 = 0.12;

const NONE: u8 = 3;
const FIRST: u8 = 1;
const SECOND_COLOUR: u8 = 2;
const PICTURE: u8 = 0;

/// How far around a colour's pixels to look for what it's surrounded by
const AROUND: usize = 3;

/// A shadow's ring: from this many pixels out from the strokes, this many wide, and this much lighter or darker than the picture
const SHADOW_FROM: usize = 1;
const SHADOW_RINGS: usize = 3;
const SHADOW: i32 = 40;

/// A text colour is at least this share of the glyphs' pixels more than the picture around has
const STANDS_OUT: f32 = 0.03;

/// A second text colour stands out at least this much of the first
const SECOND: f32 = 0.2;

/// Two colours of the text at least this unlike
const APART: i32 = 80;

/// A colour this near a blend of two is that blend
const BLEND: f32 = 28.0;

/// A pixel this near a colour is it, when telling which borders which
const LABEL: i32 = 48;

/// The fill has the picture around it at most this share; the outline this much more
const INNER: f32 = 0.5;
const OUTER: f32 = 0.2;

/// An outline has at least this many pixels for the fill's
const MIN_OUTLINE: f32 = 0.1;

/// A ring around the strokes this much of the outline's colour is outline
const RING: f32 = 0.5;
const MAX_RINGS: i32 = 16;
const MIN_OUTLINE_WIDTH: f32 = 1.0;

/// A text colour taken from the fifth of its pixels furthest from the picture's, of those up to this many times as far as it is, and this far off the way at most
const PURE_SHARE: f32 = 0.2;
const PURE_MAX: f32 = 4.0;
const PURE_STEPS: i32 = 80;
const PURE_OFF: f32 = 0.3;
const PURE_COUNT: i32 = 20;

/// Half a colour's difference from what's around it, at least this
const MIN_HALF: i32 = 16;

#[cfg(test)]
#[path = "text_looks_tests.rs"]
mod tests;
