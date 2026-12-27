use super::*;
use crate::dictionary::translator::ResultSection;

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
