use super::*;
use crate::dictionary::translator::{LookupResult, ResultSection, TermGroup};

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

fn term(expression: &str, reading: &str, source: &str) -> TermGroup {
    TermGroup::new(expression, reading, source, Vec::new(), Vec::new(), Vec::new())
}

fn readings(result: &LookupResult) -> Vec<&str> {
    result.terms.iter().map(|t| t.reading.as_str()).collect()
}

#[test]
fn puts_the_words_read_as_the_furigana_says_first() {
    let result = LookupResult::new(
        0,
        3,
        vec![
            term("今日は", "こんにちは", "今日は"),
            term("今日", "こんにち", "今日"),
            term("今日", "きょう", "今日"),
            term("今", "いま", "今"),
        ],
        Vec::new(),
    );
    let rubies = vec![Ruby::new(0, 2, "きょう")];
    assert_eq!(
        vec!["きょう", "こんにちは", "こんにち", "いま"],
        readings(&result.clone().by_furigana("今日は", &rubies))
    );
    // Katakana readings fit too
    let katakana = LookupResult::new(0, 1, vec![term("生", "せい", "生"), term("生", "ナマ", "生")], Vec::new());
    assert_eq!(
        vec!["ナマ", "せい"],
        readings(&katakana.by_furigana("生", &[Ruby::new(0, 1, "なま")]))
    );
    // As it was without furigana, where none fits, and for a search's sections
    assert_eq!(result, result.clone().by_furigana("今日は", &[]));
    assert_eq!(result, result.clone().by_furigana("今日は", &[Ruby::new(0, 2, "あした")]));
    let sections = LookupResult {
        sections: vec![ResultSection::new(0, "words")],
        ..result
    };
    assert_eq!(sections, sections.clone().by_furigana("今日は", &rubies));
}
