use super::*;

fn sample() -> KanjiParts {
    KanjiParts::new(
        "# comment\n働\t⿰亻動\t1\n動\t⿰重力\t1\n休\t⿰亻木\t1\n体\t⿰亻本\t1\n林\t⿰木木\t1\n慟\t⿰忄動\t2\n都\t⿰者阝\t1\n陸\t⿰阝坴\t1\n鬱\t⿳⿲木缶木冖⿰鬯彡\t2\n丷\t⿰①②",
    )
}

fn line(parts: &KanjiParts, kanji: &str) -> Option<String> {
    parts.line(kanji)
}

#[test]
fn parts_in_order_with_the_kanji_they_are_forms_of() {
    let sample = sample();
    assert_eq!(vec![Part::new("亻", Some("人")), Part::new("動", Some("動"))], sample.parts("働"));
    assert_eq!(Some("亻(人) + 動".to_string()), line(&sample, "働"));
    assert_eq!(Some("木 + 木".to_string()), line(&sample, "林"));
    // Nested descriptions: all their parts, in order
    assert_eq!(Some("木 + 缶 + 木 + 冖 + 鬯 + 彡".to_string()), line(&sample, "鬱"));
    // 阝: 阜 on the left, 邑 on the right
    assert_eq!(Some("阝(阜) + 坴".to_string()), line(&sample, "陸"));
    assert_eq!(Some("者 + 阝(邑)".to_string()), line(&sample, "都"));
    // Parts without a character of their own
    assert_eq!(Some("… + …".to_string()), line(&sample, "丷"));
    assert_eq!(None, sample.parts("丷")[0].kanji);
    assert_eq!(None, line(&sample, "木"));
}

#[test]
fn used_in_the_commonest_first_with_the_forms_too() {
    let sample = sample();
    assert_eq!(vec!["働", "慟"], sample.used_in("動"));
    // 人's kanji are those with 亻
    assert_eq!(vec!["休", "体", "働"], sample.used_in("人"));
    assert_eq!(vec!["休", "林", "鬱"], sample.used_in("木"));
    assert!(sample.has("木"));
    assert!(sample.has("力"));
    assert!(!sample.has("犬"));
}

#[test]
fn the_apps_data() {
    let parts = KanjiParts::app();
    assert_eq!(Some("亻(人) + 動".to_string()), parts.line("働"));
    assert_eq!(Some("重 + 力".to_string()), parts.line("動"));
    // 𧈧, which phones' fonts don't have, as its own parts
    assert_eq!(Some("弓 + 厶 + 虫".to_string()), parts.line("強"));
    assert!(parts.used_in("人").iter().take(24).any(|k| k == "休"));
    // The common ones first
    let first: Vec<String> = parts.used_in("寺").into_iter().take(8).collect();
    assert!(["持", "時", "特", "等", "待"].iter().all(|k| first.iter().any(|x| x == k)));
}
