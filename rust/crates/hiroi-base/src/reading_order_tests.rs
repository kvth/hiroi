use super::*;

fn line(left: i32, top: i32, right: i32, bottom: i32) -> Item {
    Item::new(Box::new(left, top, right, bottom), false)
}

fn column(left: i32, top: i32, right: i32, bottom: i32) -> Item {
    Item::new(Box::new(left, top, right, bottom), true)
}

#[test]
fn lines_from_top_to_bottom_and_boxes_beside_each_other_from_left_to_right() {
    // Given out of order: a list item's text and its time on the right, a line under them, a title above
    let items = vec![
        line(40, 200, 600, 240),
        line(40, 300, 900, 340),
        line(40, 20, 900, 80),
        line(700, 205, 900, 235),
    ];
    assert_eq!(vec![2, 0, 3, 1], of(&items));
}

#[test]
fn lines_that_only_just_overlap_are_rows_of_their_own() {
    // A paragraph's lines, each a box, the second's top a little over the first's bottom; the second starts further left
    let items = vec![line(100, 100, 900, 150), line(40, 140, 900, 190)];
    assert_eq!(vec![0, 1], of(&items));
}

#[test]
fn speech_bubbles_from_right_to_left_then_the_next_row_of_panels() {
    let items = vec![
        // The top panels: the bubble on the left starts higher than the one on the right, which still comes first
        column(100, 100, 200, 400),
        column(700, 300, 800, 600),
        column(400, 150, 480, 350),
        // The panels under them
        column(150, 900, 250, 1200),
        column(650, 950, 750, 1150),
    ];
    assert_eq!(vec![1, 2, 0, 4, 3], of(&items));
}

#[test]
fn a_row_goes_the_way_most_of_its_boxes_are() {
    let items = vec![
        // The app's title bar, horizontal, over a manga page
        line(40, 20, 400, 80),
        line(500, 20, 900, 80),
        // A page's bubbles, and a sound effect OCR read as a horizontal line among them
        column(100, 300, 200, 600),
        line(300, 400, 500, 440),
        column(700, 300, 800, 600),
    ];
    assert_eq!(vec![0, 1, 4, 3, 2], of(&items));
}

#[test]
fn steps_to_the_next_box_or_the_one_before_and_stops_at_either_end() {
    let items = vec![column(100, 100, 200, 400), column(700, 100, 800, 400), column(400, 100, 500, 400)];
    assert_eq!(Some(2), step(&items, 1, true));
    assert_eq!(Some(0), step(&items, 2, true));
    assert_eq!(Some(2), step(&items, 0, false));
    assert_eq!(None, step(&items, 0, true));
    assert_eq!(None, step(&items, 1, false));
}
