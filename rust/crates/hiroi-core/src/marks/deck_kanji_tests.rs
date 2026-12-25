use std::collections::HashSet;

use super::*;

fn deck() -> DeckKanji {
    let field_words: Dict = [
        ("食べる", vec![RuleNote::new("learning", 1), RuleNote::new("mature", 1)]),
        ("食事", vec![RuleNote::new("new", 2)]),
        ("事故", vec![RuleNote::new("mature", 3)]),
        ("見る", vec![RuleNote::new("leech", 4)]),
        ("虜", vec![RuleNote::new("new", 5)]),
    ]
    .into_iter()
    .map(|(w, n)| (w.to_string(), n))
    .collect();
    // The enabled rules, in order: leech is off
    DeckKanji::new(&field_words, &["mature", "learning", "new"].map(String::from))
}

#[test]
fn a_kanjis_words_the_best_known_first() {
    let deck = deck();
    assert_eq!(
        vec![("食べる", "mature"), ("食事", "new")],
        deck.words("食")
            .iter()
            .map(|w| (w.word.as_str(), w.rule.as_str()))
            .collect::<Vec<_>>()
    );
    assert_eq!(Some("mature"), deck.rule("食"));
    assert_eq!(Some("mature"), deck.rule("事"));
    assert_eq!("new", deck.words("事").last().unwrap().rule);
    // Only by enabled rules; kana aren't kanji
    assert_eq!(None, deck.rule("見"));
    assert_eq!(["食", "事", "故", "虜"].into_iter().collect::<HashSet<_>>(), deck.kanji().collect());
}

#[test]
fn a_kanjis_words_are_those_written_with_it() {
    let deck = deck();
    assert_eq!(Some("new"), deck.rule("虜"));
    // 擒, another spelling of 虜 from the field script, isn't the word's kanji: no words, no colour
    assert!(deck.words("擒").is_empty());
    assert_eq!(None, deck.rule("擒"));
}
