//! MokuroReaderTest.kt: the page of manga drawn for the tests (scripts/make-test-manga.py), read
//! by mokuro (mokuro/snow.mokuro), in mokuro's reader (reader.mokuro.app) with *Always show OCR*
//! on, saved with Hiroi (captures/): each of mokuro's blocks is one box, its lines joined in
//! order, even the bubble whose columns are a character apart.

use std::path::PathBuf;

use serde_json::Value;

use super::screen_text_reader;
use super::*;
use crate::saved::hiroi_webp;
use crate::screen_json;

const RESOURCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata");
const PAGE: &str = "2026-12-07_21-30-04_WebView-Shell";

/// Without punctuation, which the reader writes its own way (．．． as …)
fn letters(text: &str) -> String {
    text.chars().filter(|&c| is_letter_or_digit(c)).collect()
}

#[test]
fn each_of_mokuros_blocks_is_one_box() {
    let mokuro: Value = serde_json::from_str(&std::fs::read_to_string(format!("{RESOURCES}/mokuro/snow.mokuro")).unwrap()).unwrap();
    let blocks = mokuro["pages"][0]["blocks"].as_array().unwrap();
    let mut expected: Vec<String> = blocks
        .iter()
        .map(|b| {
            letters(
                &b["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| l.as_str().unwrap())
                    .collect::<String>(),
            )
        })
        .collect();
    let file = PathBuf::from(format!("{RESOURCES}/captures/{PAGE}.hiroi.webp"));
    let entries = hiroi_webp::entries(&file).unwrap().unwrap();
    let tree: Value = serde_json::from_slice(&entries["tree.json"]).unwrap();
    let text = screen_text_reader::read(&screen_json::tree_from_json(&tree).unwrap());
    let mut boxes: Vec<String> = screen_text_reader::boxes(&text.blocks).iter().map(|b| letters(&b.text)).collect();
    expected.sort();
    boxes.sort();
    assert_eq!(expected, boxes);
}
