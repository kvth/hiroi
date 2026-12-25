use super::*;
use crate::japanese::kanji_strokes::KanjiStrokes;

fn strokes() -> KanjiStrokes {
    KanjiStrokes::new(
        "働\t働:1-3(亻=人:1-2,力:3)\tM1,1|M2,2|M3,3\t5,5 6,6 7,7\n久\t久:1-3(=勹:1-2,:3)\tM1,1|M2,2|M3,3\t\n"
            .as_bytes()
            .to_vec(),
    )
}

fn work() -> Kanji {
    strokes().get("働").unwrap()
}

#[test]
fn draws_the_strokes_numbered_in_the_texts_colour() {
    let work = work();
    let still = stroke_order(&work, false);
    assert!(still.starts_with("<svg class=\"stroke-order\" data-character=\"働\" viewBox=\"0 0 109 109\" role=\"img\" aria-label=\"働, 3 strokes\" style=\"width: 6em; height: 6em; vertical-align: middle;\">"), "{still}");
    assert!(still.contains("<g fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path class=\"stroke\" d=\"M1,1\"/>"), "{still}");
    assert!(still.contains("<g fill=\"currentColor\" fill-opacity=\"0.55\" font-family=\"sans-serif\" font-size=\"8\"><text x=\"5.0\" y=\"5.0\">1</text>"), "{still}");
    assert!(!(still.contains("animation") || still.contains("ghost")), "{still}");
    // Animated: each stroke and its number when its turn comes, over the whole kanji in a faint colour
    let animated = stroke_order(&work, true);
    assert!(animated.contains("<g class=\"ghost\" stroke-opacity=\"0.2\"><path d=\"M1,1\"/>"), "{animated}");
    assert!(animated.contains("<path class=\"stroke\" pathLength=\"1\" style=\"animation-delay: 1.00s\" d=\"M3,3\"/>"), "{animated}");
    assert!(animated.contains("<text x=\"7.0\" y=\"7.0\" style=\"animation-delay: 1.00s\">3</text>"), "{animated}");
}

#[test]
fn draws_the_tree_each_part_with_its_strokes_and_the_kanji_to_look_it_up_as() {
    let work = work();
    let t = tree(&work, false);
    // 働 over 亻 and 力, and the lines between them
    assert!(t.starts_with("<svg class=\"kanji-tree\" data-character=\"働\" lang=\"ja\" viewBox=\"0 0 88 94\" style=\"width: 5.2em; max-width: 100%; height: auto; vertical-align: middle;\">"), "{t}");
    assert!(t.contains("<path class=\"tree-line\" d=\"M44,39V47M22,47H66M22,47V55M66,47V55\"/>"), "{t}");
    let circle = "fill=\"currentColor\" fill-opacity=\"0.08\" stroke=\"currentColor\" stroke-opacity=\"0.5\" stroke-width=\"1.5\"/>";
    let text = "fill=\"currentColor\" font-size=\"20\" text-anchor=\"middle\" dominant-baseline=\"central\">";
    assert!(t.contains(&format!("<g class=\"tree-node\" data-strokes=\"1 2 3\" data-root=\"\"><circle cx=\"44\" cy=\"22\" r=\"17\" {circle}<text x=\"44\" y=\"22\" {text}働</text></g>")), "{t}");
    assert!(t.contains(&format!("<g class=\"tree-node\" data-strokes=\"1 2\" data-kanji=\"人\"><circle cx=\"22\" cy=\"72\" r=\"17\" {circle}<text x=\"22\" y=\"72\" {text}亻</text></g>")), "{t}");
    assert!(!t.contains("role"), "{t}");
    assert!(tree(&work, true).contains("<g class=\"tree-node\" role=\"button\" data-strokes=\"1 2\""));
    // A part fonts may not have: its strokes, zoomed in on (a third of the box at least, with a margin); one that isn't a character has no kanji either
    let drawn = tree(&strokes().get("久").unwrap(), false);
    assert!(drawn.contains(&format!("data-strokes=\"1 2\" data-kanji=\"勹\"><circle cx=\"22\" cy=\"72\" r=\"17\" {circle}<svg class=\"tree-strokes\" viewBox=\"-22.7 -22.7 48.3 48.3\" x=\"11\" y=\"61\" width=\"22.1\" height=\"22.1\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3.1\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M1,1\"/><path d=\"M2,2\"/></svg></g>")), "{drawn}");
    assert!(drawn.contains("<g class=\"tree-node\" data-strokes=\"3\"><circle"), "{drawn}");
}

#[test]
fn measures_paths_with_their_curves_control_points() {
    // Relative curves from where the last one ended, a repeated command without its letter
    assert_eq!(Some([10.0, 15.0, 15.0, 22.0]), bounds("M10,20c1,1,2,2,5-5"));
    assert_eq!(Some([10.0, 15.0, 17.0, 22.0]), bounds("M10,20c1,1,2,2,5-5 1,0,2,0,2,0"));
    // Absolute ones, compact numbers (.5.5 is .5 and .5), lines across and down
    assert_eq!(Some([0.5, 0.5, 30.0, 40.0]), bounds("M1,1C.5.5,2,2,3,3H30V40"));
    assert_eq!(None, bounds(""));
    // The square around the strokes: centred, with a margin
    assert_eq!((14.0, 14.0, 81.0), square(&["M20,20L89,89"]));
}

#[test]
fn formats_numbers_as_java() {
    assert_eq!("0.2", java_fixed(0.15, 1));
    assert_eq!("1.00", java_fixed(1.0, 2));
    assert_eq!("10.0", java_fixed(9.96, 1));
    assert_eq!("-0.0", java_fixed(-0.04, 1));
    assert_eq!("5.4", kotlin_float(5.4));
}
