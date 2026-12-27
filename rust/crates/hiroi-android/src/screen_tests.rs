use std::path::PathBuf;

use hiroi_core::page_markup::PageLink;

use super::*;
use crate::test_support::TempDir;

fn b(left: i32, top: i32, right: i32, bottom: i32) -> Box {
    Box { left, top, right, bottom }
}

fn bf(left: f32, top: f32, right: f32, bottom: f32) -> Option<BoxF> {
    Some(BoxF { left, top, right, bottom })
}

/// A line of `text` from `left`, each char 40 px wide, `top` to `top` + 40
fn line(text: &str, left: i32, top: i32, ocr: bool) -> ScreenBlock {
    let n = text.chars().count() as i32;
    let characters = (0..n)
        .map(|i| bf((left + 40 * i) as f32, top as f32, (left + 40 * i + 40) as f32, (top + 40) as f32))
        .collect();
    ScreenBlock {
        characters: Some(characters),
        ocr,
        ..ScreenBlock::new(text, b(left, top, left + 40 * n, top + 40))
    }
}

fn captures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/captures")
}

const CAPTURE: &str = "2026-12-06_20-33-42_設定.hiroi.webp";

#[test]
fn boxes_cross_with_utf16_positions_and_their_look() {
    let mut block = line("𠮟る", 0, 0, true);
    block.look = Some(TextLook {
        ink: -16777216,
        background: -1,
        glyphs: vec![bf(1.0, 1.0, 39.0, 39.0), None],
        stroke: 2.5,
        outline: Some(-1),
        alternatives: vec![vec!["叱".into()], vec![]],
        ..Default::default()
    });
    block.links = vec![PageLink::new(1, 2, "https://example.com")];
    let v = blocks_json(std::slice::from_ref(&block));
    // 𠮟 is two UTF-16 units: its box and glyph twice, る's link at 2
    assert_eq!(3, v[0]["characters"].as_array().unwrap().len());
    assert_eq!(3, v[0]["look"]["glyphs"].as_array().unwrap().len());
    assert_eq!(json!([["叱"], ["叱"], []]), v[0]["look"]["alternatives"]);
    assert_eq!(json!([[2, 3, "https://example.com"]]), v[0]["links"]);
    assert_eq!(vec![block], blocks_of(&v).unwrap());
}

#[test]
fn a_saved_screens_tree_reads_as_core_reads_it() {
    let entries = hiroi_webp::entries(&captures().join(CAPTURE)).unwrap().unwrap();
    let tree: Value = serde_json::from_slice(&entries["tree.json"]).unwrap();
    let read = run("read", &tree).unwrap();
    let direct = screen_text_reader::read(&screen_json::tree_from_json(&tree).unwrap());
    assert!(!direct.blocks.is_empty());
    assert_eq!(direct.blocks, blocks_of(&read["blocks"]).unwrap());
    assert_eq!(screen_json::source_to_json(&direct.source, &direct.ignored), read["source"]);
    let boxes = blocks_of(&run("boxes", &read["blocks"]).unwrap()).unwrap();
    assert_eq!(screen_text_reader::boxes(&direct.blocks), boxes);
}

#[test]
fn tells_chromes_placeholders_and_the_assistants_source() {
    let same = json!([[0, 0, 10, 10], [0, 0, 10, 10]]);
    let placed = json!([[0, 0, 10, 10], [10, 0, 20, 10]]);
    assert_eq!(
        json!([true, false, false]),
        run("placeholders", &json!([same, placed, null])).unwrap()
    );
    let roots = json!([{
        "class": "android.widget.FrameLayout", "box": [0, 0, 1080, 2400], "children": [
            {"class": "android.view.ViewGroup", "id": "toolbar", "box": [0, 0, 1080, 200], "children": [
                {"class": "android.widget.TextView", "text": "吾輩は猫である", "box": [10, 10, 500, 100]}
            ]},
            {"class": "android.widget.ImageView", "box": [0, 300, 1080, 1200]}
        ]
    }]);
    let source = run("assistSource", &json!({"windowTitle": "com.example/.Main", "roots": roots})).unwrap();
    assert_eq!("吾輩は猫である", source["title"]);
    assert_eq!(json!([[0, 300, 1080, 1200]]), source["pictures"]);
}

#[test]
fn ocr_adds_only_the_text_the_app_hasnt() {
    let app = vec![line("今日は晴れ", 0, 0, false)];
    let lines = vec![
        // On the app's own text
        line("今日は晴れ", 0, 0, true),
        // Text in a picture
        line("明日は雨", 0, 400, true),
        // Under Android's accessibility button
        line("拡大", 900, 2000, true),
        // Not Japanese
        line("Hello", 0, 800, true),
    ];
    let ignored = [b(880, 1980, 1080, 2100)];
    let args = json!({
        "app": blocks_json(&app), "lines": blocks_json(&lines), "ignored": [[880, 1980, 1080, 2100]], "check": false,
    });
    let answer = run("scan", &args).unwrap();
    // Without the check, each app box as it is
    assert_eq!(json!([true]), answer["app"]);
    let added = blocks_of(&answer["added"]).unwrap();
    assert_eq!(scan(&app, &lines, &ignored, false).1, added);
    // An app box that says where its characters are stays as it is with the check too
    assert_eq!(vec![Kept::Same], scan(&app, &lines, &ignored, true).0);
    let texts: Vec<&str> = added.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(vec!["明日は雨"], texts);
}

#[test]
fn with_the_check_an_app_box_ocr_didnt_read_goes() {
    // Without characters, so OCR is asked; OCR read something else elsewhere
    let app = vec![ScreenBlock::new("見えない文字", b(0, 0, 240, 40))];
    let lines = vec![line("別の言葉です", 0, 400, true)];
    let (kept, added) = scan(&app, &lines, &[], true);
    assert_eq!(vec![Kept::Gone], kept);
    assert_eq!(1, added.len());
    // Its text read in its place keeps it, and isn't added again
    let read = vec![line("見えない文字", 0, 0, true)];
    let (kept, added) = scan(&app, &read, &[], true);
    assert_eq!(1, kept.len());
    assert_ne!(Kept::Gone, kept[0]);
    assert!(added.is_empty());
}

#[test]
fn ocr_adds_the_text_in_a_picture_the_app_describes() {
    let app = vec![ScreenBlock {
        description: true,
        ..ScreenBlock::new("写真の説明：秋の読書週間、図書館は夜九時まで", b(0, 0, 1080, 1080))
    }];
    let lines = vec![line("秋の読書週間", 100, 100, true), line("図書館は夜九時まで", 400, 800, true)];
    let (kept, added) = scan(&app, &lines, &[], true);
    assert_eq!(vec![Kept::Same], kept);
    assert_eq!(lines, added);
}

#[test]
fn compares_saved_boxes_with_now_by_index() {
    let saved = vec![
        line("同じ", 0, 0, false),
        line("前の", 0, 100, false),
        line("消えた", 0, 500, false),
    ];
    let now = vec![
        line("新しい", 0, 900, false),
        line("後の", 0, 100, false),
        line("同じ", 0, 0, false),
    ];
    let answer = run("compare", &json!({"saved": blocks_json(&saved), "now": blocks_json(&now)})).unwrap();
    assert_eq!(json!({"same": [2], "changed": [[1, 1]], "gone": [2], "added": [0]}), answer);
}

#[test]
fn steps_through_boxes_in_reading_order() {
    // Two vertical columns side by side are read right to left, then the line under them
    let items = json!([[100, 0, 140, 400, true], [200, 0, 240, 400, true], [0, 500, 400, 540, false]]);
    assert_eq!(json!(0), run("order", &json!({"items": items, "from": 1, "next": true})).unwrap());
    assert_eq!(json!(2), run("order", &json!({"items": items, "from": 0, "next": true})).unwrap());
    assert_eq!(
        Value::Null,
        run("order", &json!({"items": items, "from": 2, "next": true})).unwrap()
    );
}

#[test]
fn words_and_their_readings_in_utf16_after_a_non_bmp_char() {
    let segments = json!([[["𠮟", "しっ"], ["る", null]], [["、", null]], [["勉強", "べんきょう"]]]);
    let args = json!({"segments": segments, "known": [], "given": [], "step": {"word": [0, 3], "next": true}});
    let answer = run("words", &args).unwrap();
    assert_eq!(json!([[0, 2, "しっ"], [4, 6, "べんきょう"]]), answer["rubies"]);
    assert_eq!(json!([[0, 3], [4, 6]]), answer["words"]);
    assert_eq!(json!([4, 6]), answer["to"]);
    // A known word has no reading, nor text the page reads already
    let answer = run(
        "words",
        &json!({"segments": segments, "known": [[4, 6]], "given": [[0, 2, "しっ"]]}),
    )
    .unwrap();
    assert_eq!(json!([]), answer["rubies"]);
    assert!(answer.get("to").is_none());
}

#[test]
fn edits_say_where_each_char_went_in_utf16() {
    let boxes = json!([[0, 0, 10, 10], [0, 0, 10, 10], [10, 0, 20, 10], [20, 0, 30, 10]]);
    let args = json!({
        "old": "𠮟る猫", "new": "𠮟った猫",
        "places": [{"boxes": boxes, "vertical": false}],
        "unchanged": [[3, 4]], "spans": [[0, 4]], "offsets": [3],
    });
    let answer = run("edit", &args).unwrap();
    // 猫 (old 3) is new 4: its own place, unchanged
    assert_eq!(json!([[4, 5]]), answer["unchanged"]);
    assert_eq!(json!([4]), answer["offsets"]);
    assert_eq!(5, answer["places"][0].as_array().unwrap().len());
    assert_eq!(json!([20.0, 0.0, 30.0, 10.0]), answer["places"][0][4]);
    assert_eq!(5, answer["origins"].as_array().unwrap().len());
    assert_eq!(json!(0), answer["origins"][0]);
    assert_eq!(json!(3), answer["origins"][4]);
    assert_eq!(Value::Bool(true), answer["kept"][4]);
}

#[test]
fn colours_and_inpaints_pictures() {
    // Black text on white: a black square in the middle
    let (w, h) = (20, 20);
    let mut pixels = vec![-1i32; (w * h) as usize];
    for y in 8..12 {
        for x in 8..12 {
            pixels[(y * w + x) as usize] = -16777216;
        }
    }
    let PixelsAnswer::Json(colors) = super::pixels("textColors", &Value::Null, w, h, pixels.clone()).unwrap() else {
        panic!()
    };
    assert_eq!(json!([-16777216, -1]), colors);
    let args = json!({"left": 100, "top": 100, "glyphs": [[108, 108, 112, 112]], "angle": 0, "margin": 1});
    let PixelsAnswer::Pixels(filled) = super::pixels("inpaint", &args, w, h, pixels).unwrap() else {
        panic!()
    };
    assert_eq!(-1, filled[(10 * w + 10) as usize]);
    // Outside the glyph's hole: transparent
    assert_eq!(0, filled[0]);
    assert!(super::pixels("blur", &Value::Null, w, h, vec![0; 400]).is_err());
}

#[test]
fn writes_and_reads_a_saved_screens_file() {
    let temp = TempDir::new();
    let file = temp.0.join("a.hiroi.webp");
    let image = webp_image(&std::fs::read(captures().join(CAPTURE)).unwrap());
    let entries = json!({"capture.json": "{\"format\":1}", "blocks.json": "[]"});
    let args = json!({"file": file.to_str().unwrap(), "entries": entries});
    assert_eq!(Value::Null, saved("write", &args, &image).unwrap());
    assert_eq!(entries, saved("entries", &json!({"file": file.to_str().unwrap()}), &[]).unwrap());
    // A picture alone has none
    let picture = temp.0.join("p.webp");
    std::fs::write(&picture, &image).unwrap();
    assert_eq!(
        Value::Null,
        saved("entries", &json!({"file": picture.to_str().unwrap()}), &[]).unwrap()
    );
}

/// A WebP of a saved screen's picture alone: its image chunk in a RIFF of its own
fn webp_image(saved: &[u8]) -> Vec<u8> {
    let mut at = 12;
    while at + 8 <= saved.len() {
        let size = u32::from_le_bytes(saved[at + 4..at + 8].try_into().unwrap()) as usize;
        if &saved[at..at + 4] == b"VP8L" || &saved[at..at + 4] == b"VP8 " {
            let chunk = &saved[at..at + 8 + size + (size & 1)];
            let mut out = b"RIFF".to_vec();
            out.extend(((4 + chunk.len()) as u32).to_le_bytes());
            out.extend(b"WEBP");
            out.extend(chunk);
            return out;
        }
        at += 8 + size + (size & 1);
    }
    panic!("no image chunk")
}
