use super::*;
use hiroi_core::screen_source::Box as PixelBox;

/// `text` in a row from (`x`, `y`), 40 pixels a character
fn row(text: &str, x: i32, y: i32, offset: usize, look: bool) -> ScreenBlock {
    let length = text.chars().count();
    let boxes = (0..length).map(|i| Some(BoxF::new(x as f32 + i as f32 * 40.0, y as f32, x as f32 + (i + 1) as f32 * 40.0, y as f32 + 40.0)));
    let characters: Vec<Option<BoxF>> = std::iter::repeat_n(None, offset).chain(boxes).collect();
    ScreenBlock {
        characters: Some(characters.clone()),
        text_offset: offset,
        ocr: true,
        look: look.then(|| TextLook {
            ink: 0xFF000000_u32 as i32,
            background: 0xFFFFFFFF_u32 as i32,
            glyphs: characters,
            ..TextLook::default()
        }),
        ..ScreenBlock::new(text, PixelBox::new(x, y, x + length as i32 * 40, y + 40))
    }
}

#[test]
fn the_second_blocks_text_goes_after_the_firsts_with_their_characters() {
    let joined = join(&row("届かな", 0, 0, 0, false), &row("かった", 0, 100, 0, false));
    assert_eq!("届かなかった", joined.text);
    assert_eq!(PixelBox::new(0, 0, 120, 140), joined.bounds);
    assert_eq!(0, joined.text_offset);
    assert_eq!(Some(BoxF::new(0.0, 100.0, 40.0, 140.0)), joined.characters.as_ref().unwrap()[3]);
    assert!(joined.ocr);
}

#[test]
fn a_blocks_own_text_is_taken_not_the_source_text_before_it() {
    // The second's characters start 2 into its source text
    let joined = join(&row("今日は", 0, 0, 0, false), &row("晴れ", 200, 0, 2, false));
    assert_eq!("今日は晴れ", joined.text);
    assert_eq!(5, joined.characters.as_ref().unwrap().len());
    assert_eq!(Some(BoxF::new(200.0, 0.0, 240.0, 40.0)), joined.characters.as_ref().unwrap()[3]);
}

#[test]
fn latin_words_get_a_space_between_them_and_japanese_none() {
    assert_eq!("Hello world", join(&row("Hello", 0, 0, 0, false), &row("world", 0, 50, 0, false)).text);
    let joined = join(&row("Hello", 0, 0, 0, false), &row("世界", 0, 50, 0, false));
    assert_eq!("Hello世界", joined.text);
    let spaced = join(&row("abc", 0, 0, 0, false), &row("def", 0, 50, 0, false));
    assert_eq!(None, spaced.characters.as_ref().unwrap()[3]);
}

#[test]
fn furigana_and_ocrs_look_go_with_their_characters() {
    let second = ScreenBlock {
        rubies: vec![Ruby::new(0, 2, "かんじ")],
        ..row("漢字", 0, 50, 0, false)
    };
    let joined = join(&row("この", 0, 0, 0, false), &second);
    assert_eq!(vec![Ruby::new(2, 4, "かんじ")], joined.rubies);
    let looked = join(&row("この", 0, 0, 0, true), &row("漢字", 0, 50, 0, true));
    assert_eq!(4, looked.look.unwrap().glyphs.len());
    assert!(join(&row("この", 0, 0, 0, true), &row("漢字", 0, 50, 0, false)).look.is_none());
}

#[test]
fn parts_that_touch_are_one_group_and_bubbles_apart_their_own() {
    // Two lines of a paragraph, nearly touching; a speech bubble far off
    let parts = [BoxF::new(0.0, 0.0, 400.0, 40.0), BoxF::new(0.0, 50.0, 300.0, 90.0), BoxF::new(800.0, 0.0, 840.0, 200.0)];
    assert_eq!(vec![vec![0, 1], vec![2]], groups(&parts));
    assert_eq!(vec![vec![0], vec![1]], groups(&[BoxF::new(0.0, 0.0, 40.0, 200.0), BoxF::new(300.0, 0.0, 340.0, 200.0)]));
}
