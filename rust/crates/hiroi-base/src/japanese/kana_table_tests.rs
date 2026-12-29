use super::*;
use crate::japanese::stroke_forms::StrokeForms;

#[test]
fn has_the_rows_in_both_scripts() {
    let rows = rows();
    let row = |id: &str| rows.iter().find(|r| r.id == id).unwrap();
    assert_eq!(vec!["さ", "し", "す", "せ", "そ"], row("sa").hiragana);
    assert_eq!(vec!["サ", "シ", "ス", "セ", "ソ"], row("sa").katakana);
    assert_eq!(vec!["わ", "を", "ん"], row("wa").hiragana);
    // だ行 has ぢ and づ, ざ行 じ and ず
    assert_eq!(vec!["だ", "ぢ", "づ", "で", "ど"], row("da").hiragana);
    assert_eq!(vec!["ざ", "じ", "ず", "ぜ", "ぞ"], row("za").hiragana);
    assert_eq!(vec!["パ", "ピ", "プ", "ペ", "ポ"], row("pa").katakana);
    assert_eq!(Group::Small, row("small").group);
    assert!(row("small").hiragana.contains(&"っ") && row("small").katakana.contains(&"ッ"));
    assert!(row("alike").katakana.contains(&"シ") && row("alike").hiragana.contains(&"ぬ"));
    // 46 plain kana, 25 with dakuten
    let count = |g: Group| rows.iter().filter(|r| r.group == g).map(|r| r.hiragana.len()).sum::<usize>();
    assert_eq!((46, 25), (count(Group::Plain), count(Group::Voiced)));
}

#[test]
fn every_kana_has_its_strokes_and_romaji() {
    let forms = StrokeForms::app();
    for row in rows() {
        for k in row.hiragana.iter().chain(&row.katakana) {
            assert!(forms.has(k), "{k}");
            assert!(romaji(k).is_some(), "{k}");
        }
    }
    assert_eq!((Some("shi"), Some("tsu"), Some("wo")), (romaji("し"), romaji("ツ"), romaji("を")));
    assert_eq!((Some("ア"), Some("あ"), None), (other_script("あ"), other_script("ア"), other_script("a")));
}
