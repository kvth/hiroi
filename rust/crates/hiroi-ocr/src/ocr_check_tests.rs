use std::path::PathBuf;

use super::*;
use crate::paragraphs;
use crate::ruby::Ruby;
use crate::saved::hiroi_webp;
use crate::screen_json;
use crate::screen_source::Box;
use crate::screen_text::screen_text_reader;

/// A line OCR read, a character `size` square each from `left`, `top`
fn line_sized(text: &str, left: i32, top: i32, size: i32) -> ScreenBlock {
    let n = text.chars().count() as i32;
    ScreenBlock {
        characters: Some(
            (0..n)
                .map(|i| {
                    Some(BoxF::new(
                        (left + i * size) as f32,
                        top as f32,
                        (left + (i + 1) * size) as f32,
                        (top + size) as f32,
                    ))
                })
                .collect(),
        ),
        ocr: true,
        ..ScreenBlock::new(text, Box::new(left, top, left + n * size, top + size))
    }
}

fn line(text: &str, left: i32, top: i32) -> ScreenBlock {
    line_sized(text, left, top, 40)
}

fn ocr(text: &str, b: Box) -> ScreenBlock {
    ScreenBlock {
        ocr: true,
        ..ScreenBlock::new(text, b)
    }
}

fn capture(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/captures")).join(name)
}

/// GitJournal's note's box, as the overlay shows it from the saved tree
fn git_journal_note() -> ScreenBlock {
    let entries = hiroi_webp::entries(&capture("2026-12-05_12-08-01_dev-GitJournal.hiroi.webp"))
        .unwrap()
        .unwrap();
    let tree: serde_json::Value = serde_json::from_slice(&entries["tree.json"]).unwrap();
    let text = screen_text_reader::read(&screen_json::tree_from_json(&tree).unwrap());
    let boxes = screen_text_reader::boxes(&text.blocks);
    let notes: Vec<&ScreenBlock> = boxes.iter().filter(|b| b.text.starts_with("software developer kanji")).collect();
    assert_eq!(1, notes.len());
    notes[0].clone()
}

fn git_journal_lines() -> Vec<ScreenBlock> {
    vec![
        line_sized("software developer kanji", 48, 490, 22),
        line_sized("扶養料", 21, 774, 62),
        line_sized("無かろう", 51, 965, 47),
        line_sized("ずに", 48, 1140, 51),
        line_sized("ひじき", 53, 1325, 45),
        line_sized("甚く", 49, 1505, 47),
        line_sized("一体どの", 50, 1685, 47),
        line_sized("See also構わない", 50, 1865, 47),
        line_sized("no problem; it doesn't matter", 48, 1925, 24),
        line_sized("購く", 48, 2047, 47),
    ]
}

fn set(items: &[usize]) -> IndexSet<usize> {
    items.iter().copied().collect()
}

#[test]
fn keeps_what_ocr_read_there_where_it_read_it() {
    let more = ScreenBlock::new("表示を増やす", Box::new(48, 2071, 924, 2142));
    let result = check(&[more], &[line("表示を増やす", 48, 2085)]);
    assert_eq!(1, result.boxes.len());
    let placed = result.boxes[0].as_ref().unwrap();
    assert_eq!(Box::new(48, 2085, 288, 2125), placed.bounds);
    assert_eq!(6, placed.characters.as_ref().unwrap().len());
    assert_eq!(set(&[0]), result.used);
}

#[test]
fn keeps_what_was_selected_in_the_box_ocr_placed() {
    // OCR's text starts where the trimmed box's does: two characters into its source text
    let more = ScreenBlock {
        text_offset: 2,
        selection: Some(5..=6),
        ..ScreenBlock::new("表示を増やす", Box::new(48, 2071, 924, 2142))
    };
    assert_eq!(
        Some(3..=4),
        check(&[more], &[line("表示を増やす", 48, 2085)]).boxes[0]
            .as_ref()
            .unwrap()
            .selection
    );
    let song = ScreenBlock {
        selection: Some(0..=1),
        ..ScreenBlock::new("義理に絡めた恤兵真綿", Box::new(500, 900, 900, 1000))
    };
    assert_eq!(
        Some(0..=1),
        check(&[song], &[line_sized("義理に紹めた血兵員係", 520, 950, 20)]).boxes[0]
            .as_ref()
            .unwrap()
            .selection
    );
}

#[test]
fn keeps_what_ocr_mostly_read_but_without_its_characters() {
    let song = ScreenBlock::new("義理に絡めた恤兵真綿", Box::new(500, 900, 900, 1000));
    let result = check(&[song], &[line_sized("義理に紹めた血兵員係", 520, 950, 20)]);
    assert_eq!(
        vec![Some(ScreenBlock::new("義理に絡めた恤兵真綿", Box::new(520, 950, 720, 970)))],
        result.boxes
    );
}

fn description(text: &str, b: Box) -> ScreenBlock {
    ScreenBlock {
        description: true,
        ..ScreenBlock::new(text, b)
    }
}

/// A picture of a poster, as an app describes it: a title, and two notes further down
fn poster() -> (ScreenBlock, Vec<ScreenBlock>) {
    let text = "写真の説明：秋の読書週間、図書館は夜九時まで、本は十冊まで";
    let lines = vec![
        line_sized("秋の読書週間", 200, 300, 90),
        line("図書館は夜九時まで", 100, 700),
        line("本は十冊まで", 600, 1000),
    ];
    (description(text, Box::new(0, 200, 1080, 1280)), lines)
}

#[test]
fn a_pictures_description_stays_where_it_is_and_ocrs_lines_their_own() {
    let (poster, lines) = poster();
    let result = check(std::slice::from_ref(&poster), &lines);
    assert_eq!(vec![Some(poster.clone())], result.boxes);
    assert!(result.used.is_empty());
    // Also one that says much more than what's in the picture
    let long = description(&format!("{}。{}", poster.text, "図書館の入口に貼られた紙の写真です".repeat(5)), poster.bounds);
    let result = check(std::slice::from_ref(&long), &lines);
    assert_eq!(vec![Some(long)], result.boxes);
    assert!(result.used.is_empty());
    // Or a little more, around one text
    let title = description("写真の説明：秋の読書週間", poster.bounds);
    let result = check(std::slice::from_ref(&title), &lines[..1]);
    assert_eq!(vec![Some(title)], result.boxes);
    assert!(result.used.is_empty());
    // One OCR read none of isn't kept
    let other = description("友だちと海で遊んでいるところ", poster.bounds);
    assert_eq!(vec![None], check(&[other], &lines).boxes);
}

#[test]
fn a_description_thats_a_label_or_a_paragraph_is_text() {
    let result = check(
        &[description("表示を増やす", Box::new(48, 2071, 924, 2142))],
        &[line("表示を増やす", 48, 2085)],
    );
    assert!(!result.boxes[0].as_ref().unwrap().description);
    assert_eq!(set(&[0]), result.used);
    // Two rows of one paragraph
    let result = check(
        &[description("図書館は秋の間だけ夜九時まで開いています", Box::new(40, 480, 700, 620))],
        &[line("図書館は秋の間だけ夜", 48, 500), line("九時まで開いています", 48, 550)],
    );
    let placed = result.boxes[0].as_ref().unwrap();
    assert!(!placed.description);
    assert_eq!(Box::new(48, 500, 448, 590), placed.bounds);
    assert_eq!(set(&[0, 1]), result.used);
}

#[test]
fn drops_what_ocr_didnt_read_there() {
    // Instagram: what its heart and the count under it say, and its whole reel
    let heart = ScreenBlock::new("いいね！", Box::new(924, 880, 1056, 1012));
    let likes = ScreenBlock::new("「いいね！」の数は1621件です。「いいね！」を見る", Box::new(924, 1012, 1056, 1082));
    let reel = ScreenBlock::new(
        "shengongfutiのリール動画です。ダブルタップで再生または一時停止します。",
        Box::new(0, 639, 1080, 1382),
    );
    let lines = vec![
        line_sized("1,621", 950, 1030, 20),
        line_sized("何處が河やら道さへ知れず", 633, 806, 22),
        line_sized("そろりそろりと頸締め掛る", 568, 1040, 18),
    ];
    let result = check(&[heart, likes, reel], &lines);
    assert_eq!(vec![None, None, None], result.boxes);
    assert_eq!(set(&[]), result.used);
}

#[test]
fn leaves_boxes_that_say_where_their_characters_are() {
    let follow = ScreenBlock {
        ocr: false,
        ..line("フォロー", 644, 1974)
    };
    let english = ScreenBlock::new("Follow", Box::new(0, 0, 100, 40));
    let result = check(&[follow.clone(), english.clone()], &[]);
    assert_eq!(Some(follow), result.boxes[0]);
    assert_eq!(Some(english), result.boxes[1]);
    let invisible = check(&[ScreenBlock::new("見えない", Box::new(0, 0, 100, 40))], &[]);
    assert_eq!(vec![None], invisible.boxes);
}

/// GitJournal's note (a Flutter app), saved in test resources' captures/: one field with the
/// whole note as its text, hundreds of lines, scrolled to its top, which doesn't say where its
/// characters are. OCR reads the dozen lines on screen, 轟く as 購く.
#[test]
fn keeps_the_part_of_a_scrolled_field_ocr_read() {
    let note = git_journal_note();
    let lines = git_journal_lines();
    let result = check(std::slice::from_ref(&note), &lines);
    assert_eq!(1, result.boxes.len());
    let shown = result.boxes[0].as_ref().unwrap();
    let note_text: Vec<char> = note.text.chars().collect();
    let todoroku = note_text.windows(2).position(|w| w == ['轟', 'く']).unwrap();
    assert_eq!(note_text[..todoroku + 2].iter().collect::<String>(), shown.text);
    assert_eq!(note.text_offset, shown.text_offset);
    assert_eq!(lines.iter().map(|l| l.bounds).reduce(|a, b| a.union(&b)).unwrap(), shown.bounds);
    // The note's characters where OCR read them, the one it misread too
    let shown_text: Vec<char> = shown.text.chars().collect();
    let characters = shown.characters.as_ref().unwrap();
    let index_of = |c: char| shown_text.iter().position(|&x| x == c).unwrap();
    assert_eq!(
        lines.last().unwrap().characters.as_ref().unwrap()[0],
        characters[shown.text_offset + index_of('轟')]
    );
    assert_eq!(
        lines[1].characters.as_ref().unwrap()[2],
        characters[shown.text_offset + index_of('料')]
    );
    assert_eq!((0..lines.len()).collect::<IndexSet<_>>(), result.used);
}

/// The note's part OCR read, which knows where its characters are now, as ScreenOcr splits it: a box per paragraph
#[test]
fn the_part_of_a_scrolled_field_ocr_read_is_a_box_per_paragraph() {
    // Saved when a field kept focused had its cursor, which one not typed in no longer has
    let note = ScreenBlock {
        cursor: None,
        ..git_journal_note()
    };
    // Not split before OCR: the app doesn't say where its characters are
    assert_eq!(vec![note.clone()], paragraphs::split(&note));
    let lines = git_journal_lines();
    let checked = check(std::slice::from_ref(&note), &lines);
    let paragraphs = paragraphs::split(checked.boxes[0].as_ref().unwrap());
    // The heading without Japanese left out
    assert_eq!(
        vec![
            "扶養料",
            "無かろう",
            "ずに",
            "ひじき",
            "甚く",
            "一体どの",
            "See also構わない\nno problem; it doesn't matter",
            "轟く"
        ],
        paragraphs.iter().map(|p| p.text.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(lines[1].bounds, paragraphs[0].bounds);
    assert_eq!(lines.last().unwrap().bounds, paragraphs.last().unwrap().bounds);
    assert_eq!(lines[7].bounds.union(&lines[8].bounds), paragraphs[6].bounds);
}

#[test]
fn a_short_line_found_in_a_long_text_isnt_its_part() {
    let reel = ScreenBlock::new(
        "shengongfutiのリール動画です。ダブルタップで再生または一時停止します。",
        Box::new(0, 639, 1080, 1382),
    );
    let result = check(&[reel], &[line("リール動画", 300, 900)]);
    assert_eq!(vec![None], result.boxes);
    assert_eq!(set(&[]), result.used);
}

/// AnkiDroid's card with Jitendex's "See also 穴が開く" (a link with <ruby>), as the emulator
/// saved it: the app's line, the kanji's boxes with their furigana in them, none for "See also",
/// and the furigana the page gives; OCR's lines of the furigana over 穴 and 開.
fn see_also() -> ScreenBlock {
    let mut characters: Vec<Option<BoxF>> = vec![None; 8];
    characters.extend([
        Some(BoxF::new(320.0, 1563.0, 367.0, 1642.0)),
        Some(BoxF::new(362.0, 1577.0, 409.0, 1642.0)),
        Some(BoxF::new(404.0, 1563.0, 451.0, 1642.0)),
        Some(BoxF::new(446.0, 1577.0, 493.0, 1642.0)),
    ]);
    ScreenBlock {
        characters: Some(characters),
        rubies: vec![Ruby::new(8, 9, "あな"), Ruby::new(10, 11, "あ")],
        ..ScreenBlock::new("See also穴が開く", Box::new(162, 1563, 493, 1642))
    }
}

#[test]
fn furigana_over_the_apps_text_isnt_a_line_of_its_own() {
    let see_also = [see_also()];
    let ana = ocr("あな", Box::new(325, 1570, 360, 1588));
    let a = ocr("ア", Box::new(420, 1571, 433, 1587));
    assert!(is_furigana(&ana, &see_also));
    // Read as katakana: the same kana
    assert!(is_furigana(&a, &see_also));
    // As tall as the line under it, a reading the app doesn't give: text of its own
    let other = ocr("あなた", Box::new(320, 1520, 470, 1580));
    assert!(!is_furigana(&other, &see_also));
    // Not over kanji (over "See also"), or not kana: not furigana
    assert!(!is_furigana(&ocr("あな", Box::new(170, 1570, 210, 1588)), &see_also));
    assert!(!is_furigana(&ocr("穴", Box::new(325, 1570, 360, 1588)), &see_also));
    // Far above it
    assert!(!is_furigana(&ocr("あな", Box::new(326, 1400, 362, 1422)), &see_also));
}

#[test]
fn small_kana_over_kanji_are_furigana_without_readings_too() {
    // A picture's furigana over a line OCR read: half as tall as the kanji under it
    let text = [line_sized("漢字を読む", 100, 500, 40)];
    assert!(is_furigana(&ocr("かんじ", Box::new(105, 478, 175, 498)), &text));
    assert!(!is_furigana(&ocr("かんじ", Box::new(105, 462, 175, 498)), &text));
}

#[test]
fn furigana_beside_a_column_are_furigana_too() {
    // A column of vertical text OCR read, 40 wide, 轟 its seventh character; とどろ on its right, half as wide
    let text = "夜更けに雷が轟き";
    let column = [ScreenBlock {
        characters: Some(
            (0..text.chars().count())
                .map(|i| Some(BoxF::new(500.0, 100.0 + 40.0 * i as f32, 540.0, 140.0 + 40.0 * i as f32)))
                .collect(),
        ),
        ocr: true,
        ..ScreenBlock::new(text, Box::new(500, 100, 540, 420))
    }];
    assert!(is_furigana(&ocr("とどろ", Box::new(542, 335, 562, 385)), &column));
    // The next column of text, as wide as it; or kana well away from it: not furigana
    assert!(!is_furigana(&ocr("ひらがな", Box::new(440, 100, 480, 260)), &column));
    assert!(!is_furigana(&ocr("とどろ", Box::new(600, 335, 620, 385)), &column));
}

#[test]
fn the_apps_pieces_of_a_line_say_its_text() {
    // The assistant's: "See also" and the link, without where their characters are
    let app = vec![
        ScreenBlock::new("See also", Box::new(162, 1587, 325, 1640)),
        ScreenBlock::new("穴が開く", Box::new(320, 1563, 493, 1642)),
    ];
    let read = ocr("See also穴が開く", Box::new(165, 1588, 490, 1640));
    assert!(spelled_out(&read, &app));
    // OCR misreads a character or two
    assert!(spelled_out(
        &ScreenBlock {
            text: "Seealso穴が閉く".into(),
            ..read.clone()
        },
        &app
    ));
    // Text the app doesn't have there
    assert!(!spelled_out(
        &ScreenBlock {
            text: "全然違う文章です".into(),
            ..read.clone()
        },
        &app
    ));
    // A picture's description, however much it says, doesn't hide the text in the picture
    let reel = ScreenBlock::new(
        "shengongfutiのリール動画です。いいね！ダブルタップで再生または一時停止します。",
        Box::new(0, 639, 1080, 1382),
    );
    assert!(!spelled_out(&ocr("いいね！", Box::new(400, 900, 560, 940)), &[reel]));
}

#[test]
fn a_latin_line_with_one_kana_is_a_symbol_misread() {
    // A list's ○ read as る
    assert!(is_misread_symbol(&ocr("る 5-danintransitive", Box::new(0, 0, 400, 30))));
    // Japanese words in it, or only a few letters: Japanese
    assert!(!is_misread_symbol(&ocr("Tokyo 東京", Box::new(0, 0, 400, 30))));
    assert!(!is_misread_symbol(&ocr("CDを買う", Box::new(0, 0, 400, 30))));
    assert!(!is_misread_symbol(&ocr("の", Box::new(0, 0, 40, 30))));
}
