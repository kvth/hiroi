use super::*;

fn s(text: &str) -> Option<String> {
    Some(text.to_string())
}

#[test]
fn reads_the_text_as_its_furigana_says() {
    // 今日は<ruby>漢字<rt>かんじ</rt></ruby>を<ruby>読<rt>よ</rt></ruby>みます。
    let text = "今日は漢字を読みます。";
    let rubies = vec![Ruby::new(3, 5, "かんじ"), Ruby::new(6, 7, "よ")];
    assert_eq!(s("かんじ"), furigana(text, &rubies, 3, 5));
    // Up to the last ruby: what comes after it may be inflected
    assert_eq!(s("かんじをよ"), furigana(text, &rubies, 3, 10));
    assert_eq!(s("よ"), furigana(text, &rubies, 6, 10));
    // From inside a ruby's base, from where none starts, past a kanji without one
    assert_eq!(None, furigana(text, &rubies, 4, 5));
    assert_eq!(None, furigana(text, &rubies, 0, 3));
    assert_eq!(s("かんじ"), furigana("漢字分", &[Ruby::new(0, 2, "かんじ")], 0, 3));
    // A ruby that the text ends inside of
    assert_eq!(None, furigana(text, &rubies, 3, 4));
    // Katakana furigana, a ruby per character
    assert_eq!(
        s("とうきょう"),
        furigana("東京", &[Ruby::new(0, 1, "トウ"), Ruby::new(1, 2, "きょう")], 0, 2)
    );
}
