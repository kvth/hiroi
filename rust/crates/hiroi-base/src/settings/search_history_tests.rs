use super::*;
use crate::settings::memory_store::MemoryStore;

fn queries(history: &SearchHistory) -> Vec<String> {
    history.list().into_iter().map(|e| e.query).collect()
}

#[test]
fn the_latest_comes_first_once_with_its_latest_word() {
    let store = MemoryStore::new();
    let history = SearchHistory::new(&store);
    assert_eq!(Vec::<Entry>::new(), history.list());
    history.add(&Entry::new("たべさせられた", "食べる", "たべる"), None);
    history.add(&Entry::new("eat", "食べる", "たべる"), None);
    history.add(&Entry::new("たべさせられた", "食べさせる", "たべさせる"), None);
    assert_eq!(
        vec![
            Entry::new("たべさせられた", "食べさせる", "たべさせる"),
            Entry::new("eat", "食べる", "たべる")
        ],
        history.list()
    );
}

#[test]
fn replaces_the_query_it_was_typed_on_from() {
    let store = MemoryStore::new();
    let history = SearchHistory::new(&store);
    history.add(&Entry::of_query("猫"), None);
    history.add(&Entry::of_query("たべ"), None);
    history.add(&Entry::of_query("たべさせ"), Some("たべ"));
    assert_eq!(vec!["たべさせ", "猫"], queries(&history));
}

#[test]
fn forgets_one_or_all() {
    let store = MemoryStore::new();
    let history = SearchHistory::new(&store);
    history.add(&Entry::new("猫", "猫", "ねこ"), None);
    history.add(&Entry::new("犬", "犬", "いぬ"), None);
    history.add(&Entry::new("鳥", "鳥", "とり"), None);
    history.remove("犬");
    assert_eq!(vec!["鳥", "猫"], queries(&history));
    history.clear();
    assert_eq!(Vec::<Entry>::new(), history.list());
}

#[test]
fn keeps_the_latest_ones_on_a_line_each() {
    let store = MemoryStore::new();
    let history = SearchHistory::new(&store);
    history.add(&Entry::new("一\n二\t三", "一", ""), None);
    assert_eq!(vec![Entry::new("一 二 三", "一", "")], history.list());
    history.add(&Entry::of_query("  "), None);
    for i in 1..=MAX + 5 {
        history.add(&Entry::of_query(&format!("word{i}")), None);
    }
    assert_eq!(MAX, history.list().len());
    assert_eq!(format!("word{}", MAX + 5), history.list()[0].query);
    assert_eq!("word6", history.list().last().unwrap().query);
}
