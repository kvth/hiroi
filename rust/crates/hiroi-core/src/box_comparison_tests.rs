use super::*;

fn block(text: &str, left: i32, top: i32, ocr: bool) -> ScreenBlock {
    ScreenBlock {
        ocr,
        ..ScreenBlock::new(text, Box::new(left, top, left + 100, top + 50))
    }
}

fn texts(blocks: &[ScreenBlock]) -> Vec<&str> {
    blocks.iter().map(|b| b.text.as_str()).collect()
}

#[test]
fn pairs_boxes_by_text_and_place() {
    let saved = vec![
        block("猫", 0, 0, false),
        block("犬", 0, 100, false),
        block("鳥", 0, 200, false),
        block("写真", 0, 300, true),
    ];
    let now = vec![
        block("猫", 2, 1, false),     // moved a little
        block("太", 0, 100, false),   // read differently
        block("魚", 500, 500, false), // new
        block("写真", 0, 300, true),
    ];
    let comparison = BoxComparison::of(&saved, &now);
    assert_eq!(vec!["猫", "写真"], texts(&comparison.same));
    assert_eq!(
        vec![("犬", "太")],
        comparison
            .changed
            .iter()
            .map(|(a, b)| (a.text.as_str(), b.text.as_str()))
            .collect::<Vec<_>>()
    );
    assert_eq!(vec!["鳥"], texts(&comparison.gone));
    assert_eq!(vec!["魚"], texts(&comparison.added));
    assert!(!comparison.unchanged());
    assert!(BoxComparison::of(&saved, &saved).unchanged());
}

#[test]
fn matches_the_same_text_before_another_in_the_same_place() {
    // Two boxes over each other: each goes with the one of its own text
    let saved = vec![block("上", 0, 0, false), block("下", 0, 10, false)];
    let now = vec![block("下", 0, 10, false), block("上", 0, 0, false)];
    assert!(BoxComparison::of(&saved, &now).unchanged());
}

#[test]
fn app_and_ocr_boxes_dont_match() {
    let comparison = BoxComparison::of(&[block("猫", 0, 0, false)], &[block("猫", 0, 0, true)]);
    assert_eq!(1, comparison.gone.len());
    assert_eq!(1, comparison.added.len());
}

#[test]
fn overlap_is_of_the_area_covered_together() {
    assert_eq!(1.0, BoxComparison::overlap(&Box::new(0, 0, 10, 10), &Box::new(0, 0, 10, 10)));
    assert!((1.0 / 3.0 - BoxComparison::overlap(&Box::new(0, 0, 10, 10), &Box::new(5, 0, 15, 10))).abs() <= 1e-9);
    assert_eq!(0.0, BoxComparison::overlap(&Box::new(0, 0, 10, 10), &Box::new(10, 0, 20, 10)));
    assert_eq!(1.0, BoxComparison::overlap(&Box::new(5, 5, 5, 5), &Box::new(5, 5, 5, 5)));
}
