//! Port of the Kotlin core's `japanese/WrittenKanji.kt`.
//!
//! What handwriting recognition's candidates are as kanji, for writing one to look up: a single
//! kanji, radical or stroke, nothing else. Kangxi radicals (⼝) become their kanji (口), and kana
//! that look like a part (ロ, ハ, ノ) become it, since the recognizer prefers kana.

use indexmap::IndexSet;
use unicode_normalization::UnicodeNormalization;

/// Kana and the long-vowel mark, as the kanji or radical they look like
fn look_alike(text: &str) -> Option<&'static str> {
    Some(match text {
        "ロ" => "口",
        "エ" => "工",
        "カ" => "力",
        "タ" => "夕",
        "ト" => "卜",
        "ニ" => "二",
        "ハ" => "八",
        "ノ" => "丿",
        "ム" => "厶",
        "ヨ" => "彐",
        "ヒ" => "匕",
        "メ" => "乂",
        "ー" => "一",
        "へ" => "乀",
        "ヘ" => "乀",
        _ => return None,
    })
}

/// The kanji or radical `candidate` is, or None if it's none (kana, Latin letters, punctuation, several characters)
pub fn of(candidate: &str) -> Option<String> {
    let text = candidate.trim();
    if let Some(kanji) = look_alike(text) {
        return Some(kanji.to_string());
    }
    let single = |s: &str| {
        let mut chars = s.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    };
    // NFKC makes a Kangxi radical (⼈) the kanji the dictionaries have (人)
    let normalized: String = text.nfkc().collect();
    let character = single(&normalized).or_else(|| single(text))?;
    is_kanji_or_part(character).then(|| character.to_string())
}

/// `candidates` as kanji ([`of`]), the likeliest first, without repeats
pub fn of_all<S: AsRef<str>>(candidates: &[S]) -> Vec<String> {
    candidates
        .iter()
        .filter_map(|c| of(c.as_ref()))
        .collect::<IndexSet<_>>()
        .into_iter()
        .collect()
}

fn is_kanji_or_part(c: char) -> bool {
    matches!(
        c,
        '々' | '〆' | '〇'
            | '\u{2E80}'..='\u{2FDF}' // CJK radicals supplement, Kangxi radicals
            | '\u{31C0}'..='\u{31EF}' // CJK strokes
            | '\u{3400}'..='\u{4DBF}' // extension A
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}' // compatibility ideographs
            | '\u{20000}'..='\u{3FFFF}' // extensions B and on
    )
}

#[cfg(test)]
#[path = "written_kanji_tests.rs"]
mod tests;
