//! The screen's text as the overlay reads it (Kotlin's ScreenCapture, ScreenOcr, SavedScreens,
//! LookupActivity, TextBlock): the accessibility tree read into boxes, OCR's lines checked against
//! the app's and put together, a saved screen's boxes compared with now's, reading order, words,
//! text edited by hand, and saved screens' files. Boxes cross as saved screens' blocks.json has
//! them (core's screen_json: positions in UTF-16 units) with how OCR's text looks (`look`) beside.

use std::collections::HashSet;
use std::ops::RangeInclusive;
use std::path::Path;

use hiroi_core::anki::furigana::Segment;
use hiroi_core::box_comparison::BoxComparison;
use hiroi_core::ocr::paddle_ocr::Picture;
use hiroi_core::ocr::{inpaint, paddle_ocr};
use hiroi_core::ruby::Ruby;
use hiroi_core::saved::hiroi_webp;
use hiroi_core::screen_json;
use hiroi_core::screen_source::{Box, BoxF, ScreenSourceCollector, SourceNode};
use hiroi_core::screen_text::{ScreenBlock, TextLook, screen_text_reader};
use hiroi_core::screen_words::ScreenWords;
use hiroi_core::text_edit::TextEdit;
use hiroi_core::text_index::Utf16Indices;
use hiroi_core::{ocr_blocks, ocr_check, paragraphs, reading_order};
use indexmap::IndexMap;
use jni::objects::{JClass, JIntArray, JString};
use jni::sys::jint;
use jni::{Env, EnvUnowned};
use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::{Error, Thrown};

fn failed(e: impl ToString) -> Error {
    Error::Failed(e.to_string())
}

// ---- Boxes as JSON ------------------------------------------------------------------------------

/// Positions in a block's source text: `offset` chars before `text`, taken as in the BMP (as
/// screen_json's), for what's indexed as its characters are (a look's glyphs and alternatives)
struct Source {
    offset: usize,
    text: Utf16Indices,
}

impl Source {
    fn of(block: &ScreenBlock) -> Source {
        Source {
            offset: block.text_offset,
            text: Utf16Indices::new(&block.text),
        }
    }

    fn per_utf16_unit<T: Clone>(&self, items: &[T]) -> Vec<T> {
        let n = self.offset.min(items.len());
        let mut out = items[..n].to_vec();
        out.extend(self.text.per_utf16_unit(&items[n..]));
        out
    }

    fn per_char<T: Clone>(&self, items: &[T]) -> Vec<T> {
        let n = self.offset.min(items.len());
        let mut out = items[..n].to_vec();
        out.extend(self.text.per_char(&items[n..]));
        out
    }
}

fn float(x: f32) -> Value {
    // As screen_json writes them: the float's shortest text, not the f64 it widens to
    x.to_string().parse::<f64>().map_or(Value::Null, Value::from)
}

fn box_f_json(b: &Option<BoxF>) -> Value {
    b.as_ref().map_or(Value::Null, |b| {
        json!([float(b.left), float(b.top), float(b.right), float(b.bottom)])
    })
}

fn box_f(v: &Value) -> Option<BoxF> {
    let a = v.as_array()?;
    let n = |i: usize| a.get(i).and_then(Value::as_f64).map(|x| x as f32);
    Some(BoxF {
        left: n(0)?,
        top: n(1)?,
        right: n(2)?,
        bottom: n(3)?,
    })
}

fn box_of(v: &Value) -> Option<Box> {
    let a = v.as_array()?;
    let n = |i: usize| a.get(i).and_then(Value::as_i64).map(|x| x as i32);
    Some(Box {
        left: n(0)?,
        top: n(1)?,
        right: n(2)?,
        bottom: n(3)?,
    })
}

/// Kotlin's `TextLook` by its fields' names, glyphs and alternatives one per UTF-16 unit
fn look_json(look: &TextLook, source: &Source) -> Value {
    json!({
        "ink": look.ink,
        "background": look.background,
        "glyphs": source.per_utf16_unit(&look.glyphs).iter().map(box_f_json).collect::<Vec<_>>(),
        "stroke": float(look.stroke),
        "outline": look.outline,
        "outlineWidth": float(look.outline_width),
        "angle": float(look.angle),
        "shadow": look.shadow,
        "alternatives": source.per_utf16_unit(&look.alternatives),
    })
}

fn look_of(v: &Value, source: &Source) -> Option<TextLook> {
    let o = v.as_object()?;
    let f = |key: &str| o.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let color = |key: &str| o.get(key).and_then(Value::as_i64).map(|c| c as i32);
    let glyphs: Vec<Option<BoxF>> = o
        .get("glyphs")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(box_f).collect())
        .unwrap_or_default();
    let alternatives: Vec<Vec<String>> = o
        .get("alternatives")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(strings).collect())
        .unwrap_or_default();
    Some(TextLook {
        ink: color("ink")?,
        background: color("background")?,
        glyphs: source.per_char(&glyphs),
        stroke: f("stroke"),
        outline: color("outline"),
        outline_width: f("outlineWidth"),
        angle: f("angle"),
        shadow: color("shadow"),
        alternatives: source.per_char(&alternatives),
    })
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// Boxes as Kotlin's TextBlocks cross: blocks.json's, with `look`
pub(crate) fn blocks_json(blocks: &[ScreenBlock]) -> Value {
    let mut all = screen_json::blocks_to_json(blocks);
    if let Some(items) = all.as_array_mut() {
        for (item, block) in items.iter_mut().zip(blocks) {
            if let (Some(o), Some(look)) = (item.as_object_mut(), &block.look) {
                o.insert("look".into(), look_json(look, &Source::of(block)));
            }
        }
    }
    all
}

pub(crate) fn blocks_of(v: &Value) -> Result<Vec<ScreenBlock>, Error> {
    let mut blocks = screen_json::blocks_from_json(v).map_err(failed)?;
    if let Some(items) = v.as_array() {
        for (item, block) in items.iter().zip(blocks.iter_mut()) {
            if let Some(look) = item.get("look") {
                block.look = look_of(look, &Source::of(block));
            }
        }
    }
    Ok(blocks)
}

fn blocks_at(v: &Value, key: &str) -> Result<Vec<ScreenBlock>, Error> {
    match v.get(key) {
        Some(blocks) if !blocks.is_null() => blocks_of(blocks),
        _ => Ok(Vec::new()),
    }
}

// ---- What Kotlin asks -----------------------------------------------------------------------------

/// Does what `kind` says with `args` (JSON); its answer as JSON:
/// - "read" (a tree.json): `{blocks, source}`, the views' text as read (source.json's source, with its `ignored`)
/// - "boxes" (blocks): the boxes the overlay shows of them
/// - "placeholders" (`[characters…]`, each a view's boxes or null): whether each is Chrome's before it has them
/// - "assistSource" `{windowTitle, roots}` (the assistant's views, nested in `children`): source.json's source
/// - "scan" `{app, lines, ignored, check}`: `{app, added}`, what became of each app box (true: kept
///   as it is, null: gone, else its paragraphs) and the boxes OCR adds ([scan])
/// - "group" (OCR's lines): the blocks they're lines of
/// - "compare" `{saved, now}`: `{same: [now…], changed: [[saved, now]…], gone: [saved…], added: [now…]}`, as indices
/// - "order" `{items: [[left, top, right, bottom, vertical]…], from, next}`: the index of the box after (before) `from` in reading order, or null
/// - "words" `{segments, known, given}`: `{rubies: [[start, end, reading]…], words: [[start, end]…]}`;
///   with `step` `{word, next}`: `{to}` too, the word after (before) `word` `[start, end]` or null
/// - "edit" `{old, new, places: [{boxes, vertical}…], unchanged: [[start, end]…], spans: […], offsets: […]}`:
///   the same with each answered ([TextEdit]), and `origins` and `kept` of every char of `new`
///
/// Positions in text are UTF-16 units.
pub(crate) fn run(kind: &str, args: &Value) -> Result<Value, Error> {
    Ok(match kind {
        "read" => {
            let tree = screen_json::tree_from_json(args).map_err(failed)?;
            let text = screen_text_reader::read(&tree);
            json!({
                "blocks": blocks_json(&text.blocks),
                "source": screen_json::source_to_json(&text.source, &text.ignored),
            })
        }
        "boxes" => blocks_json(&screen_text_reader::boxes(&blocks_of(args)?)),
        "placeholders" => Value::Array(
            args.as_array()
                .map(|all| {
                    all.iter()
                        .map(|c| {
                            let boxes: Option<Vec<Option<BoxF>>> = c.as_array().map(|a| a.iter().map(box_f).collect());
                            Value::Bool(screen_text_reader::placeholder(boxes.as_deref()))
                        })
                        .collect()
                })
                .unwrap_or_default(),
        ),
        "assistSource" => {
            let mut collector = ScreenSourceCollector::new();
            if let Some(roots) = args["roots"].as_array() {
                for root in roots {
                    visit(&mut collector, root, false);
                }
            }
            let source = collector.result(args["windowTitle"].as_str());
            screen_json::source_to_json(&source, &[])
        }
        "scan" => {
            let ignored: Vec<Box> = args["ignored"]
                .as_array()
                .map(|a| a.iter().filter_map(box_of).collect())
                .unwrap_or_default();
            let (app, added) = scan(
                &blocks_at(args, "app")?,
                &blocks_at(args, "lines")?,
                &ignored,
                args["check"].as_bool() == Some(true),
            );
            // Each app box: kept as it is (true, so Kotlin keeps its own), gone (null), or its paragraphs
            let app: Vec<Value> = app
                .iter()
                .map(|kept| match kept {
                    Kept::Same => Value::Bool(true),
                    Kept::Gone => Value::Null,
                    Kept::Split(blocks) => blocks_json(blocks),
                })
                .collect();
            json!({ "app": app, "added": blocks_json(&added) })
        }
        "group" => blocks_json(&ocr_blocks::group(&blocks_of(args)?)),
        "compare" => compare(&blocks_at(args, "saved")?, &blocks_at(args, "now")?),
        "order" => {
            let items: Vec<reading_order::Item> = args["items"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|i| Some(reading_order::Item::new(box_of(i)?, i.get(4)?.as_bool()?)))
                        .collect()
                })
                .unwrap_or_default();
            let from = args["from"].as_u64().ok_or_else(|| failed("order: no from"))? as usize;
            json!(reading_order::step(&items, from, args["next"].as_bool() == Some(true)))
        }
        "words" => words(args),
        "edit" => edit(args),
        _ => return Err(failed(format!("no such call: {kind}"))),
    })
}

/// The assistant's view `node` and those in it, as AssistStructureCapture walks them
fn visit(collector: &mut ScreenSourceCollector, node: &Value, in_toolbar: bool) {
    let text = |key: &str| node.get(key).and_then(Value::as_str).map(str::to_string);
    let view = SourceNode {
        class_name: text("class"),
        view_id: text("id"),
        text: text("text"),
        description: text("description"),
        state: None,
        r#box: node.get("box").and_then(box_of).unwrap_or_default(),
        editable: node["editable"].as_bool() == Some(true),
        hint: false,
    };
    let toolbar = in_toolbar || collector.toolbar(&view);
    collector.visit(&view, toolbar);
    if let Some(children) = node["children"].as_array() {
        for child in children {
            visit(collector, child, toolbar);
        }
    }
}

/// Android's `Rect.centerX()`/`centerY()`
fn center(b: &Box) -> (i32, i32) {
    ((b.left + b.right) >> 1, (b.top + b.bottom) >> 1)
}

/// Kotlin's ScreenOcr.scan once OCR has read the screen: OCR's `lines` outside the areas left out
/// (`ignored`); with `check`, the app's boxes that don't say where their characters are kept only
/// if OCR read their text there ([ocr_check::check]), one OCR placed the characters of a box per
/// paragraph ([paragraphs::split]). The lines added are Japanese, not text the app has
/// ([duplicates], [ocr_check::spelled_out]), not furigana ([ocr_check::is_furigana]) nor a symbol
/// read as kana ([ocr_check::is_misread_symbol]); a picture's description doesn't have the text in
/// it (`ScreenBlock::description`), as it doesn't say where that is. Put together into blocks ([ocr_blocks::group]).
/// What became of each of the app's boxes, and the blocks added.
pub(crate) fn scan(app: &[ScreenBlock], lines: &[ScreenBlock], ignored: &[Box], check: bool) -> (Vec<Kept>, Vec<ScreenBlock>) {
    let lines: Vec<ScreenBlock> = lines
        .iter()
        .filter(|line| {
            let (x, y) = center(&line.bounds);
            !ignored.iter().any(|area| area.contains_point(x, y))
        })
        .cloned()
        .collect();
    let mut kept: Vec<Kept> = app.iter().map(|_| Kept::Same).collect();
    let mut used = HashSet::new();
    if check {
        let checked = ocr_check::check(app, &lines);
        kept = app
            .iter()
            .zip(checked.boxes)
            .map(|(block, checked)| match checked {
                None => Kept::Gone,
                Some(b) if b == *block => Kept::Same,
                // A box OCR placed the characters of (a note scrolled through) is split into its paragraphs
                Some(b) => Kept::Split(paragraphs::split(&b)),
            })
            .collect();
        used = checked.used.into_iter().collect();
    }
    let app: Vec<ScreenBlock> = app
        .iter()
        .zip(&kept)
        .flat_map(|(block, kept)| match kept {
            Kept::Same => vec![block.clone()],
            Kept::Gone => Vec::new(),
            Kept::Split(blocks) => blocks.clone(),
        })
        .collect();
    // What's in a picture is OCR's to say where, whatever its description says
    let app: Vec<ScreenBlock> = app.into_iter().filter(|b| !b.description).collect();
    let mut others = app.clone();
    others.extend(lines.iter().cloned());
    let added: Vec<ScreenBlock> = lines
        .iter()
        .enumerate()
        .filter(|(i, line)| {
            !used.contains(i)
                && line.has_japanese()
                && !ocr_check::is_misread_symbol(line)
                && !duplicates(line, &app)
                && !ocr_check::spelled_out(line, &app)
                && !ocr_check::is_furigana(line, &others)
        })
        .map(|(_, line)| line.clone())
        .collect();
    (kept, ocr_blocks::group(&added))
}

/// What OCR's check made of an app box
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kept {
    Same,
    Gone,
    /// Its paragraphs, OCR having placed its characters
    Split(Vec<ScreenBlock>),
}

/// Without spaces, and full-width forms as their usual ones (！ as !, ５ as 5), as OCR often reads them
fn compact(text: &str) -> String {
    text.nfkc().filter(|c| !c.is_whitespace()).collect()
}

/// How far `a` and `b` overlap, Android's `Rect.setIntersect`: None if they don't
fn intersection(a: &Box, b: &Box) -> Option<Box> {
    let i = Box {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    (i.left < i.right && i.top < i.bottom).then_some(i)
}

/// Whether `block` (from OCR) repeats text the app already provides: it mostly lies inside an app
/// box that has the same text, or on the app's own characters (Kotlin's ScreenOcr.duplicates)
fn duplicates(block: &ScreenBlock, app: &[ScreenBlock]) -> bool {
    let area = block.bounds.width() as i64 * block.bounds.height() as i64;
    if area <= 0 {
        return true;
    }
    let text = compact(&block.text);
    app.iter().any(|other| {
        intersection(&block.bounds, &other.bounds).is_some_and(|o| o.width() as i64 * o.height() as i64 * 2 >= area) && {
            let other = compact(&other.text);
            other.contains(&text) || text.contains(&other)
        }
    }) || covered_by_app_characters(block, &text, app)
}

/// How many of the app's characters must lie in an OCR line, of its letters, for it to be the app's
const COVERED: f64 = 0.8;

/// Whether the app drew most of the line itself: nearly as many of the app's characters lie inside
/// it as it has letters, though in several boxes; only letters count
fn covered_by_app_characters(block: &ScreenBlock, text: &str, app: &[ScreenBlock]) -> bool {
    if text.is_empty() {
        return true;
    }
    let mut there = 0usize;
    for other in app {
        let Some(characters) = &other.characters else { continue };
        if !block.bounds.intersects(&other.bounds) {
            continue;
        }
        for (i, c) in other.text.chars().enumerate() {
            if c.is_whitespace() {
                continue;
            }
            let Some(Some(b)) = characters.get(other.text_offset + i) else {
                continue;
            };
            if block.bounds.contains_point(b.center_x() as i32, b.center_y() as i32) {
                there += 1;
            }
        }
    }
    there > 0 && there as f64 >= text.chars().filter(|c| c.is_alphanumeric()).count() as f64 * COVERED
}

/// The index in `all` of each of `found` (clones of some of them), each index once
fn indices(all: &[ScreenBlock], found: &[&ScreenBlock], taken: &mut HashSet<usize>) -> Vec<usize> {
    found
        .iter()
        .filter_map(|f| {
            let i = (0..all.len()).find(|i| !taken.contains(i) && all[*i] == **f)?;
            taken.insert(i);
            Some(i)
        })
        .collect()
}

fn compare(saved: &[ScreenBlock], now: &[ScreenBlock]) -> Value {
    let c = BoxComparison::of(saved, now);
    let (mut saved_taken, mut now_taken) = (HashSet::new(), HashSet::new());
    let same = indices(now, &c.same.iter().collect::<Vec<_>>(), &mut now_taken);
    let changed_saved = indices(saved, &c.changed.iter().map(|(s, _)| s).collect::<Vec<_>>(), &mut saved_taken);
    let changed_now = indices(now, &c.changed.iter().map(|(_, n)| n).collect::<Vec<_>>(), &mut now_taken);
    let gone = indices(saved, &c.gone.iter().collect::<Vec<_>>(), &mut saved_taken);
    let added = indices(now, &c.added.iter().collect::<Vec<_>>(), &mut now_taken);
    let changed: Vec<Value> = changed_saved.iter().zip(&changed_now).map(|(s, n)| json!([s, n])).collect();
    json!({ "same": same, "changed": changed, "gone": gone, "added": added })
}

/// UTF-16 `[start, end]` pairs as char ranges of `at`'s text
fn ranges(v: &Value, at: &Utf16Indices) -> Vec<RangeInclusive<usize>> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    let (s, e) = (r.get(0)?.as_u64()? as usize, r.get(1)?.as_u64()? as usize);
                    let range = at.range_to_char(s..e);
                    (range.end > range.start).then(|| range.start..=range.end - 1)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn range_json(r: &RangeInclusive<usize>, at: &Utf16Indices) -> Value {
    let u = at.range_to_utf16(*r.start()..*r.end() + 1);
    json!([u.start, u.end])
}

fn words(args: &Value) -> Value {
    let segments: Vec<Vec<Segment>> = args["segments"]
        .as_array()
        .map(|words| {
            words
                .iter()
                .map(|word| {
                    word.as_array()
                        .map(|parts| {
                            parts
                                .iter()
                                .map(|s| Segment {
                                    text: s.get(0).and_then(Value::as_str).unwrap_or_default().to_string(),
                                    reading: s.get(1).and_then(Value::as_str).map(str::to_string),
                                })
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();
    let text: String = segments.iter().flatten().map(|s| s.text.as_str()).collect();
    let at = Utf16Indices::new(&text);
    let given: Vec<Ruby> = args["given"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    let range = at.range_to_char(r.get(0)?.as_u64()? as usize..r.get(1)?.as_u64()? as usize);
                    Some(Ruby::new(range.start, range.end, r.get(2)?.as_str()?))
                })
                .collect()
        })
        .unwrap_or_default();
    let screen = ScreenWords::of_with(&segments, &ranges(&args["known"], &at), &given);
    let mut out = Map::new();
    out.insert(
        "rubies".into(),
        screen
            .rubies
            .iter()
            .map(|r| {
                let u = at.range_to_utf16(r.start..r.end);
                json!([u.start, u.end, r.reading])
            })
            .collect(),
    );
    out.insert("words".into(), screen.words.iter().map(|w| range_json(w, &at)).collect());
    if let Some(step) = args.get("step").filter(|s| s.is_object()) {
        let word = step["word"].as_array().and_then(|w| {
            let r = at.range_to_char(w.first()?.as_u64()? as usize..w.get(1)?.as_u64()? as usize);
            Some((r.start, r.end))
        });
        let to = screen.step(word, step["next"].as_bool() == Some(true));
        out.insert("to".into(), to.map_or(Value::Null, |r| range_json(&r, &at)));
    }
    Value::Object(out)
}

fn edit(args: &Value) -> Value {
    let old = args["old"].as_str().unwrap_or_default();
    let new = args["new"].as_str().unwrap_or_default();
    let edit = TextEdit::of(old, new);
    let (was, now) = (Utf16Indices::new(old), Utf16Indices::new(new));
    let pairs = |key: &str| -> Vec<(usize, usize)> {
        args[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|r| {
                        let range = was.range_to_char(r.get(0)?.as_u64()? as usize..r.get(1)?.as_u64()? as usize);
                        Some((range.start, range.end))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let answer = |r: Option<RangeInclusive<usize>>| r.map_or(Value::Null, |r| range_json(&r, &now));
    let places: Vec<Value> = args["places"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    let boxes: Vec<Option<BoxF>> = p["boxes"].as_array().map(|b| b.iter().map(box_f).collect()).unwrap_or_default();
                    let placed = edit.places(&was.per_char(&boxes), p["vertical"].as_bool() == Some(true));
                    Value::Array(now.per_utf16_unit(&placed).iter().map(box_f_json).collect())
                })
                .collect()
        })
        .unwrap_or_default();
    let offsets: Vec<Value> = args["offsets"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_u64)
                .map(|o| json!(now.to_utf16(edit.offset(was.to_char(o as usize)))))
                .collect()
        })
        .unwrap_or_default();
    // Per UTF-16 unit of the new text: where it came from in the old (UTF-16), and whether it was kept
    let chars: Vec<char> = new.chars().collect();
    let mut origins = Vec::new();
    let mut kept = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        for _ in 0..c.len_utf16() {
            origins.push(edit.origin(i).map_or(Value::Null, |o| json!(was.to_utf16(o))));
            kept.push(Value::Bool(edit.kept(i)));
        }
    }
    json!({
        "places": places,
        "unchanged": pairs("unchanged").into_iter().map(|(s, e)| answer(edit.unchanged(s, e))).collect::<Vec<_>>(),
        "spans": pairs("spans").into_iter().map(|(s, e)| answer(edit.span(s, e))).collect::<Vec<_>>(),
        "offsets": offsets,
        "origins": origins,
        "kept": kept,
    })
}

// ---- Pictures and saved screens --------------------------------------------------------------------

/// What `kind` makes of `pixels` (ARGB, `width` × `height`) with `args` (JSON):
/// - "textColors": `[ink, background]` of the text in it, or null
/// - "inpaint" `{left, top, glyphs, angle, margin}`: the glyphs' ink painted over with what's around
///   them, the rest transparent (0; a screenshot's pixels are opaque); the glyphs where they are on
///   the screen, `left`/`top` the picture's place there
pub(crate) fn pixels(kind: &str, args: &Value, width: i32, height: i32, pixels: Vec<i32>) -> Result<PixelsAnswer, Error> {
    let picture = Picture { width, height, pixels };
    Ok(match kind {
        "textColors" => {
            PixelsAnswer::Json(paddle_ocr::text_colors(&picture).map_or(Value::Null, |look| json!([look.ink, look.background])))
        }
        "inpaint" => {
            let glyphs: Vec<BoxF> = args["glyphs"]
                .as_array()
                .map(|a| a.iter().filter_map(box_f).collect())
                .unwrap_or_default();
            let int = |key: &str| args[key].as_i64().unwrap_or(0) as i32;
            let f = |key: &str| args[key].as_f64().unwrap_or(0.0) as f32;
            let hole = inpaint::covered(width, height, int("left"), int("top"), &glyphs, f("angle"), f("margin"));
            let mut filled = inpaint::fill(&picture, &hole).pixels;
            for (pixel, covered) in filled.iter_mut().zip(&hole) {
                if !covered {
                    *pixel = 0;
                }
            }
            PixelsAnswer::Pixels(filled)
        }
        _ => return Err(failed(format!("no such picture work: {kind}"))),
    })
}

pub(crate) enum PixelsAnswer {
    Json(Value),
    Pixels(Vec<i32>),
}

/// A saved screen's file: written ("write" `{file, entries: {name: text}}` with the picture's
/// WebP), or its entries read ("entries" `file`: `{name: text}`, null if it isn't one)
pub(crate) fn saved(kind: &str, args: &Value, image: &[u8]) -> Result<Value, Error> {
    let file = args["file"].as_str().ok_or_else(|| failed("no file"))?;
    match kind {
        "write" => {
            let entries: IndexMap<String, Vec<u8>> = args["entries"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().as_bytes().to_vec()))
                        .collect()
                })
                .unwrap_or_default();
            let mut out = std::io::BufWriter::new(std::fs::File::create(file).map_err(failed)?);
            hiroi_webp::write(image, &entries, &mut out).map_err(failed)?;
            std::io::Write::flush(&mut out).map_err(failed)?;
            Ok(Value::Null)
        }
        "entries" => Ok(match hiroi_webp::entries(Path::new(file)).map_err(failed)? {
            None => Value::Null,
            Some(entries) => Value::Object(
                entries
                    .into_iter()
                    .map(|(k, v)| (k, Value::String(String::from_utf8_lossy(&v).into_owned())))
                    .collect(),
            ),
        }),
        _ => Err(failed(format!("no such saved screen work: {kind}"))),
    }
}

// ---- JNI --------------------------------------------------------------------------------------------

/// `HiroiNative.screenRun(kind, args)`: [run]; its JSON
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_screenRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        Ok(JString::from_str(env, run(&kind, &args)?.to_string())?)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.screenPixels(kind, args, pixels, width, height)`: [pixels]; JSON, or (inpaint) the
/// pixels as an int[] in the JSON's place: Kotlin's `Any`
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_screenPixels<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
    pixels: JIntArray<'local>,
    width: jint,
    height: jint,
) -> jni::objects::JObject<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<jni::objects::JObject<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let mut buffer = vec![0i32; pixels.len(env)?];
        pixels.get_region(env, 0, &mut buffer)?;
        match self::pixels(&kind, &args, width, height, buffer)? {
            PixelsAnswer::Json(v) => Ok(JString::from_str(env, v.to_string())?.into()),
            PixelsAnswer::Pixels(p) => {
                let array = JIntArray::new(env, p.len())?;
                array.set_region(env, 0, &p)?;
                Ok(array.into())
            }
        }
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.savedScreen(kind, args, image)`: [saved]; its JSON
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_savedScreen<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
    image: jni::objects::JByteArray<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let image = if image.is_null() {
            Vec::new()
        } else {
            env.convert_byte_array(&image)?
        };
        Ok(JString::from_str(env, saved(&kind, &args, &image)?.to_string())?)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.savedScreenIn(stream)`: whether the file `stream` reads ("read" n, as a
/// collection's) is a saved screen, a WebP with Hiroi's chunk, reading past the other chunks
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_savedScreenIn<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    stream: jni::objects::JObject<'local>,
) -> jni::sys::jboolean {
    env.with_env(|env: &mut Env<'local>| -> Result<bool, Error> {
        let stream = crate::bridge::KotlinBridge::new(env, &stream)?.ok_or_else(|| failed("no stream"))?;
        let mut input = std::io::BufReader::with_capacity(1 << 16, crate::dictionaries::BridgeReader(&*stream));
        Ok(hiroi_webp::has_data(&mut input))
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
