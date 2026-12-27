use super::*;

fn origins(edit: &TextEdit) -> Vec<Option<usize>> {
    (0..edit.new_len()).map(|i| edit.origin(i)).collect()
}

fn some(v: &[usize]) -> Vec<Option<usize>> {
    v.iter().map(|&i| Some(i)).collect()
}

#[test]
fn a_character_read_wrong_takes_its_place() {
    // OCR read 末 for 未
    let edit = TextEdit::of("末来の話", "未来の話");
    assert_eq!(some(&[0, 1, 2, 3]), origins(&edit));
    assert!(!edit.kept(0));
    assert!(edit.kept(1));
    assert_eq!(1, edit.offset(1));
}

#[test]
fn typed_characters_go_with_the_one_before() {
    let edit = TextEdit::of("東京行く", "東京に行く");
    assert_eq!(some(&[0, 1, 1, 2, 3]), origins(&edit));
    assert_eq!(
        vec![true, true, false, true, true],
        (0..edit.new_len()).map(|i| edit.kept(i)).collect::<Vec<_>>()
    );
    // The word after them starts where it did
    assert_eq!(3, edit.offset(2));
    // At the start, with the first
    assert_eq!(some(&[0, 0, 1]), origins(&TextEdit::of("猫だ", "「猫だ")));
}

#[test]
fn deleted_characters_leave_the_rest_in_place() {
    let edit = TextEdit::of("今日日は晴れ", "今日は晴れ");
    assert_eq!(some(&[0, 1, 3, 4, 5]), origins(&edit));
    assert_eq!(2, edit.offset(3));
    assert_eq!(2, edit.offset(2));
}

#[test]
fn more_or_fewer_characters_spread_over_those_they_replace() {
    // OCR read one character as two, and two as one
    assert_eq!(some(&[0, 1, 3]), origins(&TextEdit::of("aイ匕b", "a化b")));
    assert_eq!(some(&[0, 1, 1, 1, 2]), origins(&TextEdit::of("aXb", "aYZWb")));
}

#[test]
fn spans_go_with_their_characters() {
    let edit = TextEdit::of("私は東京に行く", "私は、東京へ行く");
    // 東京 moved one on, untouched
    assert_eq!(Some(3..=4), edit.unchanged(2, 4));
    // に became へ: there, but not as it was
    assert_eq!(Some(5..=5), edit.span(4, 5));
    assert_eq!(None, edit.unchanged(4, 5));
    // Typed inside: not as it was
    assert_eq!(None, TextEdit::of("東京", "東x京").unchanged(0, 2));
    // All gone
    assert_eq!(None, TextEdit::of("東京へ", "へ").span(0, 2));
}

#[test]
fn empty_texts() {
    assert_eq!(vec![None, None], origins(&TextEdit::of("", "猫だ")));
    assert_eq!(0, TextEdit::of("猫", "").offset(1));
    assert_eq!(some(&[0, 1]), origins(&TextEdit::of("同じ", "同じ")));
}

#[test]
fn characters_are_where_those_they_take_the_place_of_were() {
    let boxes = vec![Some(BoxF::new(0.0, 0.0, 10.0, 10.0)), Some(BoxF::new(10.0, 0.0, 20.0, 10.0)), None];
    // One for one; two in one's place share it along the line; one without a place has none
    assert_eq!(vec![boxes[0], boxes[1], None], TextEdit::of("末来x", "未来x").places(&boxes, false));
    assert_eq!(
        vec![
            boxes[0],
            Some(BoxF::new(10.0, 0.0, 15.0, 10.0)),
            Some(BoxF::new(15.0, 0.0, 20.0, 10.0)),
            None
        ],
        TextEdit::of("東京x", "東京にx").places(&boxes, false)
    );
    // Down a column
    assert_eq!(
        vec![Some(BoxF::new(0.0, 0.0, 10.0, 5.0)), Some(BoxF::new(0.0, 5.0, 10.0, 10.0))],
        TextEdit::of("a", "bc").places(&[Some(BoxF::new(0.0, 0.0, 10.0, 10.0))], true)
    );
}
