use super::*;

fn characters() -> Vec<Option<BoxF>> {
    vec![
        Some(BoxF::new(10.5, 20.25, 30.125, 40.0)),
        None,
        Some(BoxF::new(1.0 / 3.0, 2.0 / 3.0, 1.0, 1.1)),
    ]
}

fn s(text: &str) -> Option<String> {
    Some(text.to_string())
}

fn parse(json: &str) -> Value {
    serde_json::from_str(json).unwrap()
}

#[test]
fn a_tree_comes_back_as_it_was() {
    let screen = RawScreen {
        windows: vec![
            RawWindow {
                window_type: RawWindow::TYPE_APPLICATION,
                active: true,
                title: s("Chrome"),
                package_name: s("com.android.chrome"),
                r#box: Box::new(0, 0, 1080, 2400),
                root: RawNode {
                    class_name: s("android.widget.FrameLayout"),
                    r#box: Box::new(0, 0, 1080, 2400),
                    children: vec![
                        RawNode {
                            class_name: s("android.widget.EditText"),
                            view_id: s("com.android.chrome:id/url_bar"),
                            text: s(""),
                            r#box: Box::new(0, 80, 1080, 200),
                            editable: true,
                            hint: true,
                            ..Default::default()
                        },
                        RawNode {
                            class_name: s("android.view.View"),
                            text: s("無防備に"),
                            description: s("説明"),
                            state: s("12:34"),
                            r#box: Box::new(1, 2, 3, 4),
                            clickable: true,
                            characters: Some(characters()),
                            selection: Some(1..=2),
                            extras: [(RawNode::CHROME_ROLE, "ruby"), (RawNode::CHROME_HINT, "むぼうび")]
                                .into_iter()
                                .map(|(k, v)| (k.to_string(), v.to_string()))
                                .collect(),
                            ..Default::default()
                        },
                        RawNode {
                            class_name: s("android.widget.EditText"),
                            text: s("寿司を食べ"),
                            r#box: Box::new(0, 2000, 1080, 2100),
                            editable: true,
                            cursor: Some(5),
                            ..Default::default()
                        },
                        RawNode {
                            class_name: s("android.widget.FrameLayout"),
                            visible: false,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            },
            RawWindow {
                window_type: RawWindow::TYPE_SYSTEM,
                active: false,
                title: None,
                package_name: None,
                r#box: Box::new(980, 1200, 1080, 1300),
                root: RawNode {
                    description: s("Hiroi 拾い"),
                    ..Default::default()
                },
            },
        ],
        accessibility_button_label: s("Hiroi 拾い"),
    };
    let json = tree_to_json(&screen).to_string();
    assert_eq!(screen, tree_from_json(&parse(&json)).unwrap());
    // What's as usual is left out
    assert!(!json.contains("\"visible\":true"));
    assert!(!json.contains("\"children\":[]"));
}

#[test]
fn blocks_and_where_theyre_from_come_back_as_they_were() {
    let blocks = vec![
        ScreenBlock {
            characters: Some(characters()),
            text_offset: 2,
            ..ScreenBlock::new("猫が", Box::new(0, 0, 100, 50))
        },
        ScreenBlock {
            ocr: true,
            ..ScreenBlock::new("写真の字", Box::new(0, 50, 100, 100))
        },
        ScreenBlock {
            ocr: true,
            edited: s("未来の話"),
            ..ScreenBlock::new("末来の話", Box::new(0, 50, 100, 100))
        },
        ScreenBlock {
            selection: Some(3..=3),
            ..ScreenBlock::new("吾輩は猫である", Box::new(0, 100, 100, 150))
        },
        ScreenBlock {
            cursor: Some(5),
            ..ScreenBlock::new("寿司を食べ", Box::new(0, 2000, 1080, 2100))
        },
        ScreenBlock {
            rubies: vec![Ruby::new(3, 5, "かんじ")],
            ..ScreenBlock::new("今日は漢字", Box::new(0, 100, 100, 150))
        },
        // Read from an area by hand, and corrected; a box marked as not text
        ScreenBlock {
            ocr: true,
            edited: s("時間が"),
            area: Some(Box::new(0, 190, 80, 420)),
            ..ScreenBlock::new("時鼎が", Box::new(10, 200, 60, 400))
        },
        ScreenBlock {
            removed: true,
            ..ScreenBlock::new("ロ", Box::new(300, 300, 320, 320))
        },
        ScreenBlock {
            description: true,
            ..ScreenBlock::new("写真の説明", Box::new(0, 500, 1080, 1500))
        },
    ];
    assert_eq!(blocks, blocks_from_json(&parse(&blocks_to_json(&blocks).to_string())).unwrap());
    let source = ScreenSource {
        title: s("吾輩は猫である"),
        url: s("https://example.com"),
        pictures: vec![Box::new(0, 0, 10, 10)],
        playback_time: s("1:02:03"),
    };
    let ignored = vec![Box::new(980, 1200, 1080, 1300)];
    assert_eq!(
        (source.clone(), ignored.clone()),
        source_from_json(&parse(&source_to_json(&source, &ignored).to_string())).unwrap()
    );
    assert_eq!(
        (ScreenSource::default(), Vec::<Box>::new()),
        source_from_json(&parse(&source_to_json(&ScreenSource::default(), &[]).to_string())).unwrap()
    );
}

#[test]
fn reads_blocks_as_the_first_saved_screens_wrote_them() {
    // Characters as doubles, a null among them
    let json = r#"[{"text":"猫","bounds":[0,0,10,10],"characters":[[10.5,20.25,30.125,40.0],null],"textOffset":0,"ocr":false}]"#;
    assert_eq!(
        vec![ScreenBlock {
            characters: Some(vec![Some(BoxF::new(10.5, 20.25, 30.125, 40.0)), None]),
            ..ScreenBlock::new("猫", Box::new(0, 0, 10, 10))
        }],
        blocks_from_json(&parse(json)).unwrap()
    );
}

fn boxes(n: usize) -> Vec<Option<BoxF>> {
    (0..n).map(|i| Some(BoxF::new(i as f32, 0.0, i as f32 + 1.0, 1.0))).collect()
}

#[test]
fn positions_outside_the_bmp_are_written_as_kotlins_utf16_indices() {
    // Source text " 𠮟る😀だ": text after one space; Kotlin's indices ' ' 0, 𠮟 1-2, る 3, 😀 4-5, だ 6
    let c = boxes(5);
    let block = ScreenBlock {
        characters: Some(c.clone()),
        text_offset: 1,
        selection: Some(2..=3),
        cursor: Some(5),
        rubies: vec![Ruby::new(1, 2, "しか")],
        links: vec![PageLink::new(3, 5, "https://example.com")],
        ..ScreenBlock::new("𠮟る😀だ", Box::new(0, 0, 100, 50))
    };
    let json = blocks_to_json(std::slice::from_ref(&block));
    let o = &json[0];
    assert_eq!(1, o["textOffset"]);
    assert_eq!(parse("[3,6]"), o["selection"]);
    assert_eq!(7, o["cursor"]);
    assert_eq!(parse(r#"[[1,3,"しか"]]"#), o["rubies"]);
    assert_eq!(parse(r#"[[4,7,"https://example.com"]]"#), o["links"]);
    // A box per UTF-16 unit, a pair's twice
    let per_unit = [&c[0], &c[1], &c[1], &c[2], &c[3], &c[3], &c[4]].map(|b| b.as_ref().unwrap().left as i64);
    let written: Vec<i64> = o["characters"].as_array().unwrap().iter().map(|b| b[0].as_f64().unwrap() as i64).collect();
    assert_eq!(per_unit.to_vec(), written);
    assert_eq!(vec![block], blocks_from_json(&parse(&json.to_string())).unwrap());

    // A view's text: 😀 0-1, 𠮟 2-3, る 4
    let node = RawNode {
        text: s("😀𠮟る"),
        characters: Some(boxes(3)),
        selection: Some(1..=2),
        cursor: Some(3),
        ..Default::default()
    };
    let screen = RawScreen {
        windows: vec![RawWindow {
            window_type: RawWindow::TYPE_APPLICATION,
            active: true,
            title: None,
            package_name: None,
            r#box: Box::new(0, 0, 10, 10),
            root: node,
        }],
        accessibility_button_label: None,
    };
    let json = tree_to_json(&screen);
    let root = &json["windows"][0]["root"];
    assert_eq!(parse("[2,5]"), root["selection"]);
    assert_eq!(5, root["cursor"]);
    assert_eq!(5, root["characters"].as_array().unwrap().len());
    assert_eq!(screen, tree_from_json(&parse(&json.to_string())).unwrap());
}

#[test]
fn reads_utf16_indices_as_kotlin_wrote_them() {
    // As the app writes 𠮟る's block with る selected and the cursor after it
    let json = r#"[{"text":"𠮟る","bounds":[0,0,10,10],"characters":[[0,0,1,1],[0,0,1,1],[1,0,2,1]],"textOffset":0,"ocr":false,"selection":[2,3],"cursor":3,"rubies":[[0,2,"しか"]]}]"#;
    assert_eq!(
        vec![ScreenBlock {
            characters: Some(vec![Some(BoxF::new(0.0, 0.0, 1.0, 1.0)), Some(BoxF::new(1.0, 0.0, 2.0, 1.0))]),
            selection: Some(1..=1),
            cursor: Some(2),
            rubies: vec![Ruby::new(0, 1, "しか")],
            ..ScreenBlock::new("𠮟る", Box::new(0, 0, 10, 10))
        }],
        blocks_from_json(&parse(json)).unwrap()
    );
}
