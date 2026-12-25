use super::*;

#[test]
fn page_markup_comes_in_utf16_units() {
    // 𠮟 is two UTF-16 units and one char
    let text = "𠮟る日本語";
    let markup = page_markup(
        text,
        &json!({"rubies": [[0, 2, "しか"], [3, 6, "にほんご"]], "links": [[3, 6, "https://ja.wikipedia.org/"], ["bad"]], "anchor": "h2"}),
    );
    assert_eq!(
        vec![
            Ruby {
                start: 0,
                end: 1,
                reading: "しか".into()
            },
            Ruby {
                start: 2,
                end: 5,
                reading: "にほんご".into()
            }
        ],
        markup.rubies
    );
    assert_eq!(
        vec![PageLink {
            start: 2,
            end: 5,
            url: "https://ja.wikipedia.org/".into()
        }],
        markup.links
    );
    assert_eq!(Some("h2".to_string()), markup.anchor);
    assert_eq!(PageMarkup::default(), page_markup(text, &json!({})));
}

#[test]
fn segments_and_dictionaries_as_kotlin_reads_them() {
    let lines = vec![vec![
        Segment {
            text: "日本".into(),
            reading: Some("にほん".into()),
        },
        Segment {
            text: "の".into(),
            reading: None,
        },
    ]];
    assert_eq!(json!([[["日本", "にほん"], ["の", null]]]), segments_json(&lines));
    let info = DictionaryInfo {
        frequency_mode: Some("occurrence-based".into()),
        forms: Some(3),
        ..DictionaryInfo::new(4, "CC100", "1", 10, 20, 0)
    };
    assert_eq!(
        json!({"id": 4, "title": "CC100", "revision": "1", "terms": 10, "meta": 20, "kanji": 0, "frequencies": 0,
            "frequencyMode": "occurrence-based", "enabled": true, "images": 0, "forms": 3}),
        dictionary_info_json(&info)
    );
    assert_eq!(
        ["CC100".to_string()].into_iter().collect::<HashSet<_>>(),
        occurrence_based(&[info, DictionaryInfo::new(5, "JPDB", "1", 0, 1, 0)])
    );
    assert_eq!(Some(["a".to_string()].into_iter().collect()), string_set(&json!(["a", 1])));
    assert_eq!(None, string_set(&Value::Null));
}
