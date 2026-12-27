//! PaddleOcr's own steps, with models that give what the test says (paddle_ocr_models_tests runs the real ones)

use std::collections::HashSet;
use std::sync::Arc;

use super::*;

#[test]
fn a_line_read_bigger_is_mapped_back_where_it_is() {
    // Read from an area at (100, 200) made twice as big
    let line = OcrLine {
        text: "雪".into(),
        bounds: Box::new(10, 20, 50, 60),
        characters: vec![Some(BoxF::new(10.0, 20.0, 50.0, 60.0))],
        vertical: false,
        confidence: 0.9,
        look: Some(TextLook {
            ink: 0,
            background: -1,
            glyphs: vec![Some(BoxF::new(12.0, 22.0, 48.0, 58.0))],
            stroke: 6.0,
            outline_width: 4.0,
            ..Default::default()
        }),
    };
    let mapped = line.mapped(0.5, 100.0, 200.0);
    assert_eq!(Box::new(105, 210, 125, 230), mapped.bounds);
    assert_eq!(vec![Some(BoxF::new(105.0, 210.0, 125.0, 230.0))], mapped.characters);
    let look = mapped.look.as_ref().unwrap();
    assert_eq!(vec![Some(BoxF::new(106.0, 211.0, 124.0, 229.0))], look.glyphs);
    assert_eq!(3.0, look.stroke);
    assert_eq!(2.0, look.outline_width);
    assert_eq!("雪", mapped.text);
}

#[test]
fn a_glyph_found_in_parts_is_one_box() {
    // 犇's top and bottom, as the detector found them on a reel
    assert_eq!(vec![Box::new(335, 607, 680, 970)], merge(&[Box::new(339, 607, 672, 830), Box::new(335, 719, 680, 970)]));
}

#[test]
fn lines_that_overlap_stay_apart() {
    // A paragraph's lines, grown into each other a little, and a column with its furigana
    let lines = vec![Box::new(40, 100, 1000, 160), Box::new(40, 150, 1000, 210)];
    assert_eq!(lines, merge(&lines));
    let column = vec![Box::new(500, 100, 560, 900), Box::new(550, 120, 580, 220)];
    assert_eq!(column, merge(&column));
}

#[test]
fn a_picture_turns_left() {
    // 1 2 3      3 6
    // 4 5 6  →   2 5
    //            1 4
    let turned = Picture::new(3, 2, vec![1, 2, 3, 4, 5, 6]).turned_left();
    assert_eq!(2, turned.width);
    assert_eq!(3, turned.height);
    assert_eq!(vec![3, 6, 2, 5, 1, 4], turned.pixels);
}

#[test]
fn scaling_keeps_a_plain_picture_plain() {
    let grey = 0xff808080u32 as i32;
    assert_eq!(HashSet::from([grey]), Picture::new(10, 10, vec![grey; 100]).scaled(7, 3).pixels.into_iter().collect::<HashSet<_>>());
}

#[test]
fn only_the_characters_it_may_read_are_read() {
    // The recognizer finds 魉 likeliest, then 魎: Hiroi takes 魎 (魉 is only Chinese)
    let characters = "+魍\n-魉\n+魎";
    let picture = Picture::new(
        200,
        100,
        (0..200 * 100).map(|x| if (60..=140).contains(&(x % 200)) && (30..=70).contains(&(x / 200)) { 0xff000000u32 as i32 } else { -1 }).collect(),
    );
    let detector = |_: &[f32], shape: &[usize]| {
        let (h, w) = (shape[2], shape[3]);
        // The middle of the dark patch
        let values = (0..w * h)
            .map(|i| if (w * 35 / 100..=w * 65 / 100).contains(&(i % w)) && (h * 40 / 100..=h * 60 / 100).contains(&(i / w)) { 1.0 } else { 0.0 })
            .collect();
        Tensor { values, shape: vec![1, 1, h, w] }
    };
    // Classes: blank, 魍, 魉, 魎, space. Steps: 魍, blank, 魉 (then 魎), 魉 (then 魎)
    let steps: [[f32; 5]; 4] = [[0.1, 0.9, 0.0, 0.0, 0.0], [0.9, 0.0, 0.1, 0.0, 0.0], [0.0, 0.0, 0.8, 0.2, 0.0], [0.0, 0.0, 0.7, 0.3, 0.0]];
    let recognizer = move |_: &[f32], _: &[usize]| Tensor { values: steps.iter().flatten().copied().collect(), shape: vec![1, 4, 5] };
    let lines = PaddleOcr::new(Arc::new(detector), Arc::new(recognizer), characters).read(&picture).unwrap();
    assert_eq!(vec!["魍魎"], lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>());
    assert_eq!(2, lines[0].characters.len());
}

/// A model that can't be run
struct Broken;

impl OcrModel for Broken {
    fn run(&self, _: &[f32], _: &[usize]) -> Result<Tensor, OcrError> {
        Err(OcrError("broken".into()))
    }
}

#[test]
fn an_engine_that_fails_is_an_error_not_a_panic() {
    let picture = Picture::new(
        200,
        100,
        (0..200 * 100).map(|x| if (60..=140).contains(&(x % 200)) && (30..=70).contains(&(x / 200)) { 0xff000000u32 as i32 } else { -1 }).collect(),
    );
    let ink = |_: &[f32], shape: &[usize]| {
        let (h, w) = (shape[2], shape[3]);
        let values = (0..w * h)
            .map(|i| if (w * 35 / 100..=w * 65 / 100).contains(&(i % w)) && (h * 40 / 100..=h * 60 / 100).contains(&(i / w)) { 1.0 } else { 0.0 })
            .collect();
        Tensor { values, shape: vec![1, 1, h, w] }
    };
    // The detector, or the recognizer of a line found
    assert_eq!(Err(OcrError("broken".into())), PaddleOcr::new(Arc::new(Broken), Arc::new(Broken), "+あ").read(&picture));
    assert_eq!(Err(OcrError("broken".into())), PaddleOcr::new(Arc::new(ink), Arc::new(Broken), "+あ").read(&picture));
    assert_eq!(Err(OcrError("broken".into())), PaddleOcr::new(Arc::new(ink), Arc::new(Broken), "+あ").read_area(&picture, &Box::new(0, 0, 200, 100)));
    // An output of the wrong shape too
    let empty = |_: &[f32], _: &[usize]| Tensor { values: Vec::new(), shape: vec![1] };
    assert!(PaddleOcr::new(Arc::new(ink), Arc::new(empty), "+あ").read(&picture).is_err());
    assert!(PaddleOcr::new(Arc::new(empty), Arc::new(empty), "+あ").read(&picture).is_err());
}

// From screen_translation_tests (hiroi-base, which hasn't OCR): the colours a translation is painted in
#[test]
fn text_colors_are_the_inks_and_the_backgrounds() {
    // White text on dark blue, with a pale edge of anti-aliasing round it
    let blue = 0xFF102040u32 as i32;
    let white = 0xFFFFFFFFu32 as i32;
    let edge = 0xFF8890A0u32 as i32;
    let pixels = (0..20 * 10)
        .map(|i| {
            let (x, y) = (i % 20, i / 20);
            if (5..=14).contains(&x) && (3..=6).contains(&y) {
                white
            } else if (4..=15).contains(&x) && (2..=7).contains(&y) {
                edge
            } else {
                blue
            }
        })
        .collect();
    let look = text_colors(&Picture::new(20, 10, pixels)).unwrap();
    assert_eq!(white, look.ink);
    assert_eq!(blue, look.background);
    // A box of one colour has no text
    assert_eq!(None, text_colors(&Picture::new(4, 4, vec![blue; 16])));
}
