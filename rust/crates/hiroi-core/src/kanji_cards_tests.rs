use super::*;
use crate::dictionary::yomitan::KanjiEntry;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_string(), b.to_string())
}

fn kanjidic() -> KanjiEntry {
    KanjiEntry {
        dictionary: "KANJIDIC".into(),
        stats: r#"{"strokes": "13", "grade": "5", "freq": "807"}"#.into(),
        ..KanjiEntry::new(
            "損",
            "ソン",
            "そこ.なう そこな.う -そこ.なう そこ.ねる -そこ.ねる",
            "",
            strings(&["damage", "loss"]),
        )
    }
}

fn jpdb() -> KanjiEntry {
    KanjiEntry {
        dictionary: "JPDB Kanji".into(),
        stats: r#"{"漢字検定": "6", "strokes": "13"}"#.into(),
        ..KanjiEntry::new(
            "損",
            "",
            "そん(68%) そこ(29%) ぞん(1%) ぞこ そこな",
            "",
            strings(&["損", "損ねる", "損傷", "機嫌を損ねる", "", "漢字分解:", "扌 員"]),
        )
    }
}

#[test]
fn sorts_out_what_a_dictionary_says() {
    let info = info(&jpdb());
    // JPDB's "meanings" are words with the kanji and, labelled, its parts
    assert!(info.meanings.is_empty());
    assert_eq!(strings(&["損", "損ねる", "損傷", "機嫌を損ねる"]), info.words);
    assert_eq!(vec![pair(PARTS_NOTE, "扌 員")], info.notes);
    // Its kun field has the readings in words, a share of them with most
    assert_eq!(
        vec![
            Reading::new("そん", USAGE, Some(68.0)),
            Reading::new("そこ", USAGE, Some(29.0)),
            Reading::new("ぞん", USAGE, Some(1.0)),
            Reading::new("ぞこ", USAGE, None),
            Reading::new("そこな", USAGE, None),
        ],
        info.readings
    );
    // KANJIDIC's are on and kun readings, its meanings meanings
    let kanjidic = super::info(&kanjidic());
    assert_eq!(strings(&["damage", "loss"]), kanjidic.meanings);
    assert_eq!(
        vec![("ソン", "on"), ("そこ.なう", "kun")],
        kanjidic
            .readings
            .iter()
            .take(2)
            .map(|r| (r.text.as_str(), r.kind))
            .collect::<Vec<_>>()
    );
    // The same reading in either: hiragana, no dash, no okurigana
    assert_eq!(
        strings(&["そん", "そこ", "そこな", "そこ"]),
        kanjidic.readings.iter().take(4).map(Reading::key).collect::<Vec<_>>()
    );
}

#[test]
fn combines_the_dictionaries() {
    let combined = combine(&[info(&kanjidic()), info(&jpdb())], "損", true);
    assert_eq!(vec![("KANJIDIC".to_string(), strings(&["damage", "loss"]))], combined.meanings);
    // Each reading once with its share of words; a prefix's or suffix's dash only if there's no plain one
    assert_eq!(vec![Readings::new(strings(&["ソン"]), Some("68%"))], combined.on);
    assert_eq!(
        vec![
            Readings::new(strings(&["そこ.なう", "そこ.ねる"]), Some("29%")),
            Readings::new(strings(&["そこな.う"]), None)
        ],
        combined.kun
    );
    // Readings only words have: those whose share is known
    assert_eq!(vec![Readings::new(strings(&["ぞん"]), Some("1%"))], combined.in_words);
    // The strokes once, the kanji itself no word
    assert_eq!(strings(&["13 strokes", "grade 5", "frequency 807", "Kanken 6"]), combined.numbers);
    assert_eq!(strings(&["損ねる", "損傷", "機嫌を損ねる"]), combined.words);
    // The parts are Hiroi's own
    assert!(combined.notes.is_empty());
    assert_eq!(vec![pair(PARTS_NOTE, "扌 員")], combine(&[info(&jpdb())], "損", false).notes);
}

#[test]
fn shows_all_readings_in_words_without_on_and_kun() {
    let combined = combine(&[info(&jpdb())], "損", false);
    assert!(combined.on.is_empty() && combined.kun.is_empty());
    assert_eq!(
        strings(&["そん", "そこ", "ぞん", "ぞこ", "そこな"]),
        combined.in_words.iter().map(|r| r.texts[0].clone()).collect::<Vec<_>>()
    );
}
