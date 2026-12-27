//! SavedScreenFixturesTest.kt: saved screens shared from the app (Saved screens → Share), in test
//! resources' captures/: Hiroi still reads each one's tree as it did when it was saved. A change to
//! reading screens that changes what one shows fails here; if the change is meant, save that
//! screen again.

use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde_json::Value;

use super::screen_text_reader;
use super::*;
use crate::saved::hiroi_webp;
use crate::screen_json;

/// HiroiWebpTest.LOSSLESS: 3 × 2 pixels of #0a141e, as libwebp writes them, lossless
const LOSSLESS: &str = "524946461e000000574542505650384c110000002f0240000007508a2ad4a3ff8188e87f0000";

fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

#[test]
fn reads_the_saved_screens_as_when_they_were_saved() {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/captures"));
    let Ok(listing) = fs::read_dir(&dir) else { return };
    let mut fixtures: Vec<PathBuf> = listing
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().ends_with(".hiroi.webp"))
        .collect();
    fixtures.sort_by_key(|p| p.file_name().unwrap().to_os_string());
    for fixture in fixtures {
        if let Err(message) = check(&fixture) {
            panic!("{message}");
        }
    }
}

#[test]
fn a_saved_screen_is_checked_against_its_tree() {
    let s = |t: &str| Some(t.to_string());
    let tree = RawScreen {
        windows: vec![RawWindow {
            window_type: RawWindow::TYPE_APPLICATION,
            active: true,
            title: s("Kindle"),
            package_name: s("com.amazon.kindle"),
            r#box: Box::new(0, 0, 1080, 2400),
            root: RawNode {
                class_name: s("android.widget.FrameLayout"),
                r#box: Box::new(0, 0, 1080, 2400),
                children: vec![
                    RawNode {
                        class_name: s("android.widget.TextView"),
                        text: s(" 吾輩は猫である。"),
                        r#box: Box::new(0, 100, 1080, 200),
                        ..Default::default()
                    },
                    RawNode {
                        class_name: s("android.widget.TextView"),
                        text: s("Menu"),
                        r#box: Box::new(0, 200, 1080, 300),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        }],
        accessibility_button_label: None,
    };
    let text = screen_text_reader::read(&tree);
    let mut blocks = screen_text_reader::boxes(&text.blocks);
    blocks.push(ScreenBlock {
        ocr: true,
        ..ScreenBlock::new("写真の字", Box::new(0, 500, 300, 600))
    });
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("hiroi-fixtures-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    let result = std::panic::catch_unwind(|| {
        assert_eq!(
            Ok(()),
            check(&saved(&dir.join("kindle.hiroi.webp"), &tree, &blocks, &text.source, &text.ignored))
        );
        let changed: Vec<ScreenBlock> = blocks
            .iter()
            .map(|b| {
                if b.ocr {
                    b.clone()
                } else {
                    ScreenBlock {
                        text: "我輩は猫である。".into(),
                        ..b.clone()
                    }
                }
            })
            .collect();
        assert!(
            check(&saved(
                &dir.join("changed.hiroi.webp"),
                &tree,
                &changed,
                &text.source,
                &text.ignored
            ))
            .is_err()
        );
        let elsewhere = ScreenSource {
            title: s("Other"),
            ..text.source.clone()
        };
        assert!(check(&saved(&dir.join("elsewhere.hiroi.webp"), &tree, &blocks, &elsewhere, &text.ignored)).is_err());
    });
    fs::remove_dir_all(&dir).unwrap();
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// A saved screen with just the files [check] reads, and a picture of a pixel
fn saved(file: &Path, tree: &RawScreen, blocks: &[ScreenBlock], source: &ScreenSource, ignored: &[Box]) -> PathBuf {
    let entries: IndexMap<String, Vec<u8>> = [
        ("tree.json", screen_json::tree_to_json(tree)),
        ("blocks.json", screen_json::blocks_to_json(blocks)),
        ("source.json", screen_json::source_to_json(source, ignored)),
    ]
    .into_iter()
    .map(|(name, json)| (name.to_string(), json.to_string().into_bytes()))
    .collect();
    let mut out = fs::File::create(file).unwrap();
    hiroi_webp::write(&hex(LOSSLESS), &entries, &mut out).unwrap();
    file.to_path_buf()
}

/// The app's boxes (OCR's aside), where the text is from and the areas left out, as `file`'s
/// tree reads now, are what it saved; those OCR checked, as it may have. Kotlin's AssertionError
/// is the Err.
fn check(file: &Path) -> Result<(), String> {
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    let entries = hiroi_webp::entries(file)
        .unwrap()
        .ok_or_else(|| format!("{name} has no saved screen in it"))?;
    let json = |entry: &str| -> Result<Value, String> {
        let bytes = entries.get(entry).ok_or_else(|| format!("{name} has no {entry}"))?;
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    };
    let text = screen_text_reader::read(&screen_json::tree_from_json(&json("tree.json")?).unwrap());
    let all: Vec<ScreenBlock> = screen_json::blocks_from_json(&json("blocks.json")?)
        .unwrap()
        .into_iter()
        .filter(|b| !b.ocr)
        .collect();
    let read = screen_text_reader::boxes(&text.blocks);
    // The app's boxes that don't say where their characters are were checked by OCR when the
    // screen was saved (OcrCheck): kept where it read them, as the part of them it read, or not at all
    let checked: Vec<&ScreenBlock> = read.iter().filter(|b| b.characters.is_none() && !all.contains(b)).collect();
    let saved: Vec<&ScreenBlock> = all
        .iter()
        .filter(|b| {
            !(!read.contains(b)
                && checked
                    .iter()
                    .any(|c| c.text.contains(b.text.as_str()) && b.bounds.intersects(&c.bounds)))
        })
        .collect();
    let now: Vec<&ScreenBlock> = read.iter().filter(|b| !checked.contains(b)).collect();
    // The texts first, which say more when they differ than whole boxes do
    let texts = |blocks: &[&ScreenBlock]| blocks.iter().map(|b| b.text.clone()).collect::<Vec<_>>();
    if texts(&saved) != texts(&now) {
        return Err(format!("{name}: the boxes' texts: {:?} != {:?}", texts(&saved), texts(&now)));
    }
    if saved != now {
        return Err(format!("{name}: the boxes: {saved:?} != {now:?}"));
    }
    let (source, ignored) = screen_json::source_from_json(&json("source.json")?).unwrap();
    if source != text.source {
        return Err(format!("{name}: where the text is from: {source:?} != {:?}", text.source));
    }
    if ignored != text.ignored {
        return Err(format!("{name}: the areas left out: {ignored:?} != {:?}", text.ignored));
    }
    Ok(())
}
