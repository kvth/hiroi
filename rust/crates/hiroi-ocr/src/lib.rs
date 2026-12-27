//! Hiroi's core, OCR: PaddleOCR's pipeline (tract or ONNX Runtime), OCR's blocks and checks,
//! handwriting. Over hiroi-base, beside hiroi-dictionary; hiroi-core re-exports it.

// hiroi-base's modules, at the paths they have in hiroi-core
use hiroi_base::{java_hash, paragraphs, screen_source, screen_text, text_index};

// hiroi-base's modules the tests use
#[cfg(test)]
use hiroi_base::{ruby, saved, screen_json};

pub mod japanese;
pub mod ocr;

pub mod ocr_blocks;
pub mod ocr_check;
