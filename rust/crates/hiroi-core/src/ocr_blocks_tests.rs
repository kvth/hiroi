//! OCR's lines put together into blocks (paddle_ocr_models_tests does it on pages read with the real models)

use super::*;
use crate::screen_source::Box;

/// A column OCR read: `text` from `top` down, characters `size` square, in a box grown a little around them
fn column_sized(text: &str, left: i32, top: i32, size: i32) -> ScreenBlock {
    let n = text.chars().count() as i32;
    let characters = (0..n).map(|i| Some(BoxF::new(left as f32, (top + i * size) as f32, (left + size) as f32, (top + (i + 1) * size) as f32))).collect();
    ScreenBlock { characters: Some(characters), ocr: true, ..ScreenBlock::new(text, Box::new(left - 8, top - 8, left + size + 8, top + n * size + 8)) }
}

fn column(text: &str, left: i32, top: i32) -> ScreenBlock {
    column_sized(text, left, top, 40)
}

/// A row OCR read: `text` from `left` on, in a box grown `grown` around it
fn row_grown(text: &str, left: i32, top: i32, size: i32, grown: i32) -> ScreenBlock {
    let n = text.chars().count() as i32;
    let characters = (0..n).map(|i| Some(BoxF::new((left + i * size) as f32, top as f32, (left + (i + 1) * size) as f32, (top + size) as f32))).collect();
    ScreenBlock {
        characters: Some(characters),
        ocr: true,
        ..ScreenBlock::new(text, Box::new(left - grown, top - grown, left + n * size + grown, top + size + grown))
    }
}

fn row(text: &str, left: i32, top: i32) -> ScreenBlock {
    row_grown(text, left, top, 40, 8)
}

fn texts(lines: &[ScreenBlock]) -> Vec<String> {
    group(lines).into_iter().map(|b| b.text).collect()
}

/// `block` as the line OCR read
fn line(block: &ScreenBlock, vertical: bool) -> OcrLine {
    OcrLine {
        text: block.text.clone(),
        bounds: block.bounds,
        characters: block.characters.clone().unwrap(),
        vertical,
        confidence: 0.9,
        look: None,
    }
}

#[test]
fn a_picture_read_alone_keeps_its_japanese_lines_in_blocks() {
    // The desktop's screens: a bubble's columns together, its furigana and the Latin line left out
    let blocks = of_picture(&[
        line(&column("行くつもりか？", 540, 100), true),
        line(&column("お前、本気で", 600, 100), true),
        OcrLine {
            text: "ほん".into(),
            bounds: Box::new(644, 220, 662, 260),
            characters: vec![Some(BoxF::new(644.0, 220.0, 662.0, 240.0)), Some(BoxF::new(644.0, 240.0, 662.0, 260.0))],
            vertical: true,
            confidence: 0.9,
            look: None,
        },
        line(&row("Settings", 40, 600), false),
    ]);
    assert_eq!(vec!["お前、本気で行くつもりか？"], blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>());
    assert!(blocks[0].ocr);
}

#[test]
fn a_bubbles_columns_are_one_block_read_from_right_to_left() {
    // Read in any order; the shorter last column starts at the top too
    let blocks = group(&[column("行くつもりか？", 540, 100), column("お前、本気で", 600, 100), column("なあ", 480, 100)]);
    assert_eq!(vec!["お前、本気で行くつもりか？なあ"], blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>());
    assert_eq!(Box::new(472, 92, 648, 388), blocks[0].bounds);
    // Each character keeps its place: 行 is the first of the second column
    assert_eq!(Some(BoxF::new(540.0, 100.0, 580.0, 140.0)), blocks[0].characters.as_ref().unwrap()[6]);
    assert!(blocks[0].ocr);
}

#[test]
fn bubbles_apart_stay_apart() {
    // Two bubbles side by side, two characters and more between them; a sound effect twice the size
    assert_eq!(
        vec!["右の吹き出し", "左の吹き出し", "ドン"],
        texts(&[column("右の吹き出し", 600, 100), column("左の吹き出し", 450, 100), column_sized("ドン", 520, 400, 80)])
    );
    // A column that starts far lower isn't the next one of a bubble
    assert_eq!(vec!["上の吹き出し", "下の吹き出し"], texts(&[column("上の吹き出し", 600, 100), column("下の吹き出し", 550, 420)]));
}

#[test]
fn furigana_stays_beside_its_column() {
    assert_eq!(vec!["轟いた", "とどろ"], texts(&[column("轟いた", 600, 100), column_sized("とどろ", 645, 100, 20)]));
}

#[test]
fn a_column_cut_in_pieces_is_one_line() {
    // The detector cut 東京ラーメンは駅から at a gap; the column beside it is another paragraph, further away
    assert_eq!(
        vec!["東京ラーメンは駅から", "ゆっくりしていってね"],
        texts(&[column("東京ラー", 600, 100), column("メンは駅から", 600, 262), column("ゆっくりしていってね", 470, 100)])
    );
}

#[test]
fn a_paragraphs_rows_are_one_block() {
    // Wrapped: the first row as long as the next or longer; centred, as in a bubble
    assert_eq!(vec!["朝の駅前は通勤客で犇めいていた。"], texts(&[row("朝の駅前は通勤客で", 40, 100), row("犇めいていた。", 40, 160)]));
    assert_eq!(vec!["まさか、こんな所で会うとは"], texts(&[row("まさか、", 200, 100), row("こんな所で会うとは", 120, 160)]));
    // The next paragraph, further down; a menu's items, each shorter than the next
    assert_eq!(vec!["一つ目の段落です。", "二つ目の段落です。"], texts(&[row("一つ目の段落です。", 40, 100), row("二つ目の段落です。", 40, 210)]));
    assert_eq!(vec!["設定", "つづきから"], texts(&[row("設定", 40, 100), row("つづきから", 40, 160)]));
}

#[test]
fn rows_past_an_empty_line_are_blocks_of_their_own() {
    // A note in GitJournal: rows 1.3 characters apart, in boxes grown a third of one above and
    // below; past an empty line, less than a character between the boxes
    let row = |text: &str, line: i32| row_grown(text, 40, 100 + line * 52, 40, 14);
    assert_eq!(vec!["構わない", "轟く"], texts(&[row("構わない", 0), row("轟く", 2)]));
    assert_eq!(vec!["一つ目の段落です。", "二つ目の段落です。"], texts(&[row("一つ目の段落です。", 0), row("二つ目の段落です。", 2)]));
    // Wrapped, in the next line: one block
    assert_eq!(vec!["朝の駅前は通勤客で犇めいていた。"], texts(&[row("朝の駅前は通勤客で", 0), row("犇めいていた。", 1)]));
}

#[test]
fn a_space_goes_only_between_words_in_latin_script() {
    assert_eq!(vec!["Hello world"], texts(&[row("Hello", 40, 100), row("world", 40, 160)]));
}

#[test]
fn a_block_keeps_its_lines_looks() {
    let ink = |b: &BoxF| BoxF::new(b.left + 4.0, b.top + 4.0, b.right - 4.0, b.bottom - 4.0);
    let looked = |line: ScreenBlock, colour: u32| {
        let glyphs = line.characters.as_ref().unwrap().iter().map(|c| c.as_ref().map(ink)).collect();
        ScreenBlock { look: Some(TextLook { ink: colour as i32, background: 0xFFFFFFFFu32 as i32, glyphs, ..Default::default() }), ..line }
    };
    let blocks = group(&[looked(row("Hello there", 40, 100), 0xFF222222), looked(row("world", 40, 160), 0xFF000000)]);
    assert_eq!(1, blocks.len());
    let block = &blocks[0];
    assert_eq!("Hello there world", block.text);
    // Each character's ink where it is, none for the space put between; the colours of the longer line
    let look = block.look.as_ref().unwrap();
    assert_eq!(block.characters.as_ref().unwrap().iter().map(|c| c.as_ref().map(ink)).collect::<Vec<_>>(), look.glyphs);
    assert_eq!(None, look.glyphs[11]);
    assert_eq!(0xFF222222u32 as i32, look.ink);
}
