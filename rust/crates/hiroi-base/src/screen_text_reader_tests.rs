//! ScreenTextReaderTest.kt

use super::screen_text_reader::*;
use super::*;

const SCREEN: Box = Box::new(0, 0, 1080, 2400);

fn s(text: &str) -> Option<String> {
    Some(text.to_string())
}

fn extras(pairs: &[(&str, &str)]) -> IndexMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn app_with(views: Vec<RawNode>, title: Option<&str>, active: bool) -> RawWindow {
    RawWindow {
        window_type: RawWindow::TYPE_APPLICATION,
        active,
        title: title.map(str::to_string),
        package_name: s("com.example"),
        r#box: SCREEN,
        root: RawNode {
            class_name: s("android.widget.FrameLayout"),
            r#box: SCREEN,
            children: views,
            ..Default::default()
        },
    }
}

fn app(views: Vec<RawNode>) -> RawWindow {
    app_with(views, None, true)
}

fn text_with(text: &str, b: Box, characters: Option<Vec<Option<BoxF>>>, clickable: bool) -> RawNode {
    RawNode {
        class_name: s("android.widget.TextView"),
        text: s(text),
        r#box: b,
        characters,
        clickable,
        ..Default::default()
    }
}

fn text(text: &str, b: Box) -> RawNode {
    text_with(text, b, None, false)
}

/// A vertical column of `text` from `top` down, a character `size` square each
fn column(text: &str, left: i32, top: i32) -> RawNode {
    let size = 40;
    let n = text.chars().count() as i32;
    let characters = (0..n)
        .map(|i| {
            Some(BoxF::new(
                left as f32,
                (top + i * size) as f32,
                (left + size) as f32,
                (top + (i + 1) * size) as f32,
            ))
        })
        .collect();
    RawNode {
        class_name: s("android.view.View"),
        text: s(text),
        r#box: Box::new(left, top, left + size, top + n * size),
        characters: Some(characters),
        ..Default::default()
    }
}

fn page(views: Vec<RawNode>) -> RawNode {
    RawNode {
        class_name: s(ScreenSourceCollector::WEB_VIEW),
        r#box: SCREEN,
        children: views,
        ..Default::default()
    }
}

fn view(children: Vec<RawNode>) -> RawNode {
    RawNode {
        class_name: s("android.view.View"),
        children,
        ..Default::default()
    }
}

fn read_with(windows: Vec<RawWindow>, label: Option<&str>) -> ScreenText {
    screen_text_reader::read(&RawScreen {
        windows,
        accessibility_button_label: label.map(str::to_string),
    })
}

fn read(windows: Vec<RawWindow>) -> ScreenText {
    read_with(windows, None)
}

fn texts(blocks: &[ScreenBlock]) -> Vec<&str> {
    blocks.iter().map(|b| b.text.as_str()).collect()
}

fn chars(block: &ScreenBlock) -> &Vec<Option<BoxF>> {
    block.characters.as_ref().unwrap()
}

fn single(blocks: &[ScreenBlock]) -> &ScreenBlock {
    assert_eq!(1, blocks.len(), "{:?}", texts(blocks));
    &blocks[0]
}

#[test]
fn joins_the_lines_of_a_speech_bubble_that_read_on() {
    // mokuro's bubble: a text-less element with a column per line, the next one to its left
    let bubble = RawNode {
        r#box: Box::new(150, 100, 240, 260),
        ..view(vec![column("無防備に", 200, 100), column("近づいて", 150, 100)])
    };
    let blocks = read(vec![app(vec![page(vec![bubble])])]).blocks;
    assert_eq!(vec!["無防備に近づいて"], texts(&blocks));
    assert_eq!(Box::new(150, 100, 240, 260), single(&blocks).bounds);
    assert_eq!(8, chars(single(&blocks)).len());
    assert_eq!(Some(BoxF::new(150.0, 100.0, 190.0, 140.0)), chars(single(&blocks))[4]);
}

#[test]
fn joins_the_lines_of_a_bubble_that_mokuros_reader_placed_where_they_were() {
    // reader.mokuro.app puts each line (an inline-block) where mokuro found it in the picture,
    // and the picture's columns can be further apart: お and 来てるな, as Chrome had them
    let line = |text: &str, b: Box, characters: Vec<BoxF>| RawNode {
        class_name: s("android.widget.TextView"),
        text: s(text),
        r#box: b,
        characters: Some(characters.into_iter().map(Some).collect()),
        extras: extras(&[(RawNode::CHROME_DISPLAY, "inline-block")]),
        ..Default::default()
    };
    let lines = vec![
        line("お", Box::new(897, 1368, 926, 1396), vec![BoxF::new(897.0, 1368.0, 926.0, 1396.0)]),
        line(
            "来てるな",
            Box::new(842, 1354, 874, 1462),
            vec![
                BoxF::new(837.0, 1354.0, 879.0, 1383.0),
                BoxF::new(837.0, 1378.0, 879.0, 1410.0),
                BoxF::new(837.0, 1407.0, 879.0, 1436.0),
                BoxF::new(837.0, 1433.0, 879.0, 1462.0),
            ],
        ),
        line(
            "ノラボス",
            Box::new(816, 1354, 845, 1465),
            vec![
                BoxF::new(808.0, 1354.0, 850.0, 1386.0),
                BoxF::new(808.0, 1381.0, 850.0, 1412.0),
                BoxF::new(808.0, 1410.0, 850.0, 1438.0),
                BoxF::new(808.0, 1436.0, 850.0, 1465.0),
            ],
        ),
    ];
    let bubble = |lines: Vec<RawNode>| RawNode {
        r#box: Box::new(834, 1354, 929, 1462),
        extras: extras(&[(RawNode::CHROME_ROLE, "paragraph")]),
        ..view(lines)
    };
    assert_eq!(
        vec!["お来てるなノラボス"],
        texts(&read(vec![app(vec![page(vec![bubble(lines.clone())])])]).blocks)
    );
    // Lines of an element the page lays out itself as far apart stay apart
    let flowing: Vec<RawNode> = lines
        .into_iter()
        .map(|l| RawNode {
            extras: IndexMap::new(),
            ..l
        })
        .collect();
    assert_eq!(
        vec!["お", "来てるな", "ノラボス"],
        texts(&read(vec![app(vec![page(vec![bubble(flowing)])])]).blocks)
    );
}

/// A horizontal row of `text` from `left` on, a character `size` square each
fn row_full(text: &str, left: i32, top: i32, size: i32, class_name: &str) -> RawNode {
    let n = text.chars().count() as i32;
    let characters = (0..n)
        .map(|i| {
            Some(BoxF::new(
                (left + i * size) as f32,
                top as f32,
                (left + (i + 1) * size) as f32,
                (top + size) as f32,
            ))
        })
        .collect();
    RawNode {
        class_name: s(class_name),
        text: s(text),
        r#box: Box::new(left, top, left + n * size, top + size),
        characters: Some(characters),
        ..Default::default()
    }
}

fn row(text: &str, left: i32, top: i32) -> RawNode {
    row_full(text, left, top, 70, "android.widget.TextView")
}

fn row_sized(text: &str, left: i32, top: i32, size: i32) -> RawNode {
    row_full(text, left, top, size, "android.widget.TextView")
}

/// A <ruby>'s base text, as Chrome reports it: its box reaches up over the reading, which isn't in its text
fn ruby(text: &str, left: i32, top: i32) -> RawNode {
    let r = row_full(text, left, top, 70, "android.view.View");
    RawNode {
        r#box: Box { top: top - 30, ..r.r#box },
        ..r
    }
}

fn link(pieces: Vec<RawNode>) -> RawNode {
    RawNode {
        class_name: s("android.view.View"),
        description: Some(pieces.iter().map(|p| p.text.clone().unwrap()).collect()),
        r#box: pieces.iter().map(|p| p.r#box).reduce(|a, b| a.union(&b)).unwrap(),
        clickable: true,
        children: pieces,
        ..Default::default()
    }
}

#[test]
fn joins_a_paragraph_cut_into_pieces_around_its_ruby_and_links() {
    // <p>今日は<ruby>漢字<rt>かんじ</rt></ruby>を<ruby>読<rt>よ</rt></ruby>みます。</p>
    let plain = view(vec![
        row("今日は", 0, 100),
        ruby("漢字", 210, 100),
        row("を", 350, 100),
        ruby("読", 420, 100),
        row("みます。", 490, 100),
    ]);
    assert_eq!(
        vec!["今日は漢字を読みます。"],
        texts(&read(vec![app(vec![page(vec![plain])])]).blocks)
    );
    // <p>A:<ruby>漢字</ruby>を<a>読む</a>練習。</p>: the link's description doesn't come twice
    let with_link = view(vec![
        row("A:", 0, 100),
        ruby("漢字", 140, 100),
        row("を", 280, 100),
        link(vec![row("読む", 350, 100)]),
        row("練習。", 490, 100),
    ]);
    let blocks = read(vec![app(vec![page(vec![with_link])])]).blocks;
    assert_eq!(vec!["A:漢字を読む練習。"], texts(&blocks));
    assert_eq!(Some(BoxF::new(350.0, 100.0, 420.0, 170.0)), chars(single(&blocks))[5]);
    // A paragraph that's all one link: <p><a><ruby>東京</ruby>の<ruby>天気</ruby></a></p>
    let all_link = view(vec![link(vec![ruby("東京", 0, 100), row("の", 140, 100), ruby("天気", 210, 100)])]);
    assert_eq!(vec!["東京の天気"], texts(&read(vec![app(vec![page(vec![all_link])])]).blocks));
    // Outside a web page, a link is its own: its description, and its text
    let native = RawNode {
        class_name: s("android.view.ViewGroup"),
        ..view(vec![row("今日は", 0, 100), link(vec![row("読む", 210, 100)])])
    };
    assert_eq!(vec!["今日は", "読む", "読む"], texts(&read(vec![app(vec![native])]).blocks));
}

#[test]
fn reads_what_shows_of_an_element_off_screen() {
    // The mobile Wikipedia: the article in an element a screen high at the top of the page,
    // which Chrome says is off screen once the page is scrolled down
    let wrapper = RawNode {
        r#box: Box::new(0, 0, 1080, 0),
        visible: false,
        text: s("見えない"),
        ..view(vec![row("富士山は", 0, 300)])
    };
    assert_eq!(vec!["富士山は"], texts(&read(vec![app(vec![page(vec![wrapper])])]).blocks));
}

#[test]
fn joins_a_paragraph_with_footnote_marks_in_it() {
    // Wikipedia's 雄猫[28]。本編の: the [28] a link in a <sup>, its [, 28 and ] in a <span>
    let inline = |children: Vec<RawNode>, clickable: bool| RawNode {
        r#box: children.iter().map(|c| c.r#box).reduce(|a, b| a.union(&b)).unwrap(),
        clickable,
        extras: extras(&[(RawNode::CHROME_DISPLAY, "inline")]),
        ..view(children)
    };
    let mark = inline(
        vec![inline(
            vec![inline(
                vec![
                    row_sized("[", 420, 100, 20),
                    row_sized("28", 440, 100, 20),
                    row_sized("]", 480, 100, 20),
                ],
                false,
            )],
            true,
        )],
        false,
    );
    // Running on past the bottom of the screen: a link and a line that Chrome says are off it
    let off_screen = vec![
        RawNode {
            class_name: s("android.view.View"),
            r#box: Box::new(0, 2425, 200, 2400),
            visible: false,
            clickable: true,
            extras: extras(&[(RawNode::CHROME_DISPLAY, "inline")]),
            ..Default::default()
        },
        RawNode {
            class_name: s("android.widget.TextView"),
            text: s("を見ながら"),
            r#box: Box::new(200, 2425, 500, 2400),
            visible: false,
            ..Default::default()
        },
    ];
    let mut children = vec![row("雄猫", 280, 100), mark, row("。本編の", 500, 100)];
    children.extend(off_screen);
    let paragraph = view(children);
    assert_eq!(
        vec!["雄猫[28]。本編の"],
        texts(&read(vec![app(vec![page(vec![paragraph])])]).blocks)
    );
}

#[test]
fn leaves_out_the_name_of_an_images_file() {
    // Wikipedia's photo without alt text, which Chrome names after its file, and its caption
    let file = "960px-Fuji_Plain.jpg?utm_source=ja.wikipedia";
    let image = RawNode {
        class_name: s("android.widget.Image"),
        text: s(file),
        r#box: Box::new(120, 320, 963, 409),
        extras: extras(&[
            (RawNode::CHROME_ROLE, "image"),
            (
                RawNode::CHROME_URL,
                &format!("https://thumb.wikimedia.org/wikipedia/commons/thumb/8/8a/Fuji_Plain.jpg/{file}.org"),
            ),
        ]),
        ..Default::default()
    };
    let link = RawNode {
        class_name: s("android.view.View"),
        description: s(file),
        r#box: image.r#box,
        clickable: true,
        children: vec![image],
        ..Default::default()
    };
    let figure = RawNode {
        r#box: Box::new(120, 320, 963, 474),
        ..view(vec![link, row_sized("5月の富士平野と富士山", 120, 422, 40)])
    };
    assert_eq!(
        vec!["5月の富士平野と富士山"],
        texts(&read(vec![app(vec![page(vec![figure])])]).blocks)
    );
}

#[test]
fn joins_a_paragraph_that_wraps_after_a_ruby() {
    // Game Gengo's card, centred: …という<ruby>事</ruby> ends the row, か? is the next one, under its middle
    let centred = view(vec![row("という", 400, 100), ruby("事", 610, 100), row("か?", 320, 190)]);
    assert_eq!(vec!["という事か?"], texts(&read(vec![app(vec![page(vec![centred])])]).blocks));
    // Left-aligned: the next row starts at the left edge
    let left = view(vec![row("貝の", 0, 100), ruby("化", 140, 100), row("石です。", 0, 190)]);
    assert_eq!(vec!["貝の化石です。"], texts(&read(vec![app(vec![page(vec![left])])]).blocks));
    // A paragraph a line apart, under its middle, stays apart
    let apart = view(vec![row("という", 400, 100), ruby("事", 610, 100), row("か?", 320, 260)]);
    assert_eq!(vec!["という", "事", "か?"], texts(&read(vec![app(vec![page(vec![apart])])]).blocks));
}

/// Chrome's <br>: no wider than the cursor, so it says it's off screen
fn line_break(left: i32, top: i32) -> RawNode {
    RawNode {
        class_name: s("android.view.View"),
        text: s("\n"),
        r#box: Box::new(left, top, left, top + 70),
        visible: false,
        extras: extras(&[(RawNode::CHROME_ROLE, "lineBreak")]),
        ..Default::default()
    }
}

fn role(node: RawNode, role: &str) -> RawNode {
    let mut node = node;
    node.extras.insert(RawNode::CHROME_ROLE.to_string(), role.to_string());
    node
}

fn block(children: Vec<RawNode>) -> RawNode {
    RawNode {
        r#box: children.iter().map(|c| c.r#box).reduce(|a, b| a.union(&b)).unwrap(),
        extras: extras(&[(RawNode::CHROME_DISPLAY, "block")]),
        ..view(children)
    }
}

#[test]
fn joins_a_paragraph_with_line_breaks_in_it() {
    // Game Gengo's sentence: …<ruby>出現</ruby>し、<br><ruby>暴</ruby>れ…, the <br> in a corner of the element
    let sentence = view(vec![
        role(ruby("出現", 0, 100), "ruby"),
        row("し、", 140, 100),
        line_break(800, 400),
        role(ruby("暴", 0, 190), "ruby"),
        row("れた。", 70, 190),
    ]);
    let blocks = read(vec![app(vec![page(vec![sentence])])]).blocks;
    let b = single(&blocks);
    assert_eq!("出現し、\n暴れた。", b.text);
    assert_eq!(Box::new(0, 70, 280, 260), b.bounds);
    assert_eq!(None, chars(b)[4]);
    assert_eq!(Some(BoxF::new(0.0, 190.0, 70.0, 260.0)), chars(b)[5]);
    // Alone, it's nothing
    assert_eq!(
        vec!["見出し"],
        texts(&read(vec![app(vec![page(vec![view(vec![row("見出し", 0, 100), line_break(210, 100)])])])]).blocks)
    );
}

#[test]
fn joins_the_text_between_the_blocks_of_an_element() {
    // Kaishi's Anki card: <div><ruby>聞</ruby>こえる<br><div>キコエル</div><div>can hear</div><div>…</div></div>
    let card = block(vec![
        role(ruby("聞", 300, 100), "ruby"),
        role(row("こえる", 370, 100), "staticText"),
        line_break(580, 100),
        block(vec![row("キコエル", 300, 200)]),
        RawNode {
            class_name: s("android.view.View"),
            text: s("can hear"),
            r#box: Box::new(0, 300, 1080, 370),
            extras: extras(&[(RawNode::CHROME_DISPLAY, "block")]),
            ..Default::default()
        },
        block(vec![role(ruby("隣", 0, 450), "ruby"), row("の", 70, 450)]),
    ]);
    assert_eq!(
        vec!["聞こえる", "キコエル", "隣の"],
        texts(&boxes(&read(vec![app(vec![page(vec![card])])]).blocks))
    );
    // A table's row with an empty cell: its cells stay apart, as Chrome gives them no display either
    let cells = vec![
        role(row("強い雨", 0, 100), "cell"),
        role(row("どしゃ降り", 210, 100), "cell"),
        RawNode {
            class_name: s("android.view.View"),
            text: s(""),
            r#box: Box::new(560, 100, 700, 170),
            ..Default::default()
        },
    ];
    assert_eq!(
        vec!["強い雨", "どしゃ降り"],
        texts(&read(vec![app(vec![page(vec![view(cells)])])]).blocks)
    );
}

#[test]
fn keeps_whats_selected_in_the_app() {
    let selected = RawNode {
        selection: Some(3..=3),
        ..text("吾輩は猫である", Box::new(0, 100, 700, 170))
    };
    let blocks = read(vec![app(vec![selected, text("名前はまだ無い", Box::new(0, 200, 700, 270))])]).blocks;
    assert_eq!(
        vec![Some(3..=3), None],
        blocks.iter().map(|b| b.selection.clone()).collect::<Vec<_>>()
    );
    // Not past its text, nor in a description
    assert_eq!(
        None,
        single(
            &read(vec![app(vec![RawNode {
                selection: Some(0..=4),
                ..text("猫", Box::new(0, 100, 70, 170))
            }])])
            .blocks
        )
        .selection
    );
    let button = RawNode {
        class_name: s("android.widget.Button"),
        description: s("検索"),
        r#box: Box::new(0, 0, 100, 50),
        selection: Some(0..=1),
        ..Default::default()
    };
    assert_eq!(None, single(&read(vec![app(vec![button])]).blocks).selection);
    // In a line of a speech bubble, where it is in the bubble's text
    let bubble = RawNode {
        r#box: Box::new(150, 100, 240, 260),
        ..view(vec![
            column("無防備に", 200, 100),
            RawNode {
                selection: Some(0..=1),
                ..column("近づいて", 150, 100)
            },
        ])
    };
    assert_eq!(Some(4..=5), single(&read(vec![app(vec![page(vec![bubble])])]).blocks).selection);
    // Trimmed, a box's text starts later in its source text; the selection stays where it was in that
    let b = boxes(&[ScreenBlock {
        selection: Some(2..=2),
        ..ScreenBlock::new("  猫が  ", Box::new(0, 0, 100, 50))
    }]);
    assert_eq!(Some(2..=2), single(&b).selection);
}

#[test]
fn keeps_where_the_cursor_is_in_the_field_typed_in() {
    let field = RawNode {
        class_name: s("android.widget.EditText"),
        text: s("寿司を食べたい"),
        r#box: Box::new(0, 2000, 1080, 2100),
        editable: true,
        cursor: Some(7),
        ..Default::default()
    };
    let blocks = read(vec![app(vec![field.clone(), text("名前はまだ無い", Box::new(0, 200, 700, 270))])]).blocks;
    assert_eq!(vec![Some(7), None], blocks.iter().map(|b| b.cursor).collect::<Vec<_>>());
    // Not past its text
    assert_eq!(
        None,
        single(&read(vec![app(vec![RawNode { cursor: Some(9), ..field }])]).blocks).cursor
    );
    // Trimmed, it stays where it was in the source text, as the selection
    assert_eq!(
        Some(3),
        single(&boxes(&[ScreenBlock {
            cursor: Some(3),
            ..ScreenBlock::new(" 猫が", Box::new(0, 0, 100, 50))
        }]))
        .cursor
    );
    // A link's description and the text in it: the one with the characters, and the selection either had
    let characters = vec![
        Some(BoxF::new(0.0, 200.0, 10.0, 210.0)),
        Some(BoxF::new(10.0, 200.0, 20.0, 210.0)),
        Some(BoxF::new(20.0, 200.0, 30.0, 210.0)),
    ];
    let links = boxes(&[
        ScreenBlock {
            selection: Some(1..=2),
            ..ScreenBlock::new("リンク", Box::new(0, 200, 100, 250))
        },
        ScreenBlock {
            characters: Some(characters.clone()),
            ..ScreenBlock::new("リンク", Box::new(0, 200, 100, 250))
        },
    ]);
    assert_eq!(vec![Some(1..=2)], links.iter().map(|b| b.selection.clone()).collect::<Vec<_>>());
    assert_eq!(Some(characters), single(&links).characters);
}

#[test]
fn keeps_the_furigana_a_web_page_wrote_over_its_text() {
    // Chrome's <p>: the <ruby>'s base text, its reading as its hint
    let ruby = |text: &str, reading: &str, top: i32| RawNode {
        extras: extras(&[(RawNode::CHROME_ROLE, "ruby"), (RawNode::CHROME_HINT, reading)]),
        ..column(text, 200, top)
    };
    let paragraph = RawNode {
        r#box: Box::new(200, 100, 240, 300),
        ..view(vec![ruby("縦書", "たてが", 100), column("きの", 200, 180), ruby("文", "ぶん", 260)])
    };
    let blocks = read(vec![app(vec![page(vec![paragraph])])]).blocks;
    let b = single(&blocks);
    assert_eq!("縦書きの文", b.text);
    assert_eq!(vec![Ruby::new(0, 2, "たてが"), Ruby::new(4, 5, "ぶん")], b.rubies);
    // Not a ruby's: a field's hint
    let field = RawNode {
        extras: extras(&[(RawNode::CHROME_ROLE, "textField"), (RawNode::CHROME_HINT, "名前")]),
        ..text("入力", Box::new(0, 0, 100, 50))
    };
    assert_eq!(Vec::<Ruby>::new(), single(&read(vec![app(vec![page(vec![field])])]).blocks).rubies);
}

#[test]
fn joins_pieces_whose_characters_chrome_hadnt_loaded() {
    // A Jitendex example: もっと<ruby>果</ruby><ruby>物</ruby>を食べるべきです。, Chrome too slow with two pieces' positions
    let unknown = |text: &str, left: i32, top: i32| RawNode {
        characters: None,
        ..row(text, left, top)
    };
    let sentence = view(vec![
        unknown("もっと", 0, 100),
        ruby("果", 210, 100),
        ruby("物", 280, 100),
        row("を", 350, 100),
        unknown("食べるべきです。", 420, 100),
    ]);
    let blocks = read(vec![app(vec![page(vec![sentence])])]).blocks;
    let b = single(&blocks);
    assert_eq!("もっと果物を食べるべきです。", b.text);
    assert_eq!(Some(BoxF::new(70.0, 100.0, 140.0, 170.0)), chars(b)[1]);
    assert_eq!(Some(BoxF::new(280.0, 100.0, 350.0, 170.0)), chars(b)[4]);
    assert_eq!(Some(BoxF::new(490.0, 100.0, 560.0, 170.0)), chars(b)[7]);
    // One that wraps onto the next line: where it breaks is unknown
    let wrapped = view(vec![
        ruby("決心", 560, 100),
        RawNode {
            r#box: Box::new(0, 100, 720, 240),
            ..unknown("をした。", 0, 100)
        },
    ]);
    let joined = read(vec![app(vec![page(vec![wrapped])])]).blocks;
    let j = single(&joined);
    assert_eq!("決心をした。", j.text);
    assert_eq!(vec![None, None, None, None], chars(j)[2..].to_vec());
}

#[test]
fn estimates_where_a_lines_characters_are_from_its_box() {
    // Half a share for a Latin letter, a quarter for a space
    let row = estimated(&ScreenBlock::new("あa b", Box::new(0, 0, 225, 50)), 50.0);
    assert_eq!(
        Some(vec![
            Some(BoxF::new(0.0, 0.0, 100.0, 50.0)),
            Some(BoxF::new(100.0, 0.0, 150.0, 50.0)),
            Some(BoxF::new(150.0, 0.0, 175.0, 50.0)),
            Some(BoxF::new(175.0, 0.0, 225.0, 50.0)),
        ]),
        row.characters
    );
    // A column
    assert_eq!(
        Some(BoxF::new(0.0, 50.0, 50.0, 100.0)),
        chars(&estimated(&ScreenBlock::new("縦書き", Box::new(0, 0, 50, 150)), 50.0))[1]
    );
}

#[test]
fn keeps_lines_apart_that_dont_read_on() {
    // A paragraph further away than three quarters of a character
    let apart = RawNode {
        r#box: Box::new(0, 100, 240, 260),
        ..view(vec![column("無防備に", 200, 100), column("近づいて", 0, 100)])
    };
    assert_eq!(
        vec!["無防備に", "近づいて"],
        texts(&read(vec![app(vec![page(vec![apart])])]).blocks)
    );
    // Japanese lines without their characters' positions
    let unknown = view(vec![
        text("無防備に", Box::new(200, 100, 240, 260)),
        text("近づいて", Box::new(160, 100, 200, 260)),
    ]);
    assert_eq!(
        vec!["無防備に", "近づいて"],
        texts(&read(vec![app(vec![page(vec![unknown])])]).blocks)
    );
    // Outside a web page, and with a link among the lines
    let native = RawNode {
        class_name: s("android.view.ViewGroup"),
        ..view(vec![column("無防備に", 200, 100), column("近づいて", 150, 100)])
    };
    assert_eq!(2, read(vec![app(vec![native])]).blocks.len());
    let link = view(vec![
        column("無防備に", 200, 100),
        RawNode {
            clickable: true,
            ..column("近づいて", 150, 100)
        },
    ]);
    assert_eq!(2, read(vec![app(vec![page(vec![link])])]).blocks.len());
}

fn system_window(package: Option<&str>, b: Box, root: RawNode) -> RawWindow {
    RawWindow {
        window_type: RawWindow::TYPE_SYSTEM,
        active: false,
        title: None,
        package_name: package.map(str::to_string),
        r#box: b,
        root,
    }
}

#[test]
fn leaves_out_androids_accessibility_button() {
    let button = system_window(
        Some("com.android.systemui"),
        Box::new(980, 1200, 1080, 1300),
        RawNode {
            r#box: Box::new(980, 1200, 1080, 1300),
            children: vec![
                RawNode {
                    class_name: s("android.widget.Button"),
                    description: s("Hiroi 拾い"),
                    ..Default::default()
                },
                RawNode {
                    description: s("拡大"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let status_bar = system_window(
        Some("com.android.systemui"),
        Box::new(0, 0, 1080, 80),
        text("通知", Box::new(0, 0, 100, 80)),
    );
    let screen = read_with(
        vec![
            button.clone(),
            status_bar.clone(),
            app(vec![text("日本語", Box::new(0, 100, 300, 160))]),
        ],
        Some("Hiroi 拾い"),
    );
    assert_eq!(vec!["通知", "日本語"], texts(&screen.blocks));
    // The status bar is left out of OCR, its text is still read
    assert_eq!(vec![Box::new(980, 1200, 1080, 1300), Box::new(0, 0, 1080, 80)], screen.ignored);
    // Without Hiroi's label to go by, it's a window of the system's, whose descriptions don't count
    let unlabelled = read(vec![button, status_bar, app(vec![text("日本語", Box::new(0, 100, 300, 160))])]);
    assert_eq!(vec!["通知", "日本語"], texts(&unlabelled.blocks));
    assert_eq!(vec![Box::new(0, 0, 1080, 80)], unlabelled.ignored);
}

#[test]
fn leaves_out_text_that_a_window_above_covers() {
    let dialog = RawWindow {
        window_type: RawWindow::TYPE_APPLICATION,
        active: true,
        title: None,
        package_name: s("com.example"),
        r#box: Box::new(100, 800, 980, 1400),
        root: text("保存しますか", Box::new(150, 850, 900, 950)),
    };
    let status_bar = system_window(
        Some("com.android.systemui"),
        Box::new(0, 0, 1080, 80),
        text("通知", Box::new(0, 0, 100, 80)),
    );
    let magnifier = RawWindow {
        window_type: RawWindow::TYPE_MAGNIFICATION_OVERLAY,
        active: false,
        title: None,
        package_name: s("com.android.systemui"),
        r#box: SCREEN,
        root: RawNode {
            r#box: SCREEN,
            ..Default::default()
        },
    };
    let behind = app_with(
        vec![
            text("下の本文", Box::new(150, 900, 900, 1000)),
            // Scrolled under the status bar: only its lower part shows
            text("見出し", Box::new(0, 40, 600, 140)),
            // Its lower half under the dialog: its characters there can't be tapped
            text_with(
                "横の本文",
                Box::new(100, 700, 260, 860),
                Some(vec![
                    Some(BoxF::new(100.0, 700.0, 180.0, 780.0)),
                    Some(BoxF::new(180.0, 700.0, 260.0, 780.0)),
                    Some(BoxF::new(100.0, 780.0, 180.0, 860.0)),
                    Some(BoxF::new(180.0, 780.0, 260.0, 860.0)),
                ]),
                false,
            ),
            text("外の本文", Box::new(0, 1500, 600, 1600)),
        ],
        None,
        false,
    );
    let blocks = read(vec![magnifier, status_bar.clone(), dialog, behind.clone()]).blocks;
    assert_eq!(vec!["通知", "保存しますか", "見出し", "横の本文", "外の本文"], texts(&blocks));
    assert_eq!(Box::new(0, 80, 600, 140), blocks[2].bounds);
    assert_eq!(
        vec![true, true, false, false],
        chars(&blocks[3]).iter().map(Option::is_some).collect::<Vec<_>>()
    );
    // A window below covers nothing
    assert_eq!(
        Box::new(0, 40, 600, 140),
        read(vec![behind, status_bar])
            .blocks
            .iter()
            .find(|b| b.text == "見出し")
            .unwrap()
            .bounds
    );
}

#[test]
fn a_box_is_cut_down_where_its_covered_from_side_to_side() {
    let b = Box::new(100, 100, 300, 300);
    assert_eq!(None, uncovered(&b, &[Box::new(0, 0, 400, 400)]));
    assert_eq!(Some(Box::new(100, 150, 300, 300)), uncovered(&b, &[Box::new(0, 0, 400, 150)]));
    assert_eq!(Some(Box::new(100, 100, 300, 250)), uncovered(&b, &[Box::new(0, 250, 400, 400)]));
    assert_eq!(Some(Box::new(150, 100, 300, 300)), uncovered(&b, &[Box::new(0, 0, 150, 400)]));
    assert_eq!(Some(Box::new(100, 100, 250, 300)), uncovered(&b, &[Box::new(250, 0, 400, 400)]));
    // A corner, or a band over the middle: what's left isn't a box
    assert_eq!(Some(b), uncovered(&b, &[Box::new(250, 250, 400, 400)]));
    assert_eq!(Some(b), uncovered(&b, &[Box::new(0, 180, 400, 220)]));
    // Two that cover it between them
    assert_eq!(None, uncovered(&b, &[Box::new(0, 0, 400, 200), Box::new(0, 200, 400, 400)]));
    assert_eq!(Some(b), uncovered(&b, &[Box::new(300, 0, 400, 400)]));
}

#[test]
fn leaves_out_what_instagram_says_to_screen_readers() {
    // Instagram's reel, as a phone 1080 pixels wide captured it
    let status = system_window(
        Some("com.android.systemui"),
        Box::new(0, 0, 1080, 120),
        RawNode {
            class_name: s("android.widget.FrameLayout"),
            r#box: Box::new(0, 0, 1080, 120),
            children: vec![RawNode {
                class_name: s("android.widget.FrameLayout"),
                description: s("電波状態:レベル3"),
                r#box: Box::new(882, 32, 942, 92),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let reel = app(vec![
        RawNode {
            class_name: s("android.view.ViewGroup"),
            description: s("shengongfutiさんのリール動画です。ダブルタップで再生または一時停止します。"),
            r#box: Box::new(0, 120, 1080, 2184),
            children: vec![RawNode {
                class_name: s("android.widget.FrameLayout"),
                description: s("shengongfutiのリール動画です。ダブルタップで再生または一時停止します。"),
                r#box: Box::new(0, 639, 1080, 1382),
                ..Default::default()
            }],
            ..Default::default()
        },
        RawNode {
            class_name: s("android.view.ViewGroup"),
            description: s("いいね！"),
            r#box: Box::new(924, 880, 1056, 1012),
            clickable: true,
            ..Default::default()
        },
        RawNode {
            class_name: s("android.widget.Button"),
            description: s("shengongfutiのプロフィール写真"),
            r#box: Box::new(48, 1948, 156, 2056),
            clickable: true,
            ..Default::default()
        },
        // Drawn without text: 表示を増やす is on screen
        RawNode {
            class_name: s("android.view.ViewGroup"),
            description: s("表示を増やす"),
            r#box: Box::new(48, 2071, 924, 2142),
            clickable: true,
            ..Default::default()
        },
    ]);
    let screen = read(vec![reel, status]);
    assert_eq!(vec!["表示を増やす"], texts(&screen.blocks));
    assert!(screen.blocks[0].description);
    assert_eq!(vec![Box::new(0, 0, 1080, 120)], screen.ignored);
}

#[test]
fn largest_character_fits_the_text_in_its_box() {
    // One line, as high as the box
    assert!((71.0 - largest_character("表示を増やす", &Box::new(48, 2071, 924, 2142))).abs() <= 0.01);
    // Two lines of two
    assert!((66.0 - largest_character("いいね！", &Box::new(924, 880, 1056, 1012))).abs() <= 0.01);
    // Latin is half as wide, spaces don't count
    assert!((50.0 - largest_character("ab cd", &Box::new(0, 0, 100, 50))).abs() <= 0.01);
    assert!((0.0 - largest_character(" ", &Box::new(0, 0, 100, 50))).abs() <= 0.01);
}

#[test]
fn takes_text_else_a_description_but_not_an_icons_or_an_invisible_views() {
    let blocks = read(vec![app(vec![
        RawNode {
            class_name: s("android.widget.TextView"),
            text: s("本文"),
            description: s("説明"),
            r#box: Box::new(0, 0, 100, 50),
            ..Default::default()
        },
        RawNode {
            class_name: s("android.widget.Button"),
            description: s("検索"),
            r#box: Box::new(0, 50, 100, 100),
            ..Default::default()
        },
        RawNode {
            class_name: s("android.widget.ImageView"),
            description: s("写真"),
            r#box: Box::new(0, 100, 100, 200),
            ..Default::default()
        },
        RawNode {
            class_name: s("android.widget.TextView"),
            text: s("  "),
            description: s("空白"),
            r#box: Box::new(0, 200, 100, 250),
            ..Default::default()
        },
        RawNode {
            class_name: s("android.widget.FrameLayout"),
            visible: false,
            children: vec![text("隠れた", Box::new(0, 300, 100, 350))],
            ..Default::default()
        },
    ])])
    .blocks;
    assert_eq!(vec!["本文", "検索", "空白"], texts(&blocks));
}

#[test]
fn takes_where_the_text_is_from_from_the_app_in_front_only() {
    let bar = RawNode {
        class_name: s("android.view.ViewGroup"),
        view_id: s("com.example:id/toolbar"),
        children: vec![text("吾輩は猫である", Box::new(0, 0, 500, 80))],
        ..Default::default()
    };
    let behind = app_with(
        vec![RawNode {
            class_name: s("android.view.ViewGroup"),
            view_id: s("com.other:id/toolbar"),
            children: vec![text("他の本", Box::new(0, 0, 500, 80))],
            ..Default::default()
        }],
        None,
        false,
    );
    assert_eq!(s("吾輩は猫である"), read(vec![behind.clone(), app(vec![bar])]).source.title);
    assert_eq!(None, read(vec![behind]).source.title);
    // The window's title when the views have none
    assert_eq!(
        s("Kindle"),
        read(vec![app_with(vec![text("本文", Box::new(0, 100, 300, 160))], Some("Kindle"), true)])
            .source
            .title
    );
}

#[test]
fn boxes_are_trimmed_japanese_once_per_place_and_not_their_containers() {
    let characters = vec![Some(BoxF::new(0.0, 0.0, 10.0, 10.0)), Some(BoxF::new(10.0, 0.0, 20.0, 10.0))];
    let b = boxes(&[
        ScreenBlock::new("  猫が  ", Box::new(0, 0, 100, 50)),
        ScreenBlock::new("Settings", Box::new(0, 50, 100, 100)),
        ScreenBlock::new("空", Box::new(0, 100, 0, 150)),
        // A link's description, then its text with the characters' positions: that one
        ScreenBlock::new("リンク", Box::new(0, 200, 100, 250)),
        ScreenBlock {
            characters: Some(characters.clone()),
            ..ScreenBlock::new("リンク", Box::new(0, 200, 100, 250))
        },
        // A toolbar around its title
        ScreenBlock::new("題名", Box::new(0, 300, 1080, 400)),
        ScreenBlock::new("題名", Box::new(20, 320, 200, 380)),
    ]);
    assert_eq!(vec!["猫が", "リンク", "題名"], texts(&b));
    assert_eq!(2, b[0].text_offset);
    assert_eq!(Some(characters), b[1].characters);
    assert_eq!(Box::new(20, 320, 200, 380), b[2].bounds);
}

#[test]
fn boxes_leave_out_characters_that_show_nothing() {
    // Spotify's: a word joiner between every two characters, a zero-width space between words
    let spotify = "お\u{2060}気\u{2060}に\u{2060}入\u{2060}り\u{2060}の\u{200B}曲\u{2060}を";
    let characters: Vec<Option<BoxF>> = spotify
        .chars()
        .enumerate()
        .map(|(i, c)| {
            let x = i as f32 * 10.0;
            Some(if japanese::is_invisible(c) {
                BoxF::new(x, 0.0, x, 10.0)
            } else {
                BoxF::new(x, 0.0, x + 20.0, 10.0)
            })
        })
        .collect();
    let b = boxes(&[ScreenBlock {
        characters: Some(characters.clone()),
        selection: Some(2..=4),
        cursor: Some(3),
        ..ScreenBlock::new(spotify, Box::new(0, 0, 300, 10))
    }]);
    let b = single(&b);
    assert_eq!("お気に入りの曲を", b.text);
    assert_eq!(0, b.text_offset);
    assert_eq!(
        Some([0, 2, 4, 6, 8, 10, 12, 14].iter().map(|&i| characters[i]).collect::<Vec<_>>()),
        b.characters
    );
    // From 気 to に, and the cursor before に: where they are in what's left
    assert_eq!(Some(1..=2), b.selection);
    assert_eq!(Some(2), b.cursor);
    // Furigana stays over its characters; a selection of only invisible ones goes, as do trimmed spaces before them
    let ruby = boxes(&[ScreenBlock {
        rubies: vec![Ruby::new(2, 5, "きょう")],
        selection: Some(1..=1),
        ..ScreenBlock::new(" \u{200B}今\u{2060}日\u{2060}は", Box::new(0, 0, 100, 10))
    }]);
    let ruby = single(&ruby);
    assert_eq!("今日は", ruby.text);
    // In its source text, which has the trimmed space
    assert_eq!(1, ruby.text_offset);
    assert_eq!(vec![Ruby::new(1, 3, "きょう")], ruby.rubies);
    assert_eq!(None, ruby.selection);
    // Text without any stays as it was
    let plain = ScreenBlock {
        characters: Some(vec![Some(BoxF::new(0.0, 0.0, 10.0, 10.0))]),
        selection: Some(0..=0),
        ..ScreenBlock::new("猫", Box::new(0, 0, 10, 10))
    };
    assert_eq!(&plain, single(&boxes(std::slice::from_ref(&plain))));
}

/// A web page's link to `url` with `pieces` of text in it, as Chrome reports one
fn link_to(url: &str, pieces: Vec<RawNode>) -> RawNode {
    RawNode {
        extras: extras(&[(RawNode::CHROME_ROLE, "link"), (RawNode::CHROME_URL, url)]),
        ..link(pieces)
    }
}

#[test]
fn keeps_where_a_web_pages_links_go() {
    // <p>江戸時代は<a href="…/江戸幕府">江戸幕府</a>の時代。</p>
    let paragraph = view(vec![
        row("江戸時代は", 0, 100),
        link_to("https://ja.wikipedia.org/wiki/江戸幕府", vec![row("江戸幕府", 350, 100)]),
        row("の時代。", 630, 100),
    ]);
    let blocks = read(vec![app(vec![page(vec![paragraph])])]).blocks;
    let b = single(&blocks);
    assert_eq!("江戸時代は江戸幕府の時代。", b.text);
    assert_eq!(vec![PageLink::new(5, 9, "https://ja.wikipedia.org/wiki/江戸幕府")], b.links);
    // A link of its own: all of it, once
    let alone = boxes(
        &read(vec![app(vec![page(vec![link_to(
            "https://example.com/next",
            vec![row("次へ", 0, 300)],
        )])])])
        .blocks,
    );
    assert_eq!(
        vec![vec![PageLink::new(0, 2, "https://example.com/next")]],
        alone.iter().map(|b| b.links.clone()).collect::<Vec<_>>()
    );
    // Where it was in the source text, without what shows nothing
    let trimmed = boxes(&[ScreenBlock {
        links: vec![PageLink::new(0, 4, "u")],
        ..ScreenBlock::new(" \u{200B}次へ", Box::new(0, 0, 100, 10))
    }]);
    assert_eq!(vec![PageLink::new(0, 3, "u")], single(&trimmed).links);
    // An image's address isn't a link's
    let image = RawNode {
        extras: extras(&[
            (RawNode::CHROME_ROLE, "image"),
            (RawNode::CHROME_URL, "https://example.com/photo.png"),
        ]),
        ..row("写真", 0, 500)
    };
    assert_eq!(
        Vec::<PageLink>::new(),
        single(&read(vec![app(vec![page(vec![image])])]).blocks).links
    );
}

#[test]
fn knows_the_section_of_a_web_page_the_text_is_in() {
    let heading = |text: &str, top: i32, id: Option<&str>| RawNode {
        view_id: id.map(str::to_string),
        extras: extras(&[(RawNode::CHROME_ROLE, "heading")]),
        ..row(text, 0, top)
    };
    let p = |text: &str, top: i32| RawNode {
        r#box: Box::new(0, top, 1080, top + 70),
        ..view(vec![row(text, 0, top)])
    };
    // The id of the heading before: none before the first, and none after one without an id
    let blocks = read(vec![app(vec![page(vec![
        p("前書き", 0),
        heading("沿革", 100, Some("沿革")),
        p("江戸幕府が開かれた。", 200),
        heading("社会", 300, None),
        p("身分があった。", 400),
    ])])])
    .blocks;
    assert_eq!(
        vec!["前書き", "沿革", "江戸幕府が開かれた。", "社会", "身分があった。"],
        texts(&blocks)
    );
    assert_eq!(
        vec![None, s("沿革"), s("沿革"), None, None],
        blocks.iter().map(|b| b.anchor.clone()).collect::<Vec<_>>()
    );
    // <h2><span id="沿革">沿革</span></h2>: the id of an element in it
    let inside = RawNode {
        r#box: Box::new(0, 100, 140, 170),
        extras: extras(&[(RawNode::CHROME_ROLE, "heading")]),
        ..view(vec![RawNode {
            view_id: s("沿革"),
            ..row("沿革", 0, 100)
        }])
    };
    assert_eq!(
        s("沿革"),
        read(vec![app(vec![page(vec![inside, p("江戸幕府が開かれた。", 300)])])])
            .blocks
            .last()
            .unwrap()
            .anchor
    );
    // Scrolled off screen, in an element that doesn't show (as the capture finds it): no box, but its section
    let above = RawNode {
        r#box: Box::new(0, 0, 1080, 1),
        visible: false,
        ..view(vec![RawNode {
            visible: false,
            ..heading("沿革", -400, Some("沿革"))
        }])
    };
    let scrolled = read(vec![app(vec![page(vec![above, p("続きの文。", 100)])])]).blocks;
    assert_eq!(vec!["続きの文。"], texts(&scrolled));
    assert_eq!(s("沿革"), single(&scrolled).anchor);
    // Another page starts over; an app's views have none
    let pages = read(vec![app(vec![
        page(vec![heading("沿革", 100, Some("沿革"))]),
        page(vec![p("別のページ。", 1000)]),
        RawNode {
            view_id: s("com.example:id/title"),
            ..text("設定", Box::new(0, 2000, 100, 2050))
        },
    ])]);
    assert_eq!(
        vec![s("沿革"), None, None],
        pages.blocks.iter().map(|b| b.anchor.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn the_address_bars_host_is_as_the_page_says() {
    let bar = RawNode {
        view_id: s("com.android.chrome:id/url_bar"),
        editable: true,
        ..text("aozora.gr.jp/cards/000148/files/789_14547.html", Box::new(210, 71, 807, 202))
    };
    // A gaiji's picture far down the page, off screen
    let gaiji = RawNode {
        class_name: s("android.widget.Image"),
        text: s("※(「火＋（麈－鹿）」、第3水準1-87-40)"),
        r#box: Box::new(0, 9000, 40, 9040),
        visible: false,
        extras: extras(&[
            (RawNode::CHROME_ROLE, "image"),
            (RawNode::CHROME_URL, "https://www.aozora.gr.jp/gaiji/1-87/1-87-40.png"),
        ]),
        ..Default::default()
    };
    let content = RawNode {
        r#box: SCREEN,
        ..view(vec![row("吾輩は猫である。", 0, 300), gaiji])
    };
    assert_eq!(
        s("https://www.aozora.gr.jp/cards/000148/files/789_14547.html"),
        read(vec![app(vec![bar.clone(), page(vec![content])])]).source.url
    );
    assert_eq!(
        s("https://aozora.gr.jp/cards/000148/files/789_14547.html"),
        read(vec![app(vec![bar, page(vec![row("吾輩は猫である。", 0, 300)])])]).source.url
    );
}

#[test]
fn all_characters_in_one_place_arent_positions_yet() {
    let whole = Some(BoxF::new(0.0, 0.0, 100.0, 50.0));
    assert!(placeholder(Some(&[whole, whole, whole])));
    assert!(!placeholder(Some(&[whole])));
    assert!(!placeholder(Some(&[whole, Some(BoxF::new(10.0, 0.0, 20.0, 10.0))])));
    assert!(!placeholder(None));
}

#[test]
fn boxes_work_as_androids_rects() {
    assert!(Box::new(0, 0, 10, 10).contains(&Box::new(0, 0, 10, 10)));
    assert!(!Box::new(0, 0, 0, 10).contains(&Box::new(0, 0, 0, 10)));
    assert_eq!(Box::new(0, 0, 20, 30), Box::new(0, 0, 10, 10).union(&Box::new(10, 20, 20, 30)));
    assert_eq!(Box::new(0, 0, 10, 10), Box::new(0, 0, 10, 10).union(&Box::new(5, 5, 5, 50)));
    assert!(!BoxF::new(0.0, 0.0, 10.0, 10.0).intersects(&BoxF::new(10.0, 0.0, 20.0, 10.0)));
    assert!(
        BoxF::new(0.0, 0.0, 10.0, 10.0)
            .outset(1.0)
            .intersects(&BoxF::new(10.0, 0.0, 20.0, 10.0))
    );
}

/// An image view the app names: `clickable` for a button
fn image(class_name: &str, description: &str, b: Box, clickable: bool) -> RawNode {
    RawNode {
        class_name: s(class_name),
        description: s(description),
        r#box: b,
        clickable,
        ..Default::default()
    }
}

#[test]
fn leaves_an_apps_icons_out_of_ocr() {
    // The photo just taken in Android's camera (its tree as Hiroi captured it on the emulator):
    // the photo, the next one's edge, and icons around it, all named for screen readers. OCR read
    // the back arrow as 个 and drew that over it; Share, Edit and Delete are icons as well.
    let up = Box::new(0, 128, 147, 275);
    let more = Box::new(975, 138, 1080, 264);
    let share = Box::new(225, 2232, 351, 2358);
    let edit = Box::new(477, 2232, 603, 2358);
    let delete = Box::new(729, 2232, 855, 2358);
    let screen = read(vec![app(vec![
        view(vec![
            image("android.widget.ImageView", "2026/12/25 18:06:22に撮影した写真", Box::new(162, 696, 918, 1704), false),
            image("android.widget.ImageView", "2026/12/25 18:03:47に撮影した写真", Box::new(976, 696, 1080, 1704), false),
        ]),
        view(vec![
            image("android.widget.ImageButton", "共有", share, true),
            image("android.widget.ImageButton", "編集", edit, true),
            image("android.widget.ImageButton", "削除", delete, true),
        ]),
        view(vec![
            image("android.widget.ImageButton", "上へ移動", up, true),
            image("android.widget.ImageButton", "その他のオプション", more, true),
        ]),
    ])]);
    // The photos' descriptions aren't text on screen either
    assert!(screen.blocks.is_empty(), "{:?}", texts(&screen.blocks));
    assert_eq!(vec![share, edit, delete, up, more], screen.ignored);
}

#[test]
fn an_icon_is_a_small_named_image_button() {
    let icon = |class_name: &str, b: Box, clickable: bool| {
        let screen = read(vec![app(vec![image(class_name, "共有", b, clickable)])]);
        !screen.ignored.is_empty()
    };
    let small = Box::new(0, 0, 126, 126);
    assert!(icon("android.widget.ImageButton", small, true));
    assert!(icon("android.widget.ImageView", small, true));
    // A picture shown, not tapped, may have text in it for OCR to read; so may a bigger one, or a long one (a banner)
    assert!(!icon("android.widget.ImageView", small, false));
    assert!(!icon("android.widget.ImageView", Box::new(0, 0, 360, 360), true));
    assert!(!icon("android.widget.ImageView", Box::new(0, 0, 150, 60), true));
    // A button with text, or without a name, isn't one
    assert!(!icon("android.widget.Button", small, true));
    let unnamed = read(vec![app(vec![RawNode {
        class_name: s("android.widget.ImageButton"),
        r#box: small,
        clickable: true,
        ..Default::default()
    }])]);
    assert!(unnamed.ignored.is_empty());
    // Nor a web page's image, which is a picture as any other
    let web = read(vec![app(vec![page(vec![image("android.widget.Image", "共有", small, true)])])]);
    assert!(web.ignored.is_empty());
}
