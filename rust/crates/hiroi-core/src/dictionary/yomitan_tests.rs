use super::*;

#[test]
fn parses_index_of_either_version() {
    assert_eq!(
        Index::new("Jitendex", "2026.11.01", 3),
        parse_index(r#"{"title":"Jitendex","revision":"2026.11.01","format":3}"#).unwrap()
    );
    assert_eq!(1, parse_index(r#"{"title":"Old","revision":"1","version":1}"#).unwrap().format);
    assert_eq!(
        Some("rank-based".to_string()),
        parse_index(r#"{"title":"JPDB","format":3,"frequencyMode":"rank-based"}"#)
            .unwrap()
            .frequency_mode
    );
    assert_eq!(
        None,
        parse_index(r#"{"title":"X","format":3,"frequencyMode":"other"}"#)
            .unwrap()
            .frequency_mode
    );
}

#[test]
fn parses_term_banks() {
    let v3 = parse_term_bank(
        r#"[["食べる","たべる",null,"v1",10,["to eat"],123,"P"],["猫","",null,"",0,["cat"],5,""]]"#,
        3,
    )
    .unwrap();
    assert_eq!("v1", v3[0].rules);
    assert_eq!("", v3[0].definition_tags);
    assert_eq!(123, v3[0].sequence);
    assert_eq!("猫", v3[1].reading); // empty reading means the expression is the reading

    let v1 = parse_term_bank(r#"[["犬","いぬ","n","",0,"dog","hound"]]"#, 1).unwrap();
    assert_eq!(vec!["dog", "hound"], glossary_items(&v1[0].glossary));
    // Glossaries are kept as written
    assert_eq!(
        r#"[ {"type":"text","text":"a\/b"} ]"#,
        parse_term_bank(r#"[["猫","ねこ","","",0,[ {"type":"text","text":"a\/b"} ],1,""]]"#, 3).unwrap()[0].glossary
    );
}

#[test]
fn parses_meta_kanji_and_tag_banks() {
    let meta = parse_term_meta_bank(
        r#"[["食べる","freq",300],["食べる","freq",{"reading":"たべる","frequency":{"value":5,"displayValue":"5㋕"}}],["猫","pitch","x"]]"#,
    )
    .unwrap();
    assert_eq!(
        vec![
            "[300]",
            r#"[{"reading":"たべる","frequency":{"value":5,"displayValue":"5㋕"}}]"#,
            "[\"x\"]"
        ],
        meta.iter().map(|m| m.data.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(Some(300), frequency(&meta[0], None).and_then(|f| f.value));
    let kanji = parse_kanji_bank(r#"[["日","ニチ ジツ","ひ か","jouyou",["day","sun"],{"strokes":"4"}]]"#, 3)
        .unwrap()
        .remove(0);
    assert_eq!(
        vec!["日", "ニチ ジツ", "ひ か", "jouyou"],
        vec![kanji.character.as_str(), &kanji.onyomi, &kanji.kunyomi, &kanji.tags]
    );
    assert_eq!(vec!["day", "sun"], kanji.meanings);
    assert_eq!(r#"{"strokes":"4"}"#, kanji.stats);
    assert_eq!("{}", parse_kanji_bank(r#"[["日","ニチ","ひ","",["day"]]]"#, 3).unwrap()[0].stats);
    assert_eq!(
        "{}",
        parse_kanji_bank(r#"[["日","ニチ","ひ","","day","sun"]]"#, 1).unwrap()[0].stats
    );
    assert_eq!(
        TagInfo::new("v1", "partOfSpeech", -3, "Ichidan verb", 0),
        parse_tag_bank(r#"[["v1","partOfSpeech",-3,"Ichidan verb",0]]"#).unwrap()[0]
    );
}

#[test]
fn flattens_structured_content() {
    let glossary = r#"[{"type":"structured-content","content":[
            {"tag":"ul","content":[{"tag":"li","content":"to eat"},{"tag":"li","content":["to live on",{"tag":"br"},"(e.g. rice)"]}]},
            {"tag":"div","content":[{"tag":"ruby","content":["食",{"tag":"rt","content":"た"}]},"べる"]},
            {"tag":"img","path":"x.png"}
        ]}, "plain", ["食べる", ["v1"]]]"#;
    assert_eq!(
        vec!["• to eat\n• to live on\n(e.g. rice)\n食べる", "plain", "→ 食べる"],
        glossary_items(glossary)
    );
}

#[test]
fn renders_jitendex_entries_like_yomitan() {
    // Shape of Jitendex's 教える, shortened
    let glossary = r#"[{"type":"structured-content","content":[
            {"tag":"ul","data":{"content":"sense-groups"},"content":[{"tag":"li","data":{"content":"sense-group"},"content":[
                {"tag":"span","data":{"class":"tag","content":"part-of-speech-info"},"content":"1-dan"},
                {"tag":"span","data":{"class":"tag","content":"part-of-speech-info"},"content":"transitive"},
                {"tag":"ol","content":[
                    {"tag":"li","style":{"listStyleType":"\"①\""},"data":{"content":"sense"},"content":[
                        {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"to teach"},{"tag":"li","content":"to instruct"}]},
                        {"tag":"div","data":{"content":"extra-info"},"content":{"tag":"span","content":[{"tag":"ruby","content":["教",{"tag":"rt","content":"おし"}]},"えてくれます。"]}}
                    ]},
                    {"tag":"li","style":{"listStyleType":"\"②\""},"data":{"content":"sense"},"content":[
                        {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"to tell"}]}
                    ]}
                ]}
            ]}]}
        ]}]"#;
    assert_eq!(
        vec!["• 1-dan transitive\n① to teach; to instruct\n教えてくれます。\n② to tell"],
        glossary_items(glossary)
    );
}

#[test]
fn tells_forms_of_other_words_from_definitions() {
    let forms = forms(r#"[["痛い", ["adverbial"]], "an adverb", ["痛い", ["continuative stem"]]]"#);
    assert_eq!(
        vec![FormOf::new("痛い", &["adverbial"]), FormOf::new("痛い", &["continuative stem"])],
        forms.forms
    );
    assert_eq!(Some(r#"["an adverb"]"#.to_string()), forms.rest);
    assert_eq!(None, super::forms(r#"[["日", ["transcription"]]]"#).rest);
    // Without forms, the glossary as it is
    let plain = r#"[{"type":"structured-content","content":["a \"[quoted]\"", ["b"]]}, "c [d]"]"#;
    assert_eq!(Some(plain.to_string()), super::forms(plain).rest);
    assert_eq!(Vec::<FormOf>::new(), super::forms(plain).forms);
}

#[test]
fn separates_a_label_from_the_glosses_after_it() {
    let glossary = r#"[{"type":"structured-content","content":[
            {"tag":"span","data":{"class":"tag","content":"misc-info"},"content":"slang"},
            {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"marijuana"},{"tag":"li","content":"cannabis"}]}
        ]}]"#;
    assert_eq!(vec!["slang marijuana; cannabis"], glossary_items(glossary));
}

#[test]
fn reads_frequencies_in_all_shapes() {
    fn freq_for(data: &str, reading: Option<&str>) -> Option<Frequency> {
        frequency(&TermMeta::new("食べる", "freq", format!("[{data}]")), reading)
    }
    let freq = |data: &str| freq_for(data, Some("たべる"));

    assert_eq!(Some(Frequency::new(Some(500), "500")), freq("500"));
    assert_eq!(Some(Frequency::new(Some(500), "500㋕")), freq("\"500㋕\""));
    assert_eq!(
        Some(Frequency::new(Some(7), "7 (rank)")),
        freq(r#"{"value":7,"displayValue":"7 (rank)"}"#)
    );
    assert_eq!(Some(Frequency::new(Some(42), "42")), freq(r#"{"reading":"たべる","frequency":42}"#));
    assert_eq!(None, freq(r#"{"reading":"くう","frequency":42}"#));
    // Any reading, for telling ranks from counts
    assert_eq!(
        Some(Frequency::new(Some(42), "42")),
        freq_for(r#"{"reading":"くう","frequency":42}"#, None)
    );
    // The first number in a text, as Yomitan reads it
    assert_eq!(Some(Frequency::new(Some(5000), "~5000")), freq("\"~5000\""));
    assert_eq!(Some(Frequency::new(None, "rare")), freq("\"rare\""));
    assert_eq!(
        Some(Frequency::new(Some(12), "12.5")),
        freq(r#"{"value":12.5,"displayValue":"12.5"}"#)
    );
}

#[test]
fn averages_frequencies_with_the_harmonic_mean() {
    assert_eq!(192, harmonic_mean(&[120, 480]));
    assert_eq!(7, harmonic_mean(&[7]));
}

#[test]
fn reads_pitch_for_the_matching_reading() {
    let meta = TermMeta::new(
        "昨日",
        "pitch",
        r#"[{"reading":"きのう","pitches":[{"position":2},{"position":0}]}]"#,
    );
    assert_eq!(Some("[2] [0]".to_string()), pitch(&meta, "きのう"));
    assert_eq!(None, pitch(&meta, "さくじつ"));
}
