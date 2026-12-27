use super::*;

#[test]
fn a_box_held_shows_its_translation_and_held_again_its_text() {
    let mut boxes = TranslatedBoxes::new();
    assert!(!boxes.any());
    boxes.hold("ねえ、起きて！");
    assert!(boxes.shows("ねえ、起きて！"));
    assert!(!boxes.shows("もう！"));
    assert!(boxes.any());
    boxes.hold("ねえ、起きて！");
    assert!(!boxes.shows("ねえ、起きて！"));
    assert!(!boxes.any());
}

#[test]
fn with_translate_on_a_box_held_shows_its_text() {
    let mut boxes = TranslatedBoxes::new();
    boxes.toggle_all();
    assert!(boxes.shows("もう！"));
    boxes.hold("もう！");
    assert!(!boxes.shows("もう！"));
    assert!(boxes.shows("やった！"));
    assert_eq!(&HashSet::from(["もう！".to_string()]), boxes.held_texts());
}

#[test]
fn translate_on_or_off_lets_go_of_the_boxes_held() {
    let mut boxes = TranslatedBoxes::new();
    boxes.hold("もう！");
    boxes.toggle_all();
    assert!(boxes.held_texts().is_empty());
    assert!(boxes.shows("もう！"));
    boxes.hold("やった！");
    boxes.toggle_all();
    assert!(!boxes.shows("もう！"));
    assert!(!boxes.shows("やった！"));
    boxes.hold("もう！");
    boxes.clear();
    assert!(!boxes.any());
}

#[test]
fn a_box_joined_or_corrected_is_translated_if_any_of_its_boxes_was() {
    let mut boxes = TranslatedBoxes::new();
    boxes.hold("わかったよ");
    boxes.made_from("わかったよやった！", &["わかったよ", "やった！"]);
    assert!(boxes.shows("わかったよやった！"));
    boxes.made_from("時間が", &["時鼎"]);
    assert!(!boxes.shows("時間が"));
    // With Translate on, one held back and one not: translated
    boxes.toggle_all();
    boxes.hold("うーん……");
    boxes.made_from("うーん……あと五分だけ", &["うーん……", "あと五分だけ"]);
    assert!(boxes.shows("うーん……あと五分だけ"));
    // Both held back: its text
    boxes.hold("ガラッ");
    boxes.made_from("うーん……ガラッ", &["うーん……", "ガラッ"]);
    assert!(!boxes.shows("うーん……ガラッ"));
}

#[test]
fn the_boxes_held_come_back_after_the_screen_is_read_again() {
    let mut boxes = TranslatedBoxes::new();
    boxes.restore(["もう！", "やった！"]);
    assert!(boxes.shows("もう！"));
    assert!(boxes.shows("やった！"));
    assert!(!boxes.all);
}
