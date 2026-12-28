use std::collections::HashSet;

use indexmap::IndexMap;

use super::*;
use crate::dictionary::translator::{LookupResult, TermGroup};
use crate::dictionary::yomitan::{KanjiEntry, TermEntry, TermMeta};

fn entry(glossary: &str) -> TermEntry {
    TermEntry {
        dictionary: "Jitendex".into(),
        ..TermEntry::new("新しい", "あたらしい", "", "adj-i", 0, glossary, 0, "")
    }
}

fn word(entries: Vec<TermEntry>) -> TermGroup {
    TermGroup::new("新しい", "あたらしい", "新しい", vec![], entries, vec![])
}

fn brief(headword: &str, reading: &str, meanings: Vec<Meaning>) -> ResultBrief {
    ResultBrief::new(headword, reading, meanings, None)
}

fn of(result: &LookupResult) -> Option<ResultBrief> {
    ResultBrief::of(result, &HashSet::new(), &IndexMap::new())
}

#[test]
fn the_first_words_first_meanings() {
    // Jitendex: the glossary list among tags and an example
    let jitendex = r#"[{"type":"structured-content","content":[
            {"tag":"span","data":{"content":"part-of-speech-info"},"content":"adjective"},
            {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"new"},{"tag":"li","content":"novel"},{"tag":"li","content":"fresh"},{"tag":"li","content":"recent"}]},
            {"tag":"div","data":{"content":"example-sentence"},"content":"新しい車"}]}]"#;
    let other = TermGroup::new("新", "しん", "新", vec![], vec![entry("[\"new\"]")], vec![]);
    assert_eq!(
        Some(brief("新しい", "あたらしい", vec![Meaning::new("new; novel; fresh", Some("en"))])),
        of(&LookupResult::new(0, 3, vec![word(vec![entry(jitendex)]), other], vec![]))
    );
}

#[test]
fn an_entry_without_meanings_is_passed_over() {
    // A form of another word: [term, [rules]]
    let result = LookupResult::new(
        0,
        3,
        vec![word(vec![entry(r#"[["新しい", ["adj-i"]]]"#), entry("[\"new\"]")])],
        vec![],
    );
    assert_eq!(
        Some(vec![Meaning::new("new", Some("en"))]),
        of(&result).map(|b| b.meanings)
    );
}

#[test]
fn no_reading_for_a_kana_word() {
    let kana = TermGroup::new("いつ", "いつ", "いつ", vec![], vec![entry("[\"when\"]")], vec![]);
    assert_eq!(
        Some(brief("いつ", "", vec![Meaning::new("when", Some("en"))])),
        of(&LookupResult::new(0, 2, vec![kana], vec![]))
    );
}

#[test]
fn a_kanji_when_only_kanji_were_found() {
    let kanji = KanjiEntry::new(
        "損",
        "ソン",
        "そこ.なう そこ.ねる",
        "",
        vec!["damage".into(), "loss".into(), "disadvantage".into(), "hurt".into()],
    );
    assert_eq!(
        Some(brief("損", "ソン、そこ.なう、そこ.ねる", vec![Meaning::new("damage; loss; disadvantage", None)])),
        of(&LookupResult::new(0, 1, vec![], vec![kanji]))
    );
    assert_eq!(None, of(&LookupResult::new(0, 1, vec![], vec![])));
}

#[test]
fn a_line_for_each_language() {
    fn entry(glossary: &str, dictionary: &str) -> TermEntry {
        TermEntry {
            dictionary: dictionary.into(),
            ..TermEntry::new("新しい", "あたらしい", "", "adj-i", 0, glossary, 0, "")
        }
    }
    let languages: IndexMap<String, String> = [("Jitendex", "en"), ("JMdict English", "en"), ("Wadoku", "de"), ("大辞林", "ja")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let term = word(vec![
        entry("[\"neu\", \"frisch\"]", "Wadoku"),
        entry("[\"new\", \"novel\"]", "Jitendex"),
        entry("[\"fresh\"]", "JMdict English"),
        entry("[\"今までになかった\"]", "大辞林"),
    ]);
    // In the dictionaries' order, each language's first entry; Japanese definitions left out
    assert_eq!(vec![Meaning::new("neu; frisch", Some("de")), Meaning::new("new; novel", Some("en"))], meanings_of(&term, &languages));
    // A language only where the word has an entry in it
    assert_eq!(vec![Meaning::new("new; novel", Some("en"))], meanings_of(&word(vec![entry("[\"new\", \"novel\"]", "Jitendex")]), &languages));
    // Japanese ones when there are no others, without saying so
    assert_eq!(vec![Meaning::new("今までになかった", None)], meanings_of(&word(vec![entry("[\"今までになかった\"]", "大辞林")]), &languages));
    // No label for English; a flag, or the code (DE) where a flag isn't wanted
    assert_eq!(None, Meaning::new("new", Some("en")).label(true));
    assert_eq!(None, Meaning::new("今までになかった", None).label(true));
    assert_eq!(Some("\u{1F1E9}\u{1F1EA}".to_string()), Meaning::new("neu", Some("de")).label(true));
    assert_eq!(Some("DE".to_string()), Meaning::new("neu", Some("de")).label(false));
    assert_eq!(Some("EO".to_string()), Meaning::new("nova", Some("eo")).label(true));
}

#[test]
fn wadokus_line_is_the_first_gloss_of_each_meaning() {
    let wadoku = |glossary: &str| TermEntry {
        dictionary: "和独大辞典".into(),
        ..TermEntry::new("新しい", "あたらしい", "", "", 0, glossary, 0, "")
    };
    let languages: IndexMap<String, String> = [("和独大辞典".to_string(), "de".to_string())].into_iter().collect();
    let text = "atarashii 新しい adj. (1) neu, frisch; modern.\n◇ ～家 ~ ie das neue Haus\n(2) frisch, unverbraucht.";
    assert_eq!(
        vec![Meaning::new("neu; frisch", Some("de"))],
        meanings_of(&word(vec![wadoku(&serde_json::to_string(&[text]).unwrap())]), &languages)
    );
    // Written otherwise, its glosses as before
    assert_eq!(vec![Meaning::new("neu; frisch", Some("de"))], meanings_of(&word(vec![wadoku("[\"neu\", \"frisch\"]")]), &languages));
}

#[test]
fn the_words_rank_from_its_frequency_lists() {
    fn freq_of(value: &str, dictionary: &str, expression: &str) -> TermMeta {
        TermMeta {
            dictionary: dictionary.into(),
            ..TermMeta::new(expression, "freq", format!("[{value}]"))
        }
    }
    let freq = |value: &str, dictionary: &str| freq_of(value, dictionary, "新しい");
    let brief_with = |meta: Vec<TermMeta>, occurrence_based: &[&str]| {
        let term = TermGroup {
            meta,
            ..word(vec![entry("[\"new\"]")])
        };
        let occurrence_based: HashSet<String> = occurrence_based.iter().map(|s| s.to_string()).collect();
        ResultBrief::of(&LookupResult::new(0, 3, vec![term], vec![]), &occurrence_based, &IndexMap::new()).map(|b| (b.rank, b.kana_rank)).unwrap()
    };
    assert_eq!((None, None), brief_with(vec![], &[]));
    // One list: its lowest rank for the word
    assert_eq!((Some(480), None), brief_with(vec![freq("480", "JPDB"), freq("900", "JPDB")], &[]));
    // Another reading's, another word's and a list of occurrences aren't
    assert_eq!(
        (Some(480), None),
        brief_with(
            vec![
                freq("480", "JPDB"),
                freq(r#"{"reading":"あらた","frequency":5}"#, "JPDB"),
                freq_of("3", "JPDB", "新"),
                freq("100000", "Count")
            ],
            &["Count"]
        )
    );
    // Several: their harmonic mean
    assert_eq!((Some(240), None), brief_with(vec![freq("160", "JPDB"), freq("480", "BCCWJ")], &[]));
    // Its rank in kana (㋕) beside its spelling's, lower or not, from text in kana too
    let in_kana = |value: i32, dictionary: &str| freq(&format!(r#"{{"value":{value},"displayValue":"{value}㋕"}}"#), dictionary);
    assert_eq!((Some(480), Some(90)), brief_with(vec![freq("480", "JPDB"), in_kana(90, "JPDB")], &[]));
    assert_eq!((Some(480), Some(900)), brief_with(vec![freq("480", "JPDB"), in_kana(900, "JPDB")], &[]));
    // Up to ten times its spelling's
    assert_eq!((Some(480), Some(4800)), brief_with(vec![freq("480", "JPDB"), in_kana(4800, "JPDB")], &[]));
    assert_eq!((Some(480), None), brief_with(vec![freq("480", "JPDB"), in_kana(4801, "JPDB")], &[]));
    assert_eq!((Some(240), Some(300)), brief_with(vec![freq("480", "JPDB"), in_kana(300, "JPDB"), freq("160", "BCCWJ")], &[]));
    assert_eq!((None, Some(90)), brief_with(vec![in_kana(90, "JPDB")], &[]));
    let term = TermGroup {
        source: "あたらしい".into(),
        meta: vec![freq("480", "JPDB"), in_kana(90, "JPDB")],
        ..word(vec![entry("[\"new\"]")])
    };
    let from_kana = of(&LookupResult::new(0, 5, vec![term], vec![])).unwrap();
    assert_eq!((Some(480), Some(90)), (from_kana.rank, from_kana.kana_rank));
}
