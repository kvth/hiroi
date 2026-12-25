//! ankimark's matcher cases (test/japanese.test.mjs).

use super::note_words::extract_words;
use super::*;

fn found_with(text: &str, words: &[&str], options: Options) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    WordMatcher::with_options(words.iter().map(|w| (*w, *w)), options)
        .find(text)
        .iter()
        .map(|m| format!("{}={}", chars[m.start..m.end].iter().collect::<String>(), m.word))
        .collect()
}

fn found(text: &str, words: &[&str]) -> Vec<String> {
    found_with(text, words, Options::default())
}

#[test]
fn matches_the_whole_inflected_word_and_names_its_dictionary_form() {
    assert_eq!(vec!["パン=パン", "食べなかった=食べる"], found("昨日パンを食べなかった。", &["食べる", "パン"]));
    assert_eq!(vec!["手紙=手紙", "書いておいた=書く"], found("手紙を書いておいた", &["書く", "手紙"]));
    assert_eq!(vec!["勉強しています=勉強"], found("毎日勉強しています", &["勉強"]));
    assert_eq!(vec!["わかった=わかる"], found("もうわかった", &["わかる"]));
    assert_eq!(vec!["食べさせられた=食べる"], found("子供の頃は野菜を食べさせられた。", &["食べる"]));
}

#[test]
fn prefers_the_longest_word_and_never_overlaps() {
    assert_eq!(vec!["日本語=日本語", "話した=話す"], found("日本語を話した", &["日本", "日本語", "話す"]));
}

#[test]
fn does_not_stretch_a_word_over_unrelated_text() {
    // 書類 is a different word; 書く must not grab it
    assert_eq!(vec!["書類=書類", "書く=書く"], found("書類を書くと", &["書く", "書類"]));
    assert_eq!(vec!["学校=学校"], found("学校で", &["学校"]));
    // particles after a verb are not part of it
    assert_eq!(vec!["食べた=食べる"], found("食べたのは", &["食べる"]));
}

#[test]
fn with_conjugations_off_only_words_as_written_match() {
    assert_eq!(
        vec!["食べる=食べる"],
        found_with("食べた。食べる", &["食べる"], Options { conjugations: false, ..Default::default() })
    );
}

#[test]
fn skips_short_kana_only_words() {
    assert_eq!(vec!["ペン=ペン"], found("これはペン", &["は", "ペン"]));
    assert_eq!(vec!["は=は", "ペン=ペン"], found_with("これはペン", &["は", "ペン"], Options { kana_min_len: 1, ..Default::default() }));
}

#[test]
fn extract_words_cleans_anki_fields() {
    assert_eq!(vec!["日本語"], extract_words(" 日本[にほん] 語[ご]"));
    assert_eq!(vec!["漢字"], extract_words("<ruby>漢字<rt>かんじ</rt></ruby>"));
    assert_eq!(vec!["食べる", "喰べる"], extract_words("食べる、喰べる"));
    assert_eq!(vec!["勉強"], extract_words("勉強（する）"));
    assert_eq!(vec!["刺", "棘", "トゲ"], extract_words("(forms) 刺（★） | 棘（★） | トゲ"));
    assert_eq!(vec!["猫"], extract_words("{{c1::猫::cat}}[sound:neko.mp3]&nbsp;"));
}

#[test]
fn kana_words_match_in_the_other_script_too() {
    assert_eq!(vec!["ごみ=ゴミ"], found("ごみを捨てた", &["ゴミ"]));
    assert_eq!(vec!["トゲ=とげ"], found("トゲが刺さった", &["とげ"]));
    assert_eq!(vec!["はまった=ハマる"], found("ゲームにはまった", &["ハマる"]));
    let no_variants = Options { kana_variants: false, ..Default::default() };
    assert_eq!(1, found_with("ゴミ", &["ゴミ"], no_variants).len());
    assert_eq!(Vec::<String>::new(), found_with("ごみ", &["ゴミ"], no_variants));
    // kanji words get no variants
    assert_eq!(Vec::<String>::new(), found("たべる", &["食べる"]));
}

#[test]
fn a_note_for_the_other_spelling_wins_over_the_variant() {
    let m = WordMatcher::new([("ゴミ", "katakana"), ("ごみ", "hiragana")]);
    let triples = |text: &str| m.find(text).into_iter().map(|it| (it.word, it.entry, it.variant)).collect::<Vec<_>>();
    assert_eq!(vec![("ごみ".to_string(), "hiragana", false)], triples("ごみ"));
    assert_eq!(vec![("ゴミ".to_string(), "katakana", false)], triples("ゴミ"));
    assert!(WordMatcher::new([("ゴミ", 1)]).find("ごみ")[0].variant);
    assert_eq!(2, WordMatcher::new([("ゴミ", 1), ("日本", 2)]).size());
}

#[test]
fn variants_respect_the_kana_minimum_length() {
    assert_eq!(Vec::<String>::new(), found_with("へ", &["ヘ"], Options { kana_min_len: 2, ..Default::default() }));
}

#[test]
fn inflected_matches_are_flagged() {
    let m = WordMatcher::new([("食べる", 1)]).find("食べた");
    assert_eq!(1, m.len());
    assert!(m[0].inflected);
    assert!(!WordMatcher::new([("食べる", 1)]).find("食べる")[0].inflected);
}
