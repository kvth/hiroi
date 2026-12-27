use super::*;

fn b(left: f32, top: f32, right: f32, bottom: f32) -> Option<BoxF> {
    Some(BoxF::new(left, top, right, bottom))
}

#[test]
fn a_line_is_one_box_without_the_gaps_between_its_characters() {
    // OCR's boxes hold only the ink: a little apart, は lower and narrower
    let characters = vec![b(0.0, 0.0, 18.0, 20.0), b(22.0, 0.0, 40.0, 20.0), b(44.0, 4.0, 58.0, 18.0)];
    assert_eq!(vec![BoxF::new(0.0, 0.0, 58.0, 20.0)], of(&characters, false));
}

#[test]
fn a_column_of_vertical_text_is_one_box() {
    // 吾輩は, down a manga's speech bubble: one box, not three with gaps between them
    let characters = vec![b(100.0, 0.0, 120.0, 18.0), b(100.0, 22.0, 120.0, 40.0), b(103.0, 44.0, 117.0, 58.0)];
    assert_eq!(vec![BoxF::new(100.0, 0.0, 120.0, 58.0)], of(&characters, true));
}

#[test]
fn the_next_column_is_left_of_it() {
    // 吾輩は | 猫で, the second column to the left, and a small っ on the right of its column
    let characters = vec![
        b(100.0, 0.0, 120.0, 20.0),
        b(100.0, 24.0, 120.0, 44.0),
        b(100.0, 48.0, 120.0, 68.0),
        b(70.0, 0.0, 90.0, 20.0),
        b(80.0, 26.0, 90.0, 36.0),
        b(70.0, 40.0, 90.0, 60.0),
    ];
    assert_eq!(
        vec![BoxF::new(100.0, 0.0, 120.0, 68.0), BoxF::new(70.0, 0.0, 90.0, 60.0)],
        of(&characters, true)
    );
}

#[test]
fn characters_without_a_box_are_left_out() {
    let characters = vec![b(0.0, 0.0, 20.0, 20.0), None, b(0.0, 24.0, 20.0, 44.0)];
    assert_eq!(vec![BoxF::new(0.0, 0.0, 20.0, 44.0)], of(&characters, true));
    assert_eq!(
        vec![BoxF::new(0.0, 0.0, 20.0, 20.0), BoxF::new(0.0, 24.0, 20.0, 44.0)],
        of(&characters, false)
    );
    assert_eq!(Vec::<BoxF>::new(), of(&[None], false));
}
