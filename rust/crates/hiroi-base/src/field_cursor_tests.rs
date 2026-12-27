use super::*;

#[test]
fn the_character_the_cursor_is_at() {
    // |食べた, 食|べた: the one after
    assert_eq!(Some(0), character("食べたい", 0));
    assert_eq!(Some(1), character("食べたい", 1));
    // At the end, as when typing: the one before
    assert_eq!(Some(3), character("食べたい", 4));
    // Before what isn't Japanese: the one before
    assert_eq!(Some(1), character("寿司 OK", 2));
    // No Japanese on either side, or out of the text
    assert_eq!(None, character("OK 寿司", 1));
    assert_eq!(None, character("", 0));
    assert_eq!(None, character("寿司", 3));
}

#[test]
fn the_word_its_in() {
    // 昨日、寿司を食べた
    let words = vec![0..=1, 3..=4, 5..=5, 6..=8];
    assert_eq!(6, word_start(&words, 8));
    assert_eq!(0, word_start(&words, 1));
    assert_eq!(2, word_start(&words, 2));
}
