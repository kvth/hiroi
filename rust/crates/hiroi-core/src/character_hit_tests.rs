use std::path::PathBuf;

use super::*;
use crate::saved::hiroi_webp;
use crate::screen_json;
use crate::screen_text::screen_text_reader;

/// One line's characters, `size` each, from (`x`, `y`)
fn line_sized(text: &str, x: f32, y: f32, size: f32) -> Vec<Option<BoxF>> {
    (0..text.chars().count())
        .map(|i| Some(BoxF::new(x + i as f32 * size, y, x + (i + 1) as f32 * size, y + size)))
        .collect()
}

fn line(text: &str, x: f32, y: f32) -> Vec<Option<BoxF>> {
    line_sized(text, x, y, 10.0)
}

#[test]
fn a_tap_finds_the_character_under_it() {
    let characters = line("吾輩は猫", 0.0, 0.0);
    assert_eq!(Some(2), at(&characters, 25.0, 5.0));
    // Between lines, the nearest within half a line; further off, none
    assert_eq!(Some(2), at(&characters, 25.0, 14.0));
    assert_eq!(None, at(&characters, 25.0, 30.0));
}

#[test]
fn a_handle_goes_between_the_characters_nearest() {
    let characters = [line("吾輩は猫", 0.0, 0.0), line("である", 0.0, 10.0)].concat();
    // Before or after the character it's on, by its middle
    assert_eq!(Some(2), boundary_at(&characters, 22.0, 5.0, false));
    assert_eq!(Some(3), boundary_at(&characters, 27.0, 5.0, false));
    // Below the second line (a handle hangs under it), its character still
    assert_eq!(Some(6), boundary_at(&characters, 17.0, 30.0, false));
    // Past either end of the text, its end
    assert_eq!(Some(0), boundary_at(&characters, -40.0, -20.0, false));
    assert_eq!(Some(7), boundary_at(&characters, 90.0, 25.0, false));
    // Right of the shorter second line, level with it: its end, not the first line's nearer 猫
    assert_eq!(Some(7), boundary_at(&characters, 45.0, 15.0, false));
    assert_eq!(None, boundary_at(&[None, None], 5.0, 5.0, false));
}

#[test]
fn a_handle_in_a_column_goes_by_its_middle_down_it() {
    let column: Vec<Option<BoxF>> = (0..3)
        .map(|i| Some(BoxF::new(0.0, i as f32 * 10.0, 10.0, (i + 1) as f32 * 10.0)))
        .collect();
    assert_eq!(Some(1), boundary_at(&column, 2.0, 13.0, true));
    assert_eq!(Some(2), boundary_at(&column, 2.0, 17.0, true));
    assert_eq!(Some(3), boundary_at(&column, 5.0, 40.0, true));
}

#[test]
fn a_character_in_the_whole_box_isnt_where_the_tap_is() {
    // 吾輩は<br>猫である: Chrome can't place the line break, and gives the paragraph's box
    let characters = [
        line("吾輩は", 0.0, 0.0),
        vec![Some(BoxF::new(0.0, 0.0, 50.0, 20.0))],
        line("猫である", 0.0, 10.0),
    ]
    .concat();
    assert_eq!(Some(4), at(&characters, 5.0, 15.0));
    assert_eq!(Some(6), at(&characters, 25.0, 15.0));
    assert_eq!(None, placed(&characters)[3]);
    // Characters in one place are kept: none holds another's
    let whole = Some(BoxF::new(0.0, 0.0, 50.0, 20.0));
    assert_eq!(vec![whole, whole], placed(&[whole, whole]));
    // A character with a zero-width one at its edge (Spotify's word joiners) keeps its place
    let joined = vec![
        Some(BoxF::new(0.0, 0.0, 10.0, 10.0)),
        Some(BoxF::new(10.0, 0.0, 10.0, 10.0)),
        Some(BoxF::new(10.0, 0.0, 20.0, 10.0)),
    ];
    assert_eq!(joined, placed(&joined));
}

/// A WebView's paragraph in two lines (captures/), where Chrome gave the space where the line
/// wraps the whole paragraph's box: a tap on これ in the second line found that space before.
#[test]
fn a_tap_on_a_wrapped_paragraphs_second_line() {
    let file = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/captures/2026-12-06_20-32-03_WebView-Shell.hiroi.webp"
    ));
    let entries = hiroi_webp::entries(&file).unwrap().unwrap();
    let tree: serde_json::Value = serde_json::from_slice(&entries["tree.json"]).unwrap();
    let blocks = screen_text_reader::boxes(&screen_text_reader::read(&screen_json::tree_from_json(&tree).unwrap()).blocks);
    let block = blocks.iter().find(|b| b.text.contains("書く。 b) これより前")).unwrap();
    let characters = block.characters.as_ref().unwrap();
    let text: Vec<char> = block.text.chars().collect();
    let needle: Vec<char> = "これより前".chars().collect();
    let kore = block.text_offset + text.windows(needle.len()).position(|w| w == needle.as_slice()).unwrap();
    let tap = characters[kore].unwrap();
    assert_eq!(Some(kore), at(characters, tap.center_x(), tap.center_y()));
    let mae = kore + "これより".chars().count();
    assert_eq!(
        Some(mae),
        at(characters, characters[mae].unwrap().center_x(), characters[mae].unwrap().center_y())
    );
}
