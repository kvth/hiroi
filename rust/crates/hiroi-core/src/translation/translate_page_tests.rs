use super::translate_direction::source_of;
use super::*;
use crate::settings::memory_store::MemoryStore;

#[test]
fn the_language_typed_says_which_way() {
    assert_eq!("ja", source_of("明日は雨", "en"));
    assert_eq!("ja", source_of("I said すごい", "en"));
    assert_eq!("en", source_of("It will rain tomorrow.", "en"));
    assert_eq!("de", source_of("Morgen regnet es.", "de"));
    assert_eq!("ru", source_of("Завтра дождь", "ru"));
    assert_eq!("ko", source_of("내일 비가 와요", "ko"));
    // Kanji alone are Japanese, unless the other language is Chinese; with kana, Japanese anyway
    assert_eq!("ja", source_of("東京", "en"));
    assert_eq!("zh", source_of("我喜欢猫", "zh"));
    assert_eq!("ja", source_of("猫が好き", "zh"));
    // Nothing to tell by: Japanese
    assert_eq!("ja", source_of("", "en"));
    assert_eq!("ja", source_of("123 ・", "en"));
}

#[test]
fn history_newest_first_each_text_once() {
    let store = MemoryStore::new();
    let history = TranslationHistory::new(&store);
    history.add(Entry::new("猫", "cat", "ja", "en"), None);
    history.add(Entry::new("犬", "dog", "ja", "en"), None);
    history.add(Entry::new("猫", "Cat", "ja", "en"), None);
    let pairs: Vec<(String, String)> = history.entries().into_iter().map(|e| (e.text, e.translation)).collect();
    assert_eq!(
        vec![("猫".to_string(), "Cat".to_string()), ("犬".to_string(), "dog".to_string())],
        pairs
    );
    let texts = |h: &TranslationHistory| h.entries().into_iter().map(|e| e.text).collect::<Vec<_>>();
    // Typed on from 犬: the longer text takes its place
    history.add(Entry::new("犬が好き", "I like dogs", "ja", "en"), Some("犬"));
    assert_eq!(vec!["犬が好き", "猫"], texts(&history));
    history.remove("猫");
    assert_eq!(vec!["犬が好き"], texts(&history));
    for i in 0..MAX + 5 {
        history.add(Entry::new(&i.to_string(), &i.to_string(), "ja", "en"), None);
    }
    assert_eq!(MAX, history.entries().len());
    history.clear();
    assert_eq!(Vec::<Entry>::new(), history.entries());
}
