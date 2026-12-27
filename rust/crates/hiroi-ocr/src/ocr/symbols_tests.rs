//! Marks told from their glyphs' ink (drawn here pixel by pixel; paddle_ocr_models_tests reads them on pages)

use super::*;

/// A glyph drawn on a `size` square: ink where `inked` says, for x and y from -1 to 1
fn drawn(size: i32, inked: impl Fn(f32, f32) -> bool) -> Vec<bool> {
    (0..size * size)
        .map(|i| {
            let x = ((i % size) as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let y = ((i / size) as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            inked(x, y)
        })
        .collect()
}

fn mark_of(size: i32, inked: impl Fn(f32, f32) -> bool) -> Option<char> {
    let ink = drawn(size, inked);
    mark(&Mask { ink: &ink, width: size }, [0, size, 0, size])
}

/// Within `width` of the segment from (x0, y0) to (x1, y1)
fn stroke(x: f32, y: f32, (x0, y0): (f32, f32), (x1, y1): (f32, f32), width: f32) -> bool {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let t = (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - x0 - t * dx).hypot(y - y0 - t * dy) <= width
}

fn dot(x: f32, y: f32, (cx, cy): (f32, f32)) -> bool {
    (x - cx).hypot(y - cy) <= 0.14
}

fn reference(x: f32, y: f32) -> bool {
    stroke(x, y, (-0.9, -0.9), (0.9, 0.9), 0.08)
        || stroke(x, y, (0.9, -0.9), (-0.9, 0.9), 0.08)
        || [(0.0, -0.8), (0.0, 0.8), (-0.8, 0.0), (0.8, 0.0)].iter().any(|&c| dot(x, y, c))
}

/// 米: two dots at the top, a cross and two strokes down from its middle, in one piece
fn rice(x: f32, y: f32) -> bool {
    stroke(x, y, (-0.9, -0.1), (0.9, -0.1), 0.08)
        || stroke(x, y, (0.0, -1.0), (0.0, 1.0), 0.08)
        || stroke(x, y, (0.0, -0.1), (-0.9, 0.9), 0.08)
        || stroke(x, y, (0.0, -0.1), (0.9, 0.9), 0.08)
        || dot(x, y, (-0.5, -0.7))
        || dot(x, y, (0.5, -0.7))
}

#[test]
fn a_reference_mark_is_an_x_with_four_dots_between_its_arms() {
    for size in [20, 40, 80] {
        assert_eq!(Some('※'), mark_of(size, reference), "{size}");
        assert_eq!(None, mark_of(size, rice), "{size}");
    }
    // An X alone, or with its dots all at the top, is no ※
    assert_eq!(
        None,
        mark_of(40, |x, y| stroke(x, y, (-0.9, -0.9), (0.9, 0.9), 0.08)
            || stroke(x, y, (0.9, -0.9), (-0.9, 0.9), 0.08))
    );
    let dots_on_top = |x: f32, y: f32| {
        stroke(x, y, (-0.9, -0.9), (0.9, 0.9), 0.08)
            || stroke(x, y, (0.9, -0.9), (-0.9, 0.9), 0.08)
            || [(-0.3, -0.8), (0.3, -0.8), (0.0, 0.8), (0.8, 0.0)].iter().any(|&c| dot(x, y, c))
    };
    assert_eq!(None, mark_of(40, dots_on_top));
}

#[test]
fn a_ring_and_a_diamond_are_told_from_a_dot_and_a_square() {
    assert_eq!(Some('○'), mark_of(40, |x, y| (0.75..=1.0).contains(&x.hypot(y))));
    assert_eq!(Some('◆'), mark_of(40, |x, y| x.abs() + y.abs() <= 1.0));
    // ●, ■, 口 and ◇ aren't
    assert_eq!(None, mark_of(40, |x, y| x.hypot(y) <= 1.0));
    assert_eq!(None, mark_of(40, |x, y| x.abs() <= 0.95 && y.abs() <= 0.95));
    assert_eq!(None, mark_of(40, |x, y| x.abs().max(y.abs()) >= 0.8));
    assert_eq!(None, mark_of(40, |x, y| (0.75..=1.0).contains(&(x.abs() + y.abs()))));
    // Too small to say
    assert_eq!(None, mark_of(6, |x, y| x.abs() + y.abs() <= 1.0));
}

#[test]
fn a_glyph_read_as_nothing_is_ink_away_from_the_characters_read() {
    // Ink at 0..10 (unread), 14..24 (read at 19) and a narrow stroke at 30..33 (unread, too narrow)
    let mut profile = vec![0; 40];
    for x in (0..10).chain(14..24).chain(30..33) {
        profile[x] = 5;
    }
    assert_eq!(vec![(0, 10)], unread(&profile, &[19.0], 12.0));
    // Two runs of one glyph close together are one
    let mut split = vec![0; 40];
    for x in (0..4).chain(6..11).chain(20..30) {
        split[x] = 5;
    }
    assert_eq!(vec![(0, 11)], unread(&split, &[25.0], 12.0));
}

#[test]
fn a_misread_mark_is_the_mark_only_if_its_glyph_is() {
    let ink = drawn(40, reference);
    let mask = Mask { ink: &ink, width: 40 };
    assert_eq!(Some('※'), misread("米", &mask, [0, 40, 0, 40]));
    assert_eq!(Some('※'), misread("*", &mask, [0, 40, 0, 40]));
    // Not for a character nothing like it
    assert_eq!(None, misread("あ", &mask, [0, 40, 0, 40]));
    let ink = drawn(40, rice);
    assert_eq!(None, misread("米", &Mask { ink: &ink, width: 40 }, [0, 40, 0, 40]));
}

#[test]
fn a_ring_read_as_zero_is_a_mark_at_a_lines_start_but_before_a_number() {
    assert!(ring_at_start("〇", Some('晴')));
    assert!(!ring_at_start("〇", Some('〇')));
    assert!(!ring_at_start("〇", Some('三')));
    assert!(!ring_at_start("〇", Some('5')));
    assert!(!ring_at_start("〇", None));
    assert!(!ring_at_start("米", Some('国')));
}
