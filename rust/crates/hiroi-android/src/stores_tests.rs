use super::*;
use crate::test_support::TempDir;

fn stores(temp: &TempDir) -> (LookupHistory, WordComments) {
    (
        LookupHistory::new(temp.0.join("lookups.tsv")),
        WordComments::new(temp.0.join("comments.json")),
    )
}

fn json_of(answer: Option<String>) -> Value {
    serde_json::from_str(&answer.unwrap()).unwrap()
}

#[test]
fn tells_the_stats_page_its_periods_and_words_and_clears() {
    let temp = TempDir::new();
    let (history, comments) = stores(&temp);
    let zone = &Zone::fixed(9 * 3600);
    let now = now_millis();
    history.looked_up("猫", "ねこ", now);
    history.looked_up("猫", "ねこ", now);
    history.looked_up("犬", "いぬ", now - 40 * 86_400_000);
    history.card_added("鳥", "とり", now);
    let run = |kind: &str, args: &str| run(&history, &comments, zone, kind, args).unwrap();
    assert_eq!(json!({"lookups": 2, "words": 1, "cards": 1}), json_of(run("period", "1")));
    assert_eq!(json!({"lookups": 3, "words": 2, "cards": 1}), json_of(run("period", "")));
    let words = json_of(run("words", ""));
    assert_eq!(
        json!(["猫", "犬", "鳥"]),
        json!(words.as_array().unwrap().iter().map(|w| w["word"].clone()).collect::<Vec<_>>())
    );
    assert_eq!(
        json!({"word": "猫", "reading": "ねこ", "lookups": 2, "first": now, "last": now, "cards": 0}),
        words[0]
    );
    assert_eq!(json!(["猫"]), json_of(run("lookedUpAtLeast", "2")));
    assert_eq!(None, run("clear", ""));
    assert_eq!(json!({"lookups": 0, "words": 0, "cards": 0}), json_of(run("period", "")));
}

#[test]
fn exports_and_merges_what_a_settings_file_has() {
    let temp = TempDir::new();
    let (history, comments) = stores(&temp);
    let zone = &Zone::UTC;
    history.looked_up("猫", "ねこ", 1_000);
    comments.set("猫", "ねこ", "cat");
    let text = run(&history, &comments, zone, "text", "").unwrap().unwrap();
    let json = run(&history, &comments, zone, "comments", "").unwrap().unwrap();
    let summary = json!({"comments": json, "lookups": text}).to_string();
    assert_eq!(
        json!({"comments": 1, "lookups": 1, "words": 1, "cards": 0}),
        json_of(run(&history, &comments, zone, "summary", &summary).unwrap())
    );

    // Another phone's
    let there = TempDir::new();
    let (other, other_comments) = stores(&there);
    other.looked_up("猫", "ねこ", 2_000);
    let run = |kind: &str, args: &str| run(&other, &other_comments, zone, kind, args).unwrap();
    assert_eq!(Some("1".to_string()), run("merge", &text));
    assert_eq!(Some("0".to_string()), run("merge", &text));
    assert_eq!(Some(2), other.stats("猫").map(|s| s.lookups));
    assert_eq!(Some("1".to_string()), run("mergeComments", &json));
    assert_eq!(Some("cat".to_string()), other_comments.get("猫", "ねこ"));
    assert!(super::run(&other, &other_comments, zone, "mergeComments", "[1]").is_err());
    assert!(super::run(&other, &other_comments, zone, "summary", r#"{"comments": "{oops", "lookups": ""}"#).is_err());
    // A file without comments or lookups
    assert_eq!(
        json!({"comments": 0, "lookups": 0, "words": 0, "cards": 0}),
        json_of(run("summary", r#"{"comments": null, "lookups": ""}"#))
    );
}
