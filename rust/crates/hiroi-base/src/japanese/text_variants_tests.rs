use indexmap::{IndexMap, IndexSet};

use super::*;

fn variants(text: &str) -> IndexMap<String, i32> {
    of(text).into_iter().map(|v| (v.text, v.steps)).collect()
}

/// The variants in hiragana without long vowel marks: what the long vowels and collapsing make of `text`
fn spelled_out(text: &str) -> IndexSet<String> {
    variants(text)
        .into_keys()
        .filter(|s| !s.chars().any(|c| c == 'ー' || matches!(c, 'ァ'..='ヶ')))
        .collect()
}

fn set(items: &[&str]) -> IndexSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn keys(map: IndexMap<String, i32>) -> IndexSet<String> {
    map.into_keys().collect()
}

#[test]
fn as_written_first_with_no_steps() {
    assert_eq!(
        Variant {
            text: "食べる".to_string(),
            steps: 0
        },
        of("食べる")[0]
    );
    assert_eq!(IndexMap::from([("食べる".to_string(), 0)]), variants("食べる"));
}

#[test]
fn half_width_kana_and_squared_words() {
    assert_eq!(Some(&1), variants("ｶﾞｯｺｳ").get("ガッコウ"));
    assert_eq!(Some(&2), variants("ｶﾞｯｺｳ").get("がっこう"));
    assert_eq!(Some(&1), variants("㍿").get("株式会社"));
    assert_eq!(Some(&1), variants("㋿").get("令和"));
}

#[test]
fn latin_letters_and_digits_in_either_width() {
    assert_eq!(Some(&1), variants("Tシャツ").get("Ｔシャツ"));
    assert_eq!(Some(&1), variants("Ｔシャツ").get("Tシャツ"));
    assert_eq!(Some(&1), variants("CD").get("ＣＤ"));
    assert_eq!(Some(&1), variants("1日").get("１日"));
}

#[test]
fn iteration_marks() {
    assert_eq!(Some(&1), variants("人〻").get("人人"));
    assert_eq!(Some(&1), variants("人〻").get("人々"));
    assert_eq!(Some(&1), variants("いすゞ").get("いすず"));
    assert_eq!(Some(&1), variants("こゝろ").get("こころ"));
    assert_eq!(Some(&1), variants("ミスヾ").get("ミスズ"));
    assert_eq!(Some(&1), variants("時時").get("時々"));
    // Nothing to repeat
    assert_eq!(IndexMap::from([("々".to_string(), 0)]), variants("々"));
}

#[test]
fn kana_in_the_other_script() {
    assert_eq!(Some(&1), variants("ごみ").get("ゴミ"));
    assert_eq!(Some(&1), variants("ゴミ").get("ごみ"));
}

#[test]
fn emphatic_sequences_collapsed() {
    let v = variants("すっっごーーい");
    assert_eq!(Some(&1), v.get("すっごーい"));
    assert_eq!(Some(&1), v.get("すごい"));
    // Not at the start or end
    assert_eq!(set(&["っす", "ッス"]), keys(variants("っす")));
    assert!(variants("すっごいっ").contains_key("すごいっ"));
}

#[test]
fn long_vowel_marks() {
    let v = variants("セーソー");
    // Hiragana, then each ー both ways after e and o
    for s in ["せえそお", "せえそう", "せいそお", "せいそう"] {
        assert_eq!(Some(&2), v.get(s), "{s}");
    }
    assert_eq!(Some(&2), variants("セ〜ソ〜").get("せいそう"));
    // ～ is normalized to ~ first
    assert_eq!(Some(&3), variants("セ～ソ～").get("せいそう"));
    // A run is one vowel; after a, i, u only that vowel; or collapsed away
    assert_eq!(set(&["すごおい", "すごうい", "すごい"]), spelled_out("すごーーい"));
    assert_eq!(set(&["かあさん", "かさん"]), spelled_out("かーさん"));
    // Small vowels drawing out a kana
    assert!(variants("すごぉい").contains_key("すごおい"));
    // Not a long vowel: ふぁ, or a mark first
    assert_eq!(set(&["ふぁん", "ファン"]), keys(variants("ふぁん")));
    assert_eq!(set(&["ーあ", "ーア"]), keys(variants("ーあ")));
}

#[test]
fn no_long_vowels_for_more_than_three() {
    assert!(
        variants("せーせーせーせー")
            .keys()
            .all(|k| !k.starts_with("せい") && !k.starts_with("せえ"))
    );
    assert_eq!(8, spelled_out("せーせーせー").iter().filter(|s| s.chars().count() == 6).count());
}
