//! Port of the Kotlin core's `CharacterHit.kt`.
//!
//! Which character of a text a tap is on, from where the app said its characters are (the app's
//! CharacterLocator).

use crate::screen_source::BoxF;

/// How many times a typical character's area a box has to be to be looked at
const BIG: f32 = 1.5;

/// Kotlin's `hypot(Float, Float)`, which works in doubles
fn hypot(x: f32, y: f32) -> f32 {
    f64::from(x).hypot(f64::from(y)) as f32
}

/// Index into `characters` of the one at (`x`, `y`): the one under it, or the nearest within
/// half a line (taps between lines); None if none is.
pub fn at(characters: &[Option<BoxF>], x: f32, y: f32) -> Option<usize> {
    let mut best = None;
    let mut best_distance = f32::MAX;
    for (i, b) in placed(characters).iter().enumerate() {
        let Some(b) = b else { continue };
        if b.width() <= 0.0 || b.height() <= 0.0 {
            continue;
        }
        let dx = (b.left - x).max(0.0).max(x - b.right);
        let dy = (b.top - y).max(0.0).max(y - b.bottom);
        let distance = hypot(dx, dy);
        if distance < best_distance && distance <= b.height() / 2.0 {
            best = Some(i);
            best_distance = distance;
        }
    }
    best
}

/// The place between two of `characters` nearest to (`x`, `y`), for a selection's handle: 0
/// before the first, `characters`' size after the last. On the line (column of `vertical`
/// text) nearest across, however far it is (a handle dragged past the text stays at its end),
/// the character nearest along it, then before or after it as the point is before or after its
/// middle. None if no character is placed.
pub fn boundary_at(characters: &[Option<BoxF>], x: f32, y: f32, vertical: bool) -> Option<usize> {
    // The characters' lines as TextLines makes them: a character level with the line so far is on it
    struct Line {
        r#box: BoxF,
        characters: Vec<usize>,
    }
    let mut lines: Vec<Line> = Vec::new();
    for (i, b) in placed(characters).iter().enumerate() {
        let Some(b) = b else { continue };
        if b.width() <= 0.0 || b.height() <= 0.0 {
            continue;
        }
        let on_last = lines.last().is_some_and(|last| {
            if vertical {
                (last.r#box.left..=last.r#box.right).contains(&b.center_x())
            } else {
                (last.r#box.top..=last.r#box.bottom).contains(&b.center_y())
            }
        });
        if on_last {
            let last = lines.last_mut().unwrap();
            let l = last.r#box;
            last.r#box = BoxF::new(l.left.min(b.left), l.top.min(b.top), l.right.max(b.right), l.bottom.max(b.bottom));
            last.characters.push(i);
        } else {
            lines.push(Line {
                r#box: *b,
                characters: vec![i],
            });
        }
    }
    let across = |b: &BoxF| {
        if vertical {
            (b.left - x).max(0.0).max(x - b.right)
        } else {
            (b.top - y).max(0.0).max(y - b.bottom)
        }
    };
    let along = |b: &BoxF| {
        if vertical {
            (b.top - y).max(0.0).max(y - b.bottom)
        } else {
            (b.left - x).max(0.0).max(x - b.right)
        }
    };
    let line = first_min_by(&lines, |l| across(&l.r#box))?;
    let best = *first_min_by(&line.characters, |&i| along(&characters[i].unwrap()))?;
    let b = characters[best].unwrap();
    let after = if vertical { y > b.center_y() } else { x > b.center_x() };
    Some(if after { best + 1 } else { best })
}

/// The first of `items` with the least `key`, as Kotlin's minByOrNull
fn first_min_by<T>(items: &[T], key: impl Fn(&T) -> f32) -> Option<&T> {
    let mut best: Option<(&T, f32)> = None;
    for item in items {
        let k = key(item);
        if best.is_none_or(|(_, b)| k.total_cmp(&b).is_lt()) {
            best = Some((item, k));
        }
    }
    best.map(|(item, _)| item)
}

/// `characters` without the boxes that hold other characters' (their middles): Chrome's
/// answer for a character it can't place (the space where a line wraps, a <br>, one it hasn't
/// loaded) is the whole element's box, which a tap anywhere in it would find first (the 29
/// characters of 「…とも書く。 b) これより前…」 in two lines, the space after 。 in both).
/// Only boxes bigger than most are looked at, so a long text is quick.
pub fn placed(characters: &[Option<BoxF>]) -> Vec<Option<BoxF>> {
    let boxes: Vec<BoxF> = characters
        .iter()
        .flatten()
        .filter(|b| b.width() > 0.0 && b.height() > 0.0)
        .copied()
        .collect();
    if boxes.len() < 2 {
        return characters.to_vec();
    }
    let mut areas: Vec<f32> = boxes.iter().map(|b| b.width() * b.height()).collect();
    areas.sort_by(f32::total_cmp);
    let big = areas[areas.len() / 2] * BIG;
    characters
        .iter()
        .map(|c| {
            c.filter(|b| {
                !(b.width() * b.height() > big && boxes.iter().any(|other| other != b && holds(b, other.center_x(), other.center_y())))
            })
        })
        .collect()
}

fn holds(b: &BoxF, x: f32, y: f32) -> bool {
    b.left < x && x < b.right && b.top < y && y < b.bottom
}

#[cfg(test)]
#[path = "character_hit_tests.rs"]
mod tests;
