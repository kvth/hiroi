use super::*;

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

#[test]
fn keeps_kanji_and_radicals() {
    assert_eq!(some("漢"), of("漢"));
    assert_eq!(some("々"), of("々"));
    assert_eq!(some("⺅"), of("⺅"));
    assert_eq!(some("𠮟"), of("𠮟"));
    assert_eq!(some("㇒"), of("㇒"));
}

#[test]
fn kangxi_radicals_become_their_kanji() {
    assert_eq!(some("口"), of("⼝"));
    assert_eq!(some("人"), of("⼈"));
}

#[test]
fn kana_that_look_like_a_part_become_it() {
    assert_eq!(some("口"), of("ロ"));
    assert_eq!(some("八"), of("ハ"));
    assert_eq!(some("丿"), of("ノ"));
}

#[test]
fn drops_everything_else() {
    assert_eq!(None, of("あ"));
    assert_eq!(None, of("ア"));
    assert_eq!(None, of("A"));
    assert_eq!(None, of("1"));
    assert_eq!(None, of("。"));
    assert_eq!(None, of("日月"));
    assert_eq!(None, of(""));
}

#[test]
fn list_keeps_order_without_repeats() {
    assert_eq!(vec!["口", "日", "目"], of_all(&["口", "ロ", "日", "a", "目", "日本"]));
}
