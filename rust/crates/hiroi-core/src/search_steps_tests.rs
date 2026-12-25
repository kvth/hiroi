use super::*;

#[test]
fn back_goes_through_the_searches_not_what_was_typed_on_the_way() {
    let mut steps = SearchSteps::default();
    steps.show(Step::new("た"), 0);
    steps.show(Step::new("たべ"), 0);
    steps.show(Step::new("たべさせ"), 0);
    steps.show(Step::new("たべ"), 0);
    // A tile's word, even one the text is the start of
    steps.show(Step::of_word("食べ物", "食べ物", "たべもの"), 0);
    // A character of it tapped, its results left scrolled down
    steps.show(Step::of_word("食べ物", "食べ物", "たべもの").with_at(1), 120);
    steps.show(Step::new("*食べ*").with_handed(true), 0);
    assert_eq!(Some(Step::of_word("食べ物", "食べ物", "たべもの").with_at(1)), steps.back());
    assert_eq!(Some(Step::of_word("食べ物", "食べ物", "たべもの").with_scroll(120)), steps.back());
    assert_eq!(Some(Step::new("たべ")), steps.back());
    assert_eq!(None, steps.back());
    assert_eq!(Some(&Step::new("たべ")), steps.current());
}

#[test]
fn the_empty_page_is_no_step_but_leaving_a_search_for_it_keeps_it() {
    let mut steps = SearchSteps::default();
    steps.show(Step::new(""), 0);
    steps.show(Step::new("はし"), 0);
    steps.show(Step::new(""), 0);
    assert_eq!(Some(Step::new("はし")), steps.back());
    assert_eq!(None, steps.back());
    // ✕, then the same word again: no second step for it
    steps.show(Step::new(""), 0);
    steps.show(Step::new("はし"), 0);
    steps.show(Step::new("かみ"), 0);
    assert_eq!(Some(Step::new("はし")), steps.back());
    assert_eq!(None, steps.back());
}

#[test]
fn forgets_the_search_shown_and_the_oldest() {
    let mut steps = SearchSteps::default();
    steps.show(Step::new("猫"), 0);
    steps.show(Step::new("犬"), 0);
    steps.forget_current();
    assert_eq!(Some(&Step::new("猫")), steps.current());
    steps.show(Step::new("鳥"), 0);
    assert_eq!(Some(Step::new("猫")), steps.back());

    let mut few = SearchSteps::new(2);
    for query in ["一", "二", "三", "四"] {
        few.show(Step::new(query), 0);
    }
    assert_eq!(Some(Step::new("三")), few.back());
    assert_eq!(Some(Step::new("二")), few.back());
    assert_eq!(None, few.back());
}

#[test]
fn keeps_the_steps_when_the_page_is_made_again() {
    let mut steps = SearchSteps::default();
    steps.show(Step::new("はし"), 0);
    steps.show(Step::of_word("走る", "走る", "はしる").with_handed(true), 0);
    let mut again = SearchSteps::default();
    again.restore(&steps.save(40));
    assert_eq!(
        Some(&Step::of_word("走る", "走る", "はしる").with_handed(true).with_scroll(40)),
        again.current()
    );
    assert_eq!(Some(Step::new("はし")), again.back());
    assert_eq!(None, again.back());
    let mut empty = SearchSteps::default();
    empty.restore(&SearchSteps::default().save_default());
    assert_eq!(None, empty.current());
}

#[test]
fn the_saved_steps_have_kotlins_utf16_index_of_the_character_tapped() {
    let mut steps = SearchSteps::default();
    // 叱 after 𠮟 (two UTF-16 units) is the char at 1, Kotlin's 2
    steps.show(Step::new("𠮟叱る").with_at(1), 0);
    let saved = steps.save_default();
    assert!(saved.contains("\"at\":2"), "{saved}");
    let mut again = SearchSteps::default();
    again.restore(&saved);
    assert_eq!(Some(&Step::new("𠮟叱る").with_at(1)), again.current());
}
