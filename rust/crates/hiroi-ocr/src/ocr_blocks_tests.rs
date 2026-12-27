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

#[test]
fn a_lists_items_are_blocks_of_their_own() {
    // Not the heading's, nor each other's
    let lines = [row("遠足の持ち物", 40, 100), row("・お弁当と水筒", 40, 164), row("・帽子とタオル", 40, 228)];
    assert_eq!(vec!["遠足の持ち物", "・お弁当と水筒", "・帽子とタオル"], texts(&lines));
    // Numbered ones too, an item's wrapped row joining it where it lines up with the text after the mark
    let lines = [
        row("①受付で名前を伝える", 40, 36),
        row("②番号札を受け取って待合室の椅子", 40, 100),
        row("に座ってお待ちください", 80, 164),
        row("③診察室に入る", 40, 228),
    ];
    assert_eq!(vec!["①受付で名前を伝える", "②番号札を受け取って待合室の椅子に座ってお待ちください", "③診察室に入る"], texts(&lines));
    let lines = [row("1.材料を用意する", 40, 36), row("2.鍋に湯を沸かし塩を入れてから麺を", 40, 100), row("袋の表示通りに茹でる", 120, 164)];
    assert_eq!(vec!["1.材料を用意する", "2.鍋に湯を沸かし塩を入れてから麺を袋の表示通りに茹でる"], texts(&lines));
}

#[test]
fn a_lone_items_mark_doesnt_break_a_paragraph() {
    let lines = [row("持ち物には全部名前を書いてください特に", 40, 100), row("・印のものは必ず持ってきてください", 40, 164)];
    assert_eq!(vec!["持ち物には全部名前を書いてください特に・印のものは必ず持ってきてください"], texts(&lines));
    // Nor a list's mark of another kind near it
    let lines = [
        row("持ち物には全部名前を書いてください特に", 40, 100),
        row("・印のものは必ず持ってきてください", 40, 164),
        row("○晴れの日は外で遊ぶ", 40, 260),
        row("○雨の日は図書室で本を読む", 40, 324),
    ];
    assert_eq!(
        vec!["持ち物には全部名前を書いてください特に・印のものは必ず持ってきてください", "○晴れの日は外で遊ぶ", "○雨の日は図書室で本を読む"],
        texts(&lines)
    );
}

#[test]
fn a_note_is_a_block_of_its_own() {
    // Its wrapped row joins it
    let lines = [
        row("受付は午前十時から午後五時までです", 40, 100),
        row("※混雑時はお待ちいただく場合があります", 40, 164),
        row("ご了承ください。", 40, 228),
    ];
    assert_eq!(vec!["受付は午前十時から午後五時までです", "※混雑時はお待ちいただく場合がありますご了承ください。"], texts(&lines));
    // Once it ends a sentence, the row after it doesn't, unless it lines up with its text
    let lines = [row("※2申請書は窓口でも受け取れます。", 40, 100), row("米粉のパンは重い。", 40, 164)];
    assert_eq!(vec!["※2申請書は窓口でも受け取れます。", "米粉のパンは重い。"], texts(&lines));
    let lines = [row("※申請書は窓口でも受け取れます。", 40, 100), row("郵送もできます。", 80, 164)];
    assert_eq!(vec!["※申請書は窓口でも受け取れます。郵送もできます。"], texts(&lines));
    // A footnote's mark inside a row splits nothing
    let lines = [row("この制度は昨年始まった※1が利用者は", 40, 100), row("まだ少ない", 40, 164)];
    assert_eq!(vec!["この制度は昨年始まった※1が利用者はまだ少ない"], texts(&lines));
}

#[test]
fn columns_starting_with_a_mark_are_still_one_bubble() {
    let lines = [column("・明日は", 600, 100), column("・晴れるかな", 540, 100)];
    assert_eq!(vec!["・明日は・晴れるかな"], texts(&lines));
}
