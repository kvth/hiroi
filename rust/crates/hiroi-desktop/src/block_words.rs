//! A block's words, as the dictionaries split its text (core's `LookupSession::parse`), for
//! stepping through them: the Kotlin app's BlockWords.kt.

use hiroi_core::anki::furigana::Segment;
use hiroi_core::japanese::japanese;

/// Where each word with Japanese in it starts and ends in `text` (char indices), punctuation and
/// the like left out; None without any (no dictionaries to split it with).
pub fn of(text: &str, segments: &[Vec<Segment>]) -> Option<Vec<(usize, usize)>> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let mut words = Vec::new();
    for word in segments {
        let written: Vec<char> = word.iter().flat_map(|it| it.text.chars()).collect();
        if written.is_empty() {
            continue;
        }
        let Some(start) = (at..=chars.len().saturating_sub(written.len())).find(|&i| chars[i..].starts_with(&written)) else {
            continue;
        };
        at = start + written.len();
        if written.iter().copied().any(japanese::is_japanese) {
            words.push((start, at));
        }
    }
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_placed_in_the_text_and_punctuation_left_out() {
        let text = "今日は、晴れ。";
        let segments = vec![
            vec![Segment::read("今日", "きょう")],
            vec![Segment::kana("は")],
            vec![Segment::kana("、")],
            vec![Segment::read("晴", "は"), Segment::kana("れ")],
            vec![Segment::kana("。")],
        ];
        assert_eq!(Some(vec![(0, 2), (2, 3), (4, 6)]), of(text, &segments));
    }

    #[test]
    fn without_words_there_are_none() {
        assert_eq!(None, of("今日は", &[]));
        assert_eq!(None, of("。", &[vec![Segment::kana("。")]]));
    }
}
