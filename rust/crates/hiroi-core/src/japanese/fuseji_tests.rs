use super::*;

#[test]
fn censored_characters_are_any_character() {
    assert!(matches("ク○ガキ", "クソガキ"));
    assert!(matches("ク×ガキ", "クソガキ"));
    assert!(matches("○ぬ", "死ぬ"));
    assert!(!matches("ク○ガキ", "クソガキ共"));
    assert!(!matches("ク○ガキ", "ワルガキ"));
}

#[test]
fn only_partly_censored() {
    assert!(is_censored("ク○ガキ"));
    assert!(is_censored("○ね"));
    assert!(!is_censored("○○"));
    assert!(!is_censored("クソガキ"));
}
