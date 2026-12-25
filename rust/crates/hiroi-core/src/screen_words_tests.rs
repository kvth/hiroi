use super::*;
use crate::anki::furigana::{self, Segment, TermGroupLike};

// 昨日、寿司を食べた。 as the dictionaries split it
fn words() -> Vec<Vec<Segment>> {
    vec![
        vec![Segment::read("昨日", "きのう")],
        vec![Segment::kana("、")],
        vec![Segment::read("寿司", "すし")],
        vec![Segment::kana("を")],
        vec![Segment::read("食", "た"), Segment::kana("べた")],
        vec![Segment::kana("。")],
    ]
}

#[test]
fn readings_over_each_words_kanji_and_where_the_words_are() {
    let screen = ScreenWords::of(&words());
    assert_eq!(
        vec![Ruby::new(0, 2, "きのう"), Ruby::new(3, 5, "すし"), Ruby::new(6, 7, "た")],
        screen.rubies
    );
    // Punctuation is no word
    assert_eq!(vec![0..=1, 3..=4, 5..=5, 6..=8], screen.words);
}

#[test]
fn no_readings_for_the_words_you_have_nor_where_the_page_gives_them() {
    // 寿司 is in Anki (marked 3..4); the page has <ruby> over 昨日
    let screen = ScreenWords::of_with(&words(), std::slice::from_ref(&(3..=4)), &[Ruby::new(0, 2, "きのう")]);
    assert_eq!(vec![Ruby::new(6, 7, "た")], screen.rubies);
    // Still words
    assert_eq!(vec![0..=1, 3..=4, 5..=5, 6..=8], screen.words);
}

#[test]
fn a_known_word_inside_a_longer_one_doesnt_hide_the_longers_readings() {
    // 食 alone known: 食べた is still a word of its own
    assert_eq!(
        vec![Ruby::new(0, 2, "きのう"), Ruby::new(3, 5, "すし"), Ruby::new(6, 7, "た")],
        ScreenWords::of_with(&words(), std::slice::from_ref(&(6..=6)), &[]).rubies
    );
}

#[test]
fn the_whole_text_is_counted() {
    // Latin text no word starts in, then a word
    let segments = furigana::for_text("OK 本", |text, i| {
        (text.chars().nth(i) == Some('本')).then(|| TermGroupLike::new("本", "本", "ほん"))
    });
    let screen = ScreenWords::of(&segments);
    assert_eq!(vec![Ruby::new(3, 4, "ほん")], screen.rubies);
    assert_eq!(vec![3..=3], screen.words);
}

#[test]
fn steps_to_the_next_word_and_back_past_punctuation() {
    let screen = ScreenWords::of(&words());
    // From 昨日 over 、 to 寿司, then を
    assert_eq!(Some(3..=4), screen.step(Some((0, 2)), true));
    assert_eq!(Some(5..=5), screen.step(Some((3, 5)), true));
    assert_eq!(Some(0..=1), screen.step(Some((3, 5)), false));
    // Nothing looked up yet: the first or last word
    assert_eq!(Some(0..=1), screen.step(None, true));
    assert_eq!(Some(6..=8), screen.step(None, false));
    // At either end, nowhere
    assert_eq!(None, screen.step(Some((6, 9)), true));
    assert_eq!(None, screen.step(Some((0, 2)), false));
}

#[test]
fn a_word_looked_up_from_within_one_steps_on_from_its_end_and_back_to_its_start() {
    let screen = ScreenWords::of(&words());
    // 司 tapped (4 to 5): on to を, back to 寿司
    assert_eq!(Some(5..=5), screen.step(Some((4, 5)), true));
    assert_eq!(Some(3..=4), screen.step(Some((4, 5)), false));
    // A lookup longer than the split (寿司を as one, 3 to 6) goes on after all of it
    assert_eq!(Some(6..=8), screen.step(Some((3, 6)), true));
}
