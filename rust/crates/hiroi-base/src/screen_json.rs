//! Port of the Kotlin core's `ScreenJson.kt`.
//!
//! A saved screen's JSON files: blocks.json (the boxes), source.json (where the text is from, and
//! the areas left out) and tree.json (the windows and views as captured, [RawScreen]). Rectangles
//! are [left, top, right, bottom]. Kotlin's overloads are `*_to_json` (writing) and `*_from_json`
//! (reading, an [Error] where Kotlin's org.json throws: a key that must be there isn't, or isn't
//! of its type).
//!
//! Positions in the files are Kotlin's UTF-16 indices (and `characters` has an item per UTF-16
//! unit), as the app writes and reads them; in memory they're char indices, as everywhere in the
//! port ([crate::text_index]). A block's positions are in its source text, of which the file holds
//! only `text`, starting at `textOffset`: what's before it is taken as in the BMP (in Kotlin's
//! boxes it's trimmed whitespace, or nothing), so `textOffset` itself stays as it is.

use std::ops::RangeInclusive;

use indexmap::IndexMap;
use serde_json::{Map, Value};

use crate::org_json::{coerce_bool, coerce_int, opt_bool};
use crate::page_markup::PageLink;
use crate::ruby::Ruby;
use crate::screen_source::{Box, BoxF, ScreenSource};
use crate::screen_text::{RawNode, RawScreen, RawWindow, ScreenBlock};
use crate::text_index::Utf16Indices;

/// What org.json throws: a value that must be there isn't, or isn't of its type
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

pub fn blocks_to_json(blocks: &[ScreenBlock]) -> Value {
    Value::Array(blocks.iter().map(block_to_json).collect())
}

pub fn blocks_from_json(json: &Value) -> Result<Vec<ScreenBlock>> {
    array(json, "blocks")?
        .iter()
        .map(|b| block_from_json(object(b, "a block")?))
        .collect()
}

pub fn source_to_json(source: &ScreenSource, ignored: &[Box]) -> Value {
    let mut o = Map::new();
    put_opt(&mut o, "title", source.title.as_deref());
    put_opt(&mut o, "url", source.url.as_deref());
    o.insert("pictures".into(), Value::Array(source.pictures.iter().map(box_to_json).collect()));
    put_opt(&mut o, "playbackTime", source.playback_time.as_deref());
    o.insert("ignored".into(), Value::Array(ignored.iter().map(box_to_json).collect()));
    Value::Object(o)
}

/// source.json's source and the areas left out
pub fn source_from_json(json: &Value) -> Result<(ScreenSource, Vec<Box>)> {
    let o = object(json, "source.json")?;
    let source = ScreenSource {
        title: string(o, "title")?,
        url: string(o, "url")?,
        pictures: boxes(o.get("pictures"))?,
        playback_time: string(o, "playbackTime")?,
    };
    Ok((source, boxes(o.get("ignored"))?))
}

pub fn tree_to_json(screen: &RawScreen) -> Value {
    let mut o = Map::new();
    put_opt(&mut o, "accessibilityButtonLabel", screen.accessibility_button_label.as_deref());
    let windows = screen
        .windows
        .iter()
        .map(|window| {
            let mut w = Map::new();
            w.insert("type".into(), window.window_type.into());
            w.insert("active".into(), window.active.into());
            put_opt(&mut w, "title", window.title.as_deref());
            put_opt(&mut w, "package", window.package_name.as_deref());
            w.insert("box".into(), box_to_json(&window.r#box));
            w.insert("root".into(), node_to_json(&window.root));
            Value::Object(w)
        })
        .collect();
    o.insert("windows".into(), Value::Array(windows));
    Value::Object(o)
}

pub fn tree_from_json(json: &Value) -> Result<RawScreen> {
    let o = object(json, "tree.json")?;
    let windows = array(required(o, "windows")?, "windows")?
        .iter()
        .map(|w| {
            let window = object(w, "a window")?;
            Ok(RawWindow {
                window_type: get_int(required(window, "type")?)? as i32,
                active: opt_bool(w, "active", false),
                title: string(window, "title")?,
                package_name: string(window, "package")?,
                r#box: box_from_json(required(window, "box")?)?,
                root: node_from_json(object(required(window, "root")?, "root")?)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(RawScreen {
        windows,
        accessibility_button_label: string(o, "accessibilityButtonLabel")?,
    })
}

fn block_to_json(block: &ScreenBlock) -> Value {
    let ix = SourceIndices::new(block.text_offset, &block.text);
    let mut o = Map::new();
    o.insert("text".into(), block.text.clone().into());
    o.insert("bounds".into(), box_to_json(&block.bounds));
    o.insert(
        "characters".into(),
        block
            .characters
            .as_deref()
            .map_or(Value::Null, |c| characters_to_json(&ix.per_utf16_unit(c))),
    );
    o.insert("textOffset".into(), block.text_offset.into());
    o.insert("ocr".into(), block.ocr.into());
    if let Some(selection) = &block.selection {
        o.insert("selection".into(), range_to_json(selection, &ix));
    }
    if let Some(cursor) = block.cursor {
        o.insert("cursor".into(), ix.to_utf16(cursor).into());
    }
    if !block.rubies.is_empty() {
        let rubies = block
            .rubies
            .iter()
            .map(|r| {
                Value::Array(vec![ix.to_utf16(r.start).into(), ix.to_utf16(r.end).into(), r.reading.clone().into()])
            })
            .collect();
        o.insert("rubies".into(), Value::Array(rubies));
    }
    if !block.links.is_empty() {
        let links = block
            .links
            .iter()
            .map(|l| Value::Array(vec![ix.to_utf16(l.start).into(), ix.to_utf16(l.end).into(), l.url.clone().into()]))
            .collect();
        o.insert("links".into(), Value::Array(links));
    }
    put_opt(&mut o, "anchor", block.anchor.as_deref());
    put_opt(&mut o, "edited", block.edited.as_deref());
    if let Some(area) = &block.area {
        o.insert("area".into(), box_to_json(area));
    }
    if block.removed {
        o.insert("removed".into(), true.into());
    }
    if block.description {
        o.insert("description".into(), true.into());
    }
    Value::Object(o)
}

fn block_from_json(o: &Map<String, Value>) -> Result<ScreenBlock> {
    let text = get_string(required(o, "text")?, "text")?;
    let text_offset = coerce_int(o.get("textOffset"), 0).max(0) as usize;
    let ix = SourceIndices::new(text_offset, &text);
    let triples = |key: &str| -> Result<Vec<(usize, usize, String)>> {
        let Some(a) = o.get(key).and_then(Value::as_array) else {
            return Ok(Vec::new());
        };
        a.iter()
            .map(|item| {
                let t = array(item, key)?;
                Ok((
                    ix.to_char(index(item_at(t, 0)?)?),
                    ix.to_char_end(index(item_at(t, 1)?)?),
                    get_string(item_at(t, 2)?, key)?,
                ))
            })
            .collect()
    };
    Ok(ScreenBlock {
        bounds: box_from_json(required(o, "bounds")?)?,
        characters: o
            .get("characters")
            .and_then(Value::as_array)
            .map(|a| characters_from_json(a))
            .transpose()?
            .map(|c| ix.per_char(&c)),
        text_offset,
        ocr: coerce_bool(o.get("ocr"), false),
        selection: o
            .get("selection")
            .and_then(Value::as_array)
            .map(|a| range_from_json(a, &ix))
            .transpose()?
            .flatten(),
        cursor: cursor(o, &ix)?,
        text,
        rubies: triples("rubies")?.into_iter().map(|(s, e, r)| Ruby::new(s, e, r)).collect(),
        links: triples("links")?.into_iter().map(|(s, e, u)| PageLink::new(s, e, u)).collect(),
        anchor: string(o, "anchor")?,
        edited: string(o, "edited")?,
        area: o.get("area").filter(|a| a.is_array()).map(box_from_json).transpose()?,
        removed: coerce_bool(o.get("removed"), false),
        description: coerce_bool(o.get("description"), false),
        look: None,
    })
}

/// A view, leaving out what's as usual (visible, not editable…) and what it hasn't (no text, no children)
fn node_to_json(node: &RawNode) -> Value {
    let ix = SourceIndices::new(0, node.text.as_deref().unwrap_or(""));
    let mut o = Map::new();
    put_opt(&mut o, "class", node.class_name.as_deref());
    put_opt(&mut o, "id", node.view_id.as_deref());
    put_opt(&mut o, "text", node.text.as_deref());
    put_opt(&mut o, "description", node.description.as_deref());
    put_opt(&mut o, "state", node.state.as_deref());
    o.insert("box".into(), box_to_json(&node.r#box));
    if !node.visible {
        o.insert("visible".into(), false.into());
    }
    if node.editable {
        o.insert("editable".into(), true.into());
    }
    if node.clickable {
        o.insert("clickable".into(), true.into());
    }
    if node.hint {
        o.insert("hint".into(), true.into());
    }
    if let Some(characters) = &node.characters {
        o.insert("characters".into(), characters_to_json(&ix.per_utf16_unit(characters)));
    }
    if let Some(selection) = &node.selection {
        o.insert("selection".into(), range_to_json(selection, &ix));
    }
    if let Some(cursor) = node.cursor {
        o.insert("cursor".into(), ix.to_utf16(cursor).into());
    }
    if !node.extras.is_empty() {
        o.insert(
            "extras".into(),
            Value::Object(node.extras.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()),
        );
    }
    if !node.children.is_empty() {
        o.insert("children".into(), Value::Array(node.children.iter().map(node_to_json).collect()));
    }
    Value::Object(o)
}

fn node_from_json(o: &Map<String, Value>) -> Result<RawNode> {
    let extras = match o.get("extras").and_then(Value::as_object) {
        Some(e) => e
            .iter()
            .map(|(k, v)| Ok((k.clone(), get_string(v, k)?)))
            .collect::<Result<IndexMap<_, _>>>()?,
        None => IndexMap::new(),
    };
    let children = match o.get("children").and_then(Value::as_array) {
        Some(a) => a
            .iter()
            .map(|c| node_from_json(object(c, "a child")?))
            .collect::<Result<Vec<_>>>()?,
        None => Vec::new(),
    };
    let text = string(o, "text")?;
    let ix = SourceIndices::new(0, text.as_deref().unwrap_or(""));
    Ok(RawNode {
        class_name: string(o, "class")?,
        view_id: string(o, "id")?,
        text,
        description: string(o, "description")?,
        state: string(o, "state")?,
        r#box: box_from_json(required(o, "box")?)?,
        visible: coerce_bool(o.get("visible"), true),
        editable: coerce_bool(o.get("editable"), false),
        clickable: coerce_bool(o.get("clickable"), false),
        hint: coerce_bool(o.get("hint"), false),
        characters: o
            .get("characters")
            .and_then(Value::as_array)
            .map(|a| characters_from_json(a))
            .transpose()?
            .map(|c| ix.per_char(&c)),
        selection: o
            .get("selection")
            .and_then(Value::as_array)
            .map(|a| range_from_json(a, &ix))
            .transpose()?
            .flatten(),
        cursor: cursor(o, &ix)?,
        extras,
        children,
    })
}

/// `if (o.has("cursor")) o.getInt("cursor") else null`; a negative one is none
fn cursor(o: &Map<String, Value>, ix: &SourceIndices) -> Result<Option<usize>> {
    match o.get("cursor") {
        Some(v) => Ok(usize::try_from(get_int(v)?).ok().map(|u| ix.to_char(u))),
        None => Ok(None),
    }
}

/// Positions in a block's (or a view's) source text: `offset` chars the file doesn't hold, taken as
/// in the BMP, then `text`
struct SourceIndices {
    offset: usize,
    text: Utf16Indices,
}

impl SourceIndices {
    fn new(offset: usize, text: &str) -> Self {
        Self { offset, text: Utf16Indices::new(text) }
    }

    /// The UTF-16 index of char index `i`
    fn to_utf16(&self, i: usize) -> usize {
        if i <= self.offset { i } else { self.offset + self.text.to_utf16(i - self.offset) }
    }

    /// The char index of UTF-16 index `u`
    fn to_char(&self, u: usize) -> usize {
        if u <= self.offset { u } else { self.offset + self.text.to_char(u - self.offset) }
    }

    /// [Self::to_char] of a range's (exclusive) end: one between a surrogate pair's halves takes in their char
    fn to_char_end(&self, u: usize) -> usize {
        let c = self.to_char(u);
        if self.to_utf16(c) < u { c + 1 } else { c }
    }

    /// The characters' boxes, one per char, as the file has them: one per UTF-16 unit
    fn per_utf16_unit(&self, characters: &[Option<BoxF>]) -> Vec<Option<BoxF>> {
        if self.text.is_bmp() {
            return characters.to_vec();
        }
        let n = self.offset.min(characters.len());
        let mut out = characters[..n].to_vec();
        out.extend(self.text.per_utf16_unit(&characters[n..]));
        out
    }

    /// The file's characters' boxes, one per UTF-16 unit, one per char
    fn per_char(&self, characters: &[Option<BoxF>]) -> Vec<Option<BoxF>> {
        if self.text.is_bmp() {
            return characters.to_vec();
        }
        let n = self.offset.min(characters.len());
        let mut out = characters[..n].to_vec();
        out.extend(self.text.per_char(&characters[n..]));
        out
    }
}

fn characters_to_json(characters: &[Option<BoxF>]) -> Value {
    Value::Array(
        characters
            .iter()
            .map(|c| {
                c.map_or(Value::Null, |b| {
                    Value::Array(vec![float(b.left), float(b.top), float(b.right), float(b.bottom)])
                })
            })
            .collect(),
    )
}

fn characters_from_json(a: &[Value]) -> Result<Vec<Option<BoxF>>> {
    a.iter()
        .map(|c| match c.as_array() {
            Some(b) => Ok(Some(BoxF::new(
                get_double(item_at(b, 0)?)? as f32,
                get_double(item_at(b, 1)?)? as f32,
                get_double(item_at(b, 2)?)? as f32,
                get_double(item_at(b, 3)?)? as f32,
            ))),
            None => Ok(None),
        })
        .collect()
}

/// A float as Kotlin writes it: its shortest decimal (0.33333334, not 0.3333333432674408)
fn float(x: f32) -> Value {
    x.to_string().parse::<f64>().map_or(Value::Null, Value::from)
}

/// A range of characters as [start, end), as Android's selections
fn range_to_json(range: &RangeInclusive<usize>, ix: &SourceIndices) -> Value {
    Value::Array(vec![ix.to_utf16(*range.start()).into(), ix.to_utf16(range.end() + 1).into()])
}

/// Kotlin's `start until end`; an empty one (which a selection never is) as none
fn range_from_json(a: &[Value], ix: &SourceIndices) -> Result<Option<RangeInclusive<usize>>> {
    let start = get_int(item_at(a, 0)?)?;
    let end = get_int(item_at(a, 1)?)?;
    if start < 0 || end <= start {
        return Ok(None);
    }
    let (start, end) = (ix.to_char(start as usize), ix.to_char_end(end as usize));
    Ok((end > start).then(|| start..=end - 1))
}

fn box_to_json(b: &Box) -> Value {
    Value::Array(vec![b.left.into(), b.top.into(), b.right.into(), b.bottom.into()])
}

fn box_from_json(v: &Value) -> Result<Box> {
    let a = array(v, "a box")?;
    Ok(Box::new(
        get_int(item_at(a, 0)?)? as i32,
        get_int(item_at(a, 1)?)? as i32,
        get_int(item_at(a, 2)?)? as i32,
        get_int(item_at(a, 3)?)? as i32,
    ))
}

fn boxes(a: Option<&Value>) -> Result<Vec<Box>> {
    match a.and_then(Value::as_array) {
        Some(a) => a.iter().map(box_from_json).collect(),
        None => Ok(Vec::new()),
    }
}

fn put_opt(o: &mut Map<String, Value>, key: &str, value: Option<&str>) {
    if let Some(v) = value {
        o.insert(key.into(), Value::String(v.to_string()));
    }
}

fn required<'a>(o: &'a Map<String, Value>, key: &str) -> Result<&'a Value> {
    o.get(key).ok_or_else(|| Error(format!("JSONObject[\"{key}\"] not found")))
}

fn item_at(a: &[Value], i: usize) -> Result<&Value> {
    a.get(i).ok_or_else(|| Error(format!("JSONArray[{i}] not found")))
}

fn object<'a>(v: &'a Value, what: &str) -> Result<&'a Map<String, Value>> {
    v.as_object().ok_or_else(|| Error(format!("{what} is not a JSONObject")))
}

fn array<'a>(v: &'a Value, what: &str) -> Result<&'a [Value]> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| Error(format!("{what} is not a JSONArray")))
}

fn get_string(v: &Value, what: &str) -> Result<String> {
    v.as_str()
        .map(str::to_string)
        .ok_or_else(|| Error(format!("{what} is not a string")))
}

/// The string under `key`; None if there's none. An empty one stays empty: a view's empty text isn't no text.
fn string(o: &Map<String, Value>, key: &str) -> Result<Option<String>> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => get_string(v, key).map(Some),
    }
}

/// org.json's `getInt`: a number (truncated) or a string of one
fn get_int(v: &Value) -> Result<i64> {
    number(v).map(|n| n as i64).ok_or_else(|| Error(format!("{v} is not an int")))
}

/// [get_int] of a character's index, which can't be negative
fn index(v: &Value) -> Result<usize> {
    usize::try_from(get_int(v)?).map_err(|_| Error(format!("{v} is not an index")))
}

/// org.json's `getDouble`
fn get_double(v: &Value) -> Result<f64> {
    number(v).ok_or_else(|| Error(format!("{v} is not a number")))
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_i64().map(|i| i as f64).or_else(|| n.as_f64()),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

#[cfg(test)]
#[path = "screen_json_tests.rs"]
mod tests;
