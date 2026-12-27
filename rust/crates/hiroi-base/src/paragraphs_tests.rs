use super::*;
use crate::screen_text::screen_text_reader;

/// `text` as a TextView at `top` lays it out: a row per line, a character `size` square each,
/// a line break where the whole view is, as Chrome has it; `shown` says which rows are on
/// screen, the others without positions, as a TextView leaves those scrolled out of sight.
fn view_with(text: &str, top: i32, size: i32, shown: impl Fn(i32) -> bool) -> ScreenBlock {
    let b = Box::new(0, top, 1080, top + (text.chars().filter(|&c| c == '\n').count() as i32 + 1) * size);
    let mut row = 0;
    let mut column = 0;
    let characters = text
        .chars()
        .map(|c| {
            if c == '\n' {
                row += 1;
                column = 0;
                Some(b.to_box_f())
            } else {
                let x = (column * size) as f32;
                column += 1;
                let y = (top + row * size) as f32;
                shown(row).then_some(BoxF::new(x, y, x + size as f32, y + size as f32))
            }
        })
        .collect();
    ScreenBlock {
        characters: Some(characters),
        ..ScreenBlock::new(text, b)
    }
}

fn view(text: &str) -> ScreenBlock {
    view_with(text, 100, 40, |_| true)
}

fn texts(block: ScreenBlock) -> Vec<String> {
    screen_text_reader::boxes(&[block]).into_iter().map(|b| b.text).collect()
}

#[test]
fn splits_at_an_empty_line() {
    let boxes = screen_text_reader::boxes(&[view("今日は晴れ。\n明日も晴れ。\n\n　\n来週は雨だ。")]);
    assert_eq!(
        vec!["今日は晴れ。\n明日も晴れ。", "来週は雨だ。"],
        boxes.iter().map(|b| b.text.as_str()).collect::<Vec<_>>()
    );
    // Each around its own characters, which it knows from its first
    assert_eq!(Box::new(0, 100, 240, 180), boxes[0].bounds);
    assert_eq!(Box::new(0, 260, 240, 300), boxes[1].bounds);
    assert_eq!(Some(BoxF::new(0.0, 260.0, 40.0, 300.0)), boxes[1].characters.as_ref().unwrap()[0]);
    assert_eq!(0, boxes[1].text_offset);
    assert_eq!(6, boxes[1].characters.as_ref().unwrap().len());
}

#[test]
fn splits_at_a_line_indented_with_a_full_width_space() {
    let novel = "　朝が来た。\n　彼は窓を開けて、\n外を見た。\n　雨だった。";
    assert_eq!(vec!["朝が来た。", "彼は窓を開けて、\n外を見た。", "雨だった。"], texts(view(novel)));
}

#[test]
fn splits_at_dialogue_on_a_line_of_its_own_in_a_long_text() {
    let novel = "彼は振り向いた。\n「行こう」\n「うん」\n二人は歩き出した。";
    assert_eq!(
        vec!["彼は振り向いた。", "「行こう」", "「うん」", "二人は歩き出した。"],
        texts(view(novel))
    );
    // Only after a sentence's end: 言った runs on into its quote
    assert_eq!(
        vec!["彼は振り向いて言った\n「行こう」", "「うん」"],
        texts(view("彼は振り向いて言った\n「行こう」\n「うん」"))
    );
}

#[test]
fn keeps_a_subtitles_lines_together() {
    assert_eq!(vec!["「行くぞ」\n「うん」"], texts(view("「行くぞ」\n「うん」")));
    assert_eq!(vec!["ログインして\nください"], texts(view("ログインして\nください")));
    assert_eq!(
        vec!["今日は晴れ。\n明日も晴れ。\n来週は雨だ。"],
        texts(view("今日は晴れ。\n明日も晴れ。\n来週は雨だ。"))
    );
}

#[test]
fn splits_a_list_into_its_items() {
    let notice = "注意事項：\n・遅刻しないこと\n・弁当を持参\nすること\n・雨天中止";
    assert_eq!(
        vec!["注意事項：", "・遅刻しないこと", "・弁当を持参\nすること", "・雨天中止"],
        texts(view(notice))
    );
    assert_eq!(
        vec!["手順", "1. 開く", "2）閉じる", "(3) 戻る"],
        texts(view("手順\n1. 開く\n2）閉じる\n(3) 戻る"))
    );
    assert_eq!(vec!["①開く", "②閉じる"], texts(view("①開く\n②閉じる")));
    // One item isn't a list, and 1.5倍 is a number
    assert_eq!(vec!["料金は\n※税込み"], texts(view("料金は\n※税込み")));
    assert_eq!(vec!["速さが\n1.5倍に\n2.5倍に"], texts(view("速さが\n1.5倍に\n2.5倍に")));
}

#[test]
fn leaves_out_a_paragraph_not_on_screen() {
    // The first two rows scrolled out of sight
    let scrolled = view_with("昨日は雨。\n\n今日は晴れ。\n\n明日も晴れ。", 100, 40, |row| {
        row >= 2
    });
    assert_eq!(vec!["今日は晴れ。", "明日も晴れ。"], texts(scrolled));
}

#[test]
fn leaves_out_a_paragraph_without_japanese() {
    assert_eq!(vec!["今日は晴れ。"], texts(view("今日は晴れ。\n\nIt's sunny today.")));
}

#[test]
fn keeps_what_cant_be_split() {
    let text = "今日は晴れ。\n\n来週は雨だ。";
    // Without character positions
    assert_eq!(vec![text], texts(ScreenBlock::new(text, Box::new(0, 0, 500, 200))));
    // The field being typed in, and a box OCR read
    assert_eq!(
        vec![text],
        texts(ScreenBlock {
            cursor: Some(2),
            ..view(text)
        })
    );
    assert_eq!(vec![text], texts(ScreenBlock { ocr: true, ..view(text) }));
}

#[test]
fn takes_the_selection_furigana_and_links_along() {
    let text = " 今日は晴れ。\n\n来週は雨だ。";
    let block = ScreenBlock {
        selection: Some(9..=10),
        rubies: vec![Ruby::new(1, 3, "きょう"), Ruby::new(9, 11, "らいしゅう")],
        links: vec![PageLink::new(4, 12, "https://example.com")],
        ..view(text)
    };
    let boxes = screen_text_reader::boxes(&[block]);
    let (first, second) = (&boxes[0], &boxes[1]);
    assert_eq!(None, first.selection);
    assert_eq!(Some(0..=1), second.selection);
    assert_eq!(vec![Ruby::new(0, 2, "きょう")], first.rubies);
    assert_eq!(vec![Ruby::new(0, 2, "らいしゅう")], second.rubies);
    // A link over the break is in both, each its part
    assert_eq!(vec![PageLink::new(3, 6, "https://example.com")], first.links);
    assert_eq!(vec![PageLink::new(0, 3, "https://example.com")], second.links);
}

#[test]
fn a_container_repeating_the_text_is_still_left_out() {
    let text = "今日は晴れ。\n\n来週は雨だ。";
    let container = ScreenBlock::new(text, Box::new(0, 0, 1080, 400));
    assert_eq!(
        vec!["今日は晴れ。", "来週は雨だ。"],
        screen_text_reader::boxes(&[container, view(text)])
            .into_iter()
            .map(|b| b.text)
            .collect::<Vec<_>>()
    );
}
