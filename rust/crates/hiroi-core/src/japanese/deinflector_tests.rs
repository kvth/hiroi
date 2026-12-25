use super::*;

fn forms(text: &str) -> Vec<String> {
    deinflect(text).into_iter().map(|d| d.text).collect()
}

// ankimark's cases (test/japanese.test.mjs), which Yomitan's rules cover as well.
#[test]
fn deinflects_verbs_adjectives_and_chains_back_to_the_dictionary_form() {
    let cases = [
        ("食べた", "食べる"),
        ("食べない", "食べる"),
        ("食べなかった", "食べる"),
        ("食べます", "食べる"),
        ("食べませんでした", "食べる"),
        ("食べたい", "食べる"),
        ("食べたかった", "食べる"),
        ("食べられる", "食べる"),
        ("食べさせられなかった", "食べる"),
        ("食べている", "食べる"),
        ("食べてる", "食べる"),
        ("食べていた", "食べる"),
        ("食べちゃった", "食べる"),
        ("食べれば", "食べる"),
        ("食べよう", "食べる"),
        ("書いた", "書く"),
        ("書いて", "書く"),
        ("書かない", "書く"),
        ("書きます", "書く"),
        ("書ける", "書く"),
        ("書かれた", "書く"),
        ("書こう", "書く"),
        ("書けば", "書く"),
        ("書いておく", "書く"),
        ("書いとく", "書く"),
        ("泳いだ", "泳ぐ"),
        ("話した", "話す"),
        ("待った", "待つ"),
        ("死んだ", "死ぬ"),
        ("遊んだ", "遊ぶ"),
        ("読んだ", "読む"),
        ("帰った", "帰る"),
        ("買った", "買う"),
        ("買わない", "買う"),
        ("行った", "行く"),
        ("行って", "行く"),
        ("わかった", "わかる"),
        ("勉強した", "勉強する"),
        ("勉強しません", "勉強する"),
        ("勉強できる", "勉強する"),
        ("来た", "来る"),
        ("来ない", "来る"),
        ("来ます", "来る"),
        ("こなかった", "くる"),
        ("きた", "くる"),
        ("高かった", "高い"),
        ("高くて", "高い"),
        ("高くない", "高い"),
        ("高くなかった", "高い"),
        ("高ければ", "高い"),
        // Yomitan gives よい, the form dictionaries list いい under.
        ("よかった", "よい"),
        ("行かなきゃ", "行く"),
        ("食べたら", "食べる"),
        ("読んだり", "読む"),
        // Beyond ankimark's rules
        ("行っちまった", "行く"),
        ("食べなさい", "食べる"),
        ("知らん", "知る"),
        ("問うた", "問う"),
        ("いらっしゃいます", "いらっしゃる"),
    ];
    for (form, base) in cases {
        let found = forms(form);
        assert!(
            found.iter().any(|f| f == base),
            "{form} -> {base}, got {:?}",
            &found[..found.len().min(8)]
        );
    }
}

#[test]
fn suru_verbs_also_give_the_noun() {
    assert!(forms("勉強した").iter().any(|f| f == "勉強"));
    assert!(forms("勉強する").iter().any(|f| f == "勉強"));
    assert!(!forms("愛した").iter().any(|f| f == "愛"));
}

#[test]
fn names_the_inflections_from_the_dictionary_form_out() {
    let deinflection = deinflect("食べさせられた").into_iter().find(|d| d.text == "食べる").unwrap();
    assert_eq!(vec!["causative", "potential or passive", "-た"], deinflection.inflections);
    assert_eq!(
        vec!["する", "-ます", "-た"],
        deinflect("勉強しました")
            .into_iter()
            .find(|d| d.text == "勉強")
            .unwrap()
            .inflections
    );
}

#[test]
fn matches_entries_by_their_yomitan_rules() {
    let first = |text: &str, form: &str| deinflect(text).into_iter().find(|d| d.text == form).unwrap();
    let ichidan = first("食べた", "食べる");
    assert!(accepts(ichidan.conditions, "v1"));
    assert!(accepts(ichidan.conditions, "v1 vt"));
    assert!(!accepts(ichidan.conditions, "v5"));
    assert!(!accepts(ichidan.conditions, ""));

    let noun = first("勉強した", "勉強");
    assert!(accepts(noun.conditions, "vs"));
    assert!(!accepts(noun.conditions, "n"));

    let adjective = first("高かった", "高い");
    assert!(accepts(adjective.conditions, "adj-i"));

    let as_written = deinflect("猫").remove(0);
    assert!(accepts(as_written.conditions, ""));
}

// As JL: the archaic verbs Yomitan's rules leave out
#[test]
fn classical_su_verbs_go_as_suru_does() {
    let classical = |text: &str| {
        deinflect(text)
            .into_iter()
            .filter(|d| d.conditions == CLASSICAL_SU)
            .collect::<Vec<_>>()
    };
    for form in ["死した", "死して", "死せず", "死せぬ", "死すれば", "死せよ", "死せられる"] {
        assert!(
            classical(form).iter().any(|d| d.text == "死す"),
            "{form} -> 死す, got {:?}",
            classical(form)
        );
    }
    assert_eq!(
        vec!["-ず"],
        classical("死せず").into_iter().find(|d| d.text == "死す").unwrap().inflections
    );
    // 死する as written is the modern verb, not a form of 死す
    assert!(classical("死する").is_empty());

    let form = classical("死せず").remove(0);
    assert!(accepts_word(form.conditions, "vs", "死す", "しす", ""));
    assert!(accepts_word(form.conditions, "", "死す", "しす", "vs-c"));
    assert!(!accepts_word(form.conditions, "", "死す", "しす", ""));
    assert!(!accepts_word(form.conditions, "v5", "死す", "しす", ""));
    // A する noun written in katakana isn't a classical verb
    assert!(!accepts_word(form.conditions, "vs", "キス", "きす", ""));
}

#[test]
fn yodan_verbs_in_ru_go_as_godan_verbs() {
    let godan = |text: &str, word: &str| deinflect(text).into_iter().filter(|d| d.text == word).collect::<Vec<_>>();
    for (text, word) in [
        ("おじゃらぬ", "おじゃる"),
        ("おじゃった", "おじゃる"),
        ("おじゃります", "おじゃる"),
        ("恐らず", "恐る"),
        ("おじゃれば", "おじゃる"),
    ] {
        let reading = if word == "恐る" { "おそる" } else { "" };
        assert!(
            godan(text, word).iter().any(|d| accepts_word(d.conditions, "", word, reading, "")),
            "{text} -> {word}"
        );
    }
    let form = godan("恐らず", "恐る").into_iter().find(|d| d.conditions != 0).unwrap();
    // Jitendex has no rules for them; JMdict for Yomitan tags them
    assert!(accepts_word(form.conditions, "", "漁る", "すなどる", ""));
    assert!(accepts_word(form.conditions, "", "知らる", "しらる", "v4r"));
    // 放る read ほうる is a godan verb of its own, with rules; 或る isn't a verb
    assert!(!accepts_word(form.conditions, "", "放る", "ほうる", ""));
    assert!(!accepts_word(form.conditions, "", "或る", "ある", ""));
}

/// The port must return exactly what Yomitan's own transformer did (yomitan-samples.json).
/// (YomitanParityTest.kt)
#[test]
fn matches_yomitans_own_results() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/japanese/yomitan-samples.json"
    );
    let samples: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let t = transformer();
    for (word, results) in samples.as_object().unwrap() {
        let expected: Vec<(String, Vec<String>)> = results
            .as_array()
            .unwrap()
            .iter()
            .map(|result| {
                let trace = result[1]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| s.as_str().unwrap().to_string())
                    .collect();
                (result[0].as_str().unwrap().to_string(), trace)
            })
            .collect();
        let actual: Vec<(String, Vec<String>)> = t
            .transform(word)
            .into_iter()
            .map(|r| (r.text, r.trace.iter().map(|f| t.id(f.transform).to_string()).collect()))
            .collect();
        assert_eq!(expected, actual, "{word}");
    }
}
