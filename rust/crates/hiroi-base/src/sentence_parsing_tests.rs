use super::*;

fn of(parsing: &SentenceParsing, text: &str, word: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = text[..text.find(word).unwrap()].chars().count();
    let (s, e) = parsing.sentence(text, start, start + word.chars().count());
    chars[s..e].iter().collect()
}

fn with_mode(mode: &str) -> SentenceParsing {
    SentenceParsing { mode: mode.to_string(), ..Default::default() }
}

fn with_characters(characters: Vec<Terminator>) -> SentenceParsing {
    SentenceParsing { characters, ..Default::default() }
}

fn with_extent(scan_extent: i32) -> SentenceParsing {
    SentenceParsing { scan_extent, ..Default::default() }
}

#[test]
fn lines_only_or_nothing() {
    let text = "昨日は晴れ。今日は雨だ。\n明日は？";
    assert_eq!("昨日は晴れ。今日は雨だ。", of(&with_mode("newlines"), text, "今日"));
    assert_eq!(text, of(&with_mode("none"), text, "今日"));
    // Line breaks don't end it
    assert_eq!("今日は\n明日は？", of(&with_mode("custom-no-newlines"), "今日は\n明日は？いや", "明日"));
}

#[test]
fn characters_of_ones_own() {
    // 、 ends a sentence too; ？ is turned off
    let parsing = with_characters(
        DEFAULT_CHARACTERS
            .iter()
            .map(|t| if t.character1 == '？' { t.with_enabled(false) } else { *t })
            .chain([Terminator::new('、')])
            .collect(),
    );
    assert_eq!("昨日は？今日は、", of(&parsing, "昨日は？今日は、雨だ。", "今日"));
    assert_eq!("雨だ。", of(&parsing, "昨日は？今日は、雨だ。", "雨"));
    // A quote that's part of the sentence
    let quotes = with_characters(vec![Terminator::quote('「', '」').with_includes(true, true), Terminator::new('。')]);
    assert_eq!("「行くぞ！」", of(&quotes, "彼は「行くぞ！」と叫んだ。", "行く"));
    // An ending character the sentence after it starts with, as Spanish ¿
    let spanish = with_characters(vec![Terminator::new('¿').with_includes(true, false), Terminator::new('?')]);
    assert_eq!("¿Qué?", of(&spanish, "Hola. ¿Qué?", "Qué"));
}

#[test]
fn scans_as_far_as_the_extent() {
    // As Yomitan, [extent] before the word and twice that less what was before it after the word
    assert_eq!("い猫は", of(&with_extent(1), "黒い猫はいる。", "猫"));
    assert_eq!("黒い猫はい", of(&with_extent(2), "黒い猫はいる。", "猫"));
    assert_eq!("猫", of(&with_extent(0), "黒い猫はいる。", "猫"));
}

#[test]
fn reads_yomitans_settings() {
    let yomitan: Value = serde_json::from_str(
        r#"{"scanExtent": 50, "terminationCharacterMode": "custom-no-newlines", "terminationCharacters": [
            {"enabled": true, "character1": "「", "character2": "」", "includeCharacterAtStart": false, "includeCharacterAtEnd": false},
            {"enabled": false, "character1": "。", "character2": null, "includeCharacterAtStart": false, "includeCharacterAtEnd": true}]}"#,
    )
    .unwrap();
    let parsing = SentenceParsing::from_json(Some(&yomitan));
    assert_eq!(
        SentenceParsing::new(50, "custom-no-newlines", vec![Terminator::quote('「', '」'), Terminator::new('。').with_enabled(false)]),
        parsing
    );
    assert_eq!(parsing, SentenceParsing::from_json_str(Some(&parsing.to_json().to_string())));
    assert_eq!(SentenceParsing::default(), SentenceParsing::from_json_str(Some("not json")));
    assert_eq!(SentenceParsing::default(), SentenceParsing::from_json(Some(&SentenceParsing::default().to_json())));
}
