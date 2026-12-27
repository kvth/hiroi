//! Port of the Kotlin core's `japanese/Japanese.kt`.

/// Kana, kanji (BMP only), iteration marks and half-width katakana.
pub fn is_japanese(c: char) -> bool {
    c == '々' || c == '〆' || matches!(c, '\u{3040}'..='ヿ') || is_kanji(c) || matches!(c, 'ｦ'..='ﾟ')
}

pub fn is_kanji(c: char) -> bool {
    matches!(c, '㐀'..='䶿' | '一'..='鿿' | '豈'..='\u{faff}')
}

/// Hiragana and katakana sit 0x60 apart (ぁ/ァ ... ゖ/ヶ, ゝ/ヽ, ゞ/ヾ).
pub fn to_hiragana(s: &str) -> String {
    s.chars().map(|c| if matches!(c, 'ァ'..='ヶ' | 'ヽ' | 'ヾ') { shift(c, -0x60) } else { c }).collect()
}

pub fn to_katakana(s: &str) -> String {
    s.chars().map(|c| if matches!(c, 'ぁ'..='ゖ' | 'ゝ' | 'ゞ') { shift(c, 0x60) } else { c }).collect()
}

fn shift(c: char, by: i32) -> char {
    char::from_u32((c as i32 + by) as u32).unwrap_or(c)
}

/// Hiragana, katakana and half-width katakana only.
pub fn is_kana_only(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| matches!(c, '\u{3040}'..='ヿ' | 'ｦ'..='ﾟ'))
}

/// A character that shows nothing and only tells where a line may break, or which way the
/// text runs: Spotify puts a word joiner between every two characters and a zero-width space
/// between words, which a lookup can't read across. Not the zero-width joiner, which emoji need.
pub fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{200b}'
            | '\u{200c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// `s` without its [`is_invisible`] characters
pub fn without_invisible(s: &str) -> String {
    if s.chars().any(is_invisible) { s.chars().filter(|&c| !is_invisible(c)).collect() } else { s.to_string() }
}
