use indexmap::IndexMap;
use serde_json::{Value, json};

use super::*;
use crate::anki::anki_markers;
use crate::anki::card_creator::CardData;
use crate::anki::structured_html;
use crate::dictionary::yomitan::{KanjiEntry, TermEntry};

struct Store;

impl DictionaryStore for Store {
    fn find_terms(&self, _forms: &[&str]) -> Vec<TermEntry> {
        Vec::new()
    }

    fn find_term_meta(&self, _expressions: &[&str]) -> Vec<TermMeta> {
        Vec::new()
    }

    fn find_kanji(&self, _character: &str) -> Vec<KanjiEntry> {
        Vec::new()
    }

    fn find_tags(&self, dictionary: &str, names: &[&str]) -> Vec<TagInfo> {
        let tag = |name: &str, category: &str, order: i32, notes: &str| TagInfo {
            dictionary: "Jitendex".into(),
            ..TagInfo::new(name, category, order, notes, 0)
        };
        [
            tag("v1", "partOfSpeech", 0, "Ichidan verb"),
            tag("★", "popular", -10, "high priority entry"),
        ]
        .into_iter()
        .filter(|t| names.contains(&t.name.as_str()) && dictionary == "Jitendex")
        .collect()
    }
}

fn dictionaries() -> Vec<DictionaryInfo> {
    vec![
        DictionaryInfo::new(1, "Jitendex", "", 100, 0, 0),
        DictionaryInfo {
            frequencies: 50,
            frequency_mode: Some("rank-based".into()),
            ..DictionaryInfo::new(2, "JPDB", "", 0, 50, 0)
        },
        DictionaryInfo::new(3, "NHK", "", 0, 50, 0),
    ]
}

#[allow(clippy::too_many_arguments)]
fn entry(
    expression: &str,
    reading: &str,
    tags: &str,
    rules: &str,
    score: i32,
    glossary: &str,
    sequence: i64,
    term_tags: &str,
    dictionary: &str,
    priority: i32,
) -> TermEntry {
    TermEntry {
        dictionary: dictionary.into(),
        priority,
        ..TermEntry::new(expression, reading, tags, rules, score, glossary, sequence, term_tags)
    }
}

fn meta(data: &str, mode: &str, dictionary: &str, priority: i32) -> TermMeta {
    TermMeta {
        dictionary: dictionary.into(),
        priority,
        ..TermMeta::new("食べる", mode, data)
    }
}

fn term() -> TermGroup {
    TermGroup {
        deinflected: "食べる".into(),
        ..TermGroup::new(
            "食べる",
            "たべる",
            "食べなかった",
            vec!["negative".into(), "-た".into()],
            vec![entry(
                "食べる",
                "たべる",
                "v1 ★",
                "v1",
                5,
                r#"["to eat",{"type":"structured-content","content":"to live on"}]"#,
                1358280,
                "★",
                "Jitendex",
                1,
            )],
            vec![
                meta(
                    r#"[{"reading":"たべる","frequency":{"value":480,"displayValue":"480㋕"}}]"#,
                    "freq",
                    "JPDB",
                    2,
                ),
                meta(r#"[{"reading":"くう","frequency":1}]"#, "freq", "JPDB", 2),
                meta("[\"~1200\"]", "freq", "JPDB", 2),
                meta(
                    r#"[{"reading":"たべる","pitches":[{"position":2,"devoice":[1]}]}]"#,
                    "pitch",
                    "NHK",
                    3,
                ),
            ],
        )
    }
}

fn entry_json() -> Value {
    YomitanNoteData::new(Store, dictionaries()).dictionary_entry(&term())
}

#[test]
fn gives_dictionaries_the_names_they_were_given() {
    let aliases: IndexMap<String, String> = [("Jitendex", "JTX"), ("JPDB", "Frequency")]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let named = YomitanNoteData::with(Store, dictionaries(), aliases, IndexMap::new()).dictionary_entry(&term());
    assert_eq!("JTX", named["dictionaryAlias"]);
    let definition = &named["definitions"][0];
    assert_eq!(
        ("Jitendex", "JTX"),
        (
            definition["dictionary"].as_str().unwrap(),
            definition["dictionaryAlias"].as_str().unwrap()
        )
    );
    let frequency = &named["frequencies"][0];
    assert_eq!(
        ("JPDB", "Frequency"),
        (
            frequency["dictionary"].as_str().unwrap(),
            frequency["dictionaryAlias"].as_str().unwrap()
        )
    );
    // Without one, a dictionary's alias is its title, as in Yomitan
    assert_eq!("Jitendex", entry_json()["dictionaryAlias"]);
}

#[test]
fn describes_the_term_as_yomitans_translator_does() {
    let entry = entry_json();
    assert_eq!("term", entry["type"]);
    assert_eq!(6, entry["maxOriginalTextLength"]);
    assert_eq!(1, entry["sourceTermExactMatchCount"]);
    let headword = &entry["headwords"][0];
    assert_eq!("食べる", headword["term"]);
    assert_eq!("たべる", headword["reading"]);
    let source = &headword["sources"][0];
    assert_eq!("食べなかった", source["originalText"]);
    assert_eq!("食べる", source["deinflectedText"]);
    assert_eq!("term", source["matchSource"]);
    assert_eq!(json!(["v1"]), headword["wordClasses"]);
    let rules = entry["inflectionRuleChainCandidates"][0]["inflectionRules"].as_array().unwrap();
    assert_eq!(
        vec!["negative", "-た"],
        rules.iter().map(|r| r["name"].as_str().unwrap()).collect::<Vec<_>>()
    );
}

#[test]
fn expands_tags_from_the_tag_bank_sorted_by_order() {
    let entry = entry_json();
    let tags = entry["definitions"][0]["tags"].as_array().unwrap();
    assert_eq!(
        vec!["★", "v1"],
        tags.iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>()
    );
    assert_eq!("popular", tags[0]["category"]);
    assert_eq!(json!(["high priority entry"]), tags[0]["content"]);
    let definition = &entry["definitions"][0];
    assert_eq!(2, definition["entries"].as_array().unwrap().len());
    assert_eq!(0, definition["dictionaryIndex"]);
}

#[test]
fn fills_in_the_word_where_a_dictionary_writes_a_mark_for_it() {
    let mut with_daijisen = term();
    with_daijisen.entries.push(entry(
        "食べる",
        "たべる",
        "",
        "",
        4,
        r#"[{"type":"structured-content","content":"「ひと口―・べてみる」"}]"#,
        0,
        "",
        "大辞泉",
        4,
    ));
    let marks: IndexMap<String, HeadwordMark> = IndexMap::from([("大辞泉".to_string(), HeadwordMark::Stem)]);
    let definitions =
        YomitanNoteData::with(Store, dictionaries(), IndexMap::new(), marks).dictionary_entry(&with_daijisen)["definitions"].clone();
    let filled = definitions[1]["entries"].as_array().unwrap();
    assert_eq!(1, filled.len());
    assert_eq!(
        "「ひと口<span style=\"font-weight:bold\">食</span>べてみる」",
        structured_html::item(&filled[0])
    );
    // Other dictionaries' as they are
    let mut text = String::new();
    crate::dictionary::yomitan::write_json(&definitions[0]["entries"], &mut text);
    assert_eq!(r#"["to eat",{"type":"structured-content","content":"to live on"}]"#, text);
}

#[test]
fn marks_part_of_speech_tags_that_repeat_the_previous_definitions() {
    let mut more = term();
    more.entries.push(entry(
        "食べる",
        "たべる",
        "v1",
        "v1",
        4,
        "[\"to live on\"]",
        1358280,
        "",
        "Jitendex",
        1,
    ));
    more.entries.push(entry(
        "食べる",
        "たべる",
        "v1 ★",
        "v1",
        3,
        "[\"to make a living\"]",
        1358280,
        "",
        "Jitendex",
        1,
    ));
    let entry = YomitanNoteData::new(Store, dictionaries()).dictionary_entry(&more);
    let redundant: Vec<Vec<&str>> = entry["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            d["tags"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t["redundant"] == true)
                .map(|t| t["name"].as_str().unwrap())
                .collect()
        })
        .collect();
    // Only the part of speech, only where it's the previous one's ("Compact tags" leaves them out of {glossary})
    assert_eq!(vec![vec![], vec!["v1"], vec!["v1"]], redundant);
}

#[test]
fn reads_frequencies_like_yomitan() {
    let entry = entry_json();
    let frequencies = entry["frequencies"].as_array().unwrap();
    // The one for くう is left out
    assert_eq!(2, frequencies.len());
    let by_reading = &frequencies[0];
    assert_eq!(480, by_reading["frequency"]);
    assert_eq!("480㋕", by_reading["displayValue"]);
    assert_eq!(true, by_reading["hasReading"]);
    assert_eq!("rank-based", by_reading["frequencyMode"]);
    assert_eq!(1, by_reading["dictionaryIndex"]);
    let text = &frequencies[1];
    assert_eq!(1200, text["frequency"]);
    assert_eq!(true, text["displayValueParsed"]);
    assert_eq!(false, text["hasReading"]);
}

#[test]
fn reads_pitch_accents() {
    let entry = entry_json();
    let pitch = &entry["pronunciations"][0]["pronunciations"][0];
    assert_eq!("pitch-accent", pitch["type"]);
    assert_eq!(2, pitch["positions"]);
    assert_eq!(json!([1]), pitch["devoicePositions"]);
}

fn sentence_of(text: &str, word: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let word_chars: Vec<char> = word.chars().collect();
    let start = chars.windows(word_chars.len()).position(|w| w == word_chars.as_slice()).unwrap();
    let (s, e) = sentence(text, start, start + word_chars.len(), &SentenceParsing::default());
    chars[s..e].iter().collect()
}

#[test]
fn cuts_out_sentences_as_yomitan() {
    // Ending at 。！？… and . ! ?, with any right after
    assert_eq!("今日は雨だ。", sentence_of("昨日は晴れ。今日は雨だ。明日は？", "今日"));
    assert_eq!("本当に！？", sentence_of("え……本当に！？うそ", "本当"));
    assert_eq!("え……", sentence_of("え……本当に！？うそ", "え"));
    assert_eq!("まさか", sentence_of("そんな…まさか", "まさか"));
    assert_eq!("It rains.", sentence_of("No. It rains. Yes", "rains"));
    // Quotes: a boundary, left out, unless the sentence has all of the quote
    assert_eq!("行くぞ！", sentence_of("「行くぞ！」と叫んだ。", "行く"));
    assert_eq!("「行くぞ！」と叫んだ。", sentence_of("「行くぞ！」と叫んだ。", "叫ん"));
    assert_eq!("彼は『猫』が好き。", sentence_of("彼は『猫』が好き。", "好き"));
    // Line breaks; spaces at the ends left out
    assert_eq!("二行目", sentence_of("一行目\n　二行目 \n三", "二行目"));
    // At most 200 characters either way
    assert_eq!(
        format!("{}猫{}", "あ".repeat(200), "い".repeat(200)),
        sentence_of(&format!("{}猫{}", "あ".repeat(300), "い".repeat(300)), "猫")
    );
}

#[test]
fn cuts_out_the_sentence_for_the_context() {
    let data = CardData {
        document_title: "Kindle".into(),
        url: "https://example.com/a".into(),
        ..CardData::new(term(), "昨日、パンを食べなかった。今日は食べる。", 6, 12)
    };
    let context = context(&data);
    let sentence = &context["sentence"];
    assert_eq!("昨日、パンを食べなかった。", sentence["text"]);
    assert_eq!(6, sentence["offset"]);
    assert_eq!("Kindle", context["documentTitle"]);
    assert_eq!("https://example.com/a", context["url"]);
    assert_eq!("昨日、パンを食べなかった。今日は食べる。", context["fullQuery"]);
}

#[test]
fn names_dictionary_markers_as_yomitan_does() {
    assert_eq!(
        vec!["single-glossary-jitendex", "single-frequency-number-jpdb"],
        anki_markers::dynamic_markers(&dictionaries())
    );
    assert_eq!("jmdict-english-2026-11", anki_markers::kebab_case("JMdict (English) 2026_11"));
    assert_eq!(
        vec!["expression", "mine"],
        anki_markers::inline_markers("{{#*inline \"expression\"}}a{{/inline}}\n{{~#*inline \"mine\"}}b{{/inline}}")
    );
}

/// Not Kotlin's: JavaScript's positions and lengths are UTF-16 units, outside the BMP too
#[test]
fn positions_for_javascript_are_utf16() {
    // 𠮟 is two UTF-16 units: る is char 1 of the sentence, unit 2
    let data = CardData::new(TermGroup::new("る", "る", "𠮟る", vec![], vec![], vec![]), "𠮟った。𠮟る", 5, 6);
    let context = context(&data);
    assert_eq!("𠮟る", context["sentence"]["text"]);
    assert_eq!(2, context["sentence"]["offset"]);
    assert_eq!("る", context["query"]);
    let entry = YomitanNoteData::new(Store, dictionaries()).dictionary_entry(&data.term);
    assert_eq!(3, entry["maxOriginalTextLength"]);
}
