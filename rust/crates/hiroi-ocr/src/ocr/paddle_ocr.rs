//! Port of the Kotlin core's `ocr/PaddleOcr.kt`.
//!
//! The arithmetic is Kotlin's, type for type (Kotlin's `Float` is `f32`, `Double` `f64`) and in
//! the same order, so the same picture gives the same lines, boxes and looks. Unlike the Kotlin,
//! the lines found are read in parallel ([PaddleOcr::with_workers]), with the same results.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use indexmap::IndexMap;

use crate::java_hash::{self, JavaHash};
use crate::ocr::{symbols, text_looks};
use crate::screen_source::{Box, BoxF};
use crate::screen_text::{TextLook, is_blank};
use crate::text_index::utf16_len;

/// How the text in `picture` (a box of it cut out of the screen) looks, as OCR finds it for what
/// it reads: the colour of its ink and of the background around it, with no glyphs. None without
/// any ink (a box of one colour).
pub fn text_colors(picture: &Picture) -> Option<TextLook> {
    colors(picture).map(|(ink, background)| TextLook { ink, background, ..Default::default() })
}

/// `picture`'s ink's colour and its background's ([Ink::colors])
pub(crate) fn colors(picture: &Picture) -> Option<(i32, i32)> {
    Ink::new(picture).colors()
}

/// Kotlin's `Double.roundToInt()` (Java's `Math.round`: half up, exactly)
pub(crate) fn round_f64(x: f64) -> i32 {
    let f = x.floor();
    (if x - f >= 0.5 { f + 1.0 } else { f }) as i32
}

/// Kotlin's `Float.roundToInt()`
pub(crate) fn round_f32(x: f32) -> i32 {
    let f = x.floor();
    (if x - f >= 0.5 { f + 1.0 } else { f }) as i32
}

/// A picture as ARGB pixels, row by row
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<i32>,
}

impl Picture {
    pub fn new(width: i32, height: i32, pixels: Vec<i32>) -> Picture {
        assert!(
            width > 0 && height > 0 && pixels.len() == width as usize * height as usize,
            "{width}x{height} with {} pixels",
            pixels.len()
        );
        Picture { width, height, pixels }
    }

    /// The pixel at (`x`, `y`)
    pub fn get(&self, x: i32, y: i32) -> i32 {
        self.pixels[(y * self.width + x) as usize]
    }

    pub fn crop(&self, r#box: &Box) -> Picture {
        let (bw, bh) = (r#box.width() as usize, r#box.height() as usize);
        let mut out = Vec::with_capacity(bw * bh);
        for y in 0..bh {
            let from = (r#box.top as usize + y) * self.width as usize + r#box.left as usize;
            out.extend_from_slice(&self.pixels[from..from + bw]);
        }
        Picture::new(r#box.width(), r#box.height(), out)
    }

    /// Scaled to `w` by `h`, each pixel mixed from the four nearest (bilinear, pixel centres
    /// aligned, as OpenCV's resize)
    pub fn scaled(&self, w: i32, h: i32) -> Picture {
        if w == self.width && h == self.height {
            return self.clone();
        }
        let (width, height) = (self.width, self.height);
        let pixels = &self.pixels;
        let mut out = vec![0i32; w as usize * h as usize];
        let sx = width as f32 / w as f32;
        let sy = height as f32 / h as f32;
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, height as f32 - 1.0);
            let y0 = fy as i32;
            let y1 = (y0 + 1).min(height - 1);
            let wy = fy - y0 as f32;
            for x in 0..w {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, width as f32 - 1.0);
                let x0 = fx as i32;
                let x1 = (x0 + 1).min(width - 1);
                let wx = fx - x0 as f32;
                let a = pixels[(y0 * width + x0) as usize];
                let b = pixels[(y0 * width + x1) as usize];
                let c = pixels[(y1 * width + x0) as usize];
                let d = pixels[(y1 * width + x1) as usize];
                let wa = (1.0 - wx) * (1.0 - wy);
                let wb = wx * (1.0 - wy);
                let wc = (1.0 - wx) * wy;
                let wd = wx * wy;
                let ch = |s: i32| {
                    ((a >> s) & 0xff) as f32 * wa + ((b >> s) & 0xff) as f32 * wb + ((c >> s) & 0xff) as f32 * wc + ((d >> s) & 0xff) as f32 * wd
                };
                let (red, green, blue) = (ch(16), ch(8), ch(0));
                let pixel = (0xff << 24)
                    | (((red + 0.5) as i32).clamp(0, 255) << 16)
                    | (((green + 0.5) as i32).clamp(0, 255) << 8)
                    | ((blue + 0.5) as i32).clamp(0, 255);
                out[(y * w + x) as usize] = pixel;
            }
        }
        Picture::new(w, h, out)
    }

    /// The colour at (`x`, `y`) between pixels, mixed from the four nearest; beyond the edges, the edge's
    pub fn at(&self, x: f32, y: f32) -> i32 {
        let (width, height) = (self.width, self.height);
        let fx = (x - 0.5).clamp(0.0, width as f32 - 1.0);
        let fy = (y - 0.5).clamp(0.0, height as f32 - 1.0);
        let x0 = fx as i32;
        let y0 = fy as i32;
        let x1 = (x0 + 1).min(width - 1);
        let y1 = (y0 + 1).min(height - 1);
        let wx = fx - x0 as f32;
        let wy = fy - y0 as f32;
        let a = self.pixels[(y0 * width + x0) as usize];
        let b = self.pixels[(y0 * width + x1) as usize];
        let c = self.pixels[(y1 * width + x0) as usize];
        let d = self.pixels[(y1 * width + x1) as usize];
        let mix = |shift: i32| {
            let top = ((a >> shift) & 0xff) as f32 * (1.0 - wx) + ((b >> shift) & 0xff) as f32 * wx;
            let bottom = ((c >> shift) & 0xff) as f32 * (1.0 - wx) + ((d >> shift) & 0xff) as f32 * wx;
            ((top * (1.0 - wy) + bottom * wy + 0.5) as i32).clamp(0, 255)
        };
        (0xff << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
    }

    /// Turned a quarter to the left (counter-clockwise): the top row becomes the left column, read upwards
    pub fn turned_left(&self) -> Picture {
        let (width, height) = (self.width as usize, self.height as usize);
        let mut out = vec![0i32; width * height];
        for y in 0..height {
            for x in 0..width {
                out[(width - 1 - x) * height + y] = self.pixels[y * width + x];
            }
        }
        Picture::new(self.height, self.width, out)
    }
}

/// Where a line's picture is cut from: its pixel (x, y) is the screenshot's at (`x0`, `y0`) plus
/// x along the line and y across it, the line turned by `angle` (radians, clockwise on the
/// screen), `width` by `height` pixels. How the text looks is measured `inset` pixels in from its
/// edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    pub x0: f32,
    pub y0: f32,
    pub angle: f64,
    pub width: i32,
    pub height: i32,
    pub inset: i32,
    cos: f32,
    sin: f32,
}

impl Frame {
    pub fn new(x0: f32, y0: f32, angle: f64, width: i32, height: i32, inset: i32) -> Frame {
        Frame { x0, y0, angle, width, height, inset, cos: angle.cos() as f32, sin: angle.sin() as f32 }
    }

    pub fn of(r#box: &Box) -> Frame {
        Frame::new(r#box.left as f32, r#box.top as f32, 0.0, r#box.width(), r#box.height(), 0)
    }

    pub fn x(&self, x: f32, y: f32) -> f32 {
        self.x0 + x * self.cos - y * self.sin
    }

    pub fn y(&self, x: f32, y: f32) -> f32 {
        self.y0 + x * self.sin + y * self.cos
    }

    /// The screenshot's box around the part of the line's picture from (`left`, `top`) to (`right`, `bottom`)
    pub fn bounds(&self, left: f32, top: f32, right: f32, bottom: f32) -> BoxF {
        let xs = [self.x(left, top), self.x(right, top), self.x(left, bottom), self.x(right, bottom)];
        let ys = [self.y(left, top), self.y(right, top), self.y(left, bottom), self.y(right, bottom)];
        BoxF::new(min_of(&xs), min_of(&ys), max_of(&xs), max_of(&ys))
    }

    /// `box` of the line's picture on the screenshot: as it is upright, centred where it is
    pub fn upright(&self, r#box: &BoxF) -> BoxF {
        let cx = self.x(r#box.center_x(), r#box.center_y());
        let cy = self.y(r#box.center_x(), r#box.center_y());
        BoxF::new(cx - r#box.width() / 2.0, cy - r#box.height() / 2.0, cx + r#box.width() / 2.0, cy + r#box.height() / 2.0)
    }

    /// The line's picture, cut out of `picture`
    pub fn cut(&self, picture: &Picture) -> Picture {
        if self.angle == 0.0 && self.x0 == self.x0.floor() && self.y0 == self.y0.floor() {
            let (x, y) = (self.x0 as i32, self.y0 as i32);
            return picture.crop(&Box::new(x, y, x + self.width, y + self.height));
        }
        let mut out = vec![0i32; self.width as usize * self.height as usize];
        for y in 0..self.height {
            for x in 0..self.width {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                out[(y * self.width + x) as usize] = picture.at(self.x(px, py), self.y(px, py));
            }
        }
        Picture::new(self.width, self.height, out)
    }
}

/// Kotlin's `FloatArray.min()`/`max()`: -0.0 is less than 0.0
fn min_of(values: &[f32]) -> f32 {
    values.iter().copied().fold(f32::INFINITY, |a, b| if b < a || (b == a && b.is_sign_negative()) { b } else { a })
}

fn max_of(values: &[f32]) -> f32 {
    values.iter().copied().fold(f32::NEG_INFINITY, |a, b| if b > a || (b == a && a.is_sign_negative()) { b } else { a })
}

/// A model's output: its values, row by row, and its shape
#[derive(Debug, Clone, PartialEq)]
pub struct Tensor {
    pub values: Vec<f32>,
    pub shape: Vec<usize>,
}

/// An engine that failed to run a model (Kotlin's exception from ONNX Runtime): what it said
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrError(pub String);

impl std::fmt::Display for OcrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OcrError {}

/// A model to run on `input`, floats in `shape` (batch, channels, height, width); its first
/// output, or why the engine couldn't run it (a missing or broken model file fails when it's
/// loaded: see `ocr::engines`). Shared by the threads reading lines at once.
pub trait OcrModel: Send + Sync {
    fn run(&self, input: &[f32], shape: &[usize]) -> Result<Tensor, OcrError>;

    /// Gets ready for inputs of `shape` ahead of the first (an engine making its plan for that
    /// size), a size that comes again and again (the screen's): an engine keeps it ready ahead of others
    fn prepare(&self, _shape: &[usize]) {}
}

/// A function as a model that doesn't fail (Kotlin's `OcrModel { input, shape -> … }`)
impl<F> OcrModel for F
where
    F: Fn(&[f32], &[usize]) -> Tensor + Send + Sync,
{
    fn run(&self, input: &[f32], shape: &[usize]) -> Result<Tensor, OcrError> {
        Ok(self(input, shape))
    }
}

/// A line OCR read: its `text`, where it is, each of its characters' positions (a box for each
/// char of `text`, None for spaces) and whether it's a column of `vertical` text. `confidence`:
/// the model's, 0 to 1, of its characters on average. `look`: its colours and its characters'
/// ink, None if it has none.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub bounds: Box,
    pub characters: Vec<Option<BoxF>>,
    pub vertical: bool,
    pub confidence: f32,
    pub look: Option<TextLook>,
}

impl OcrLine {
    /// The same line in a picture where this one's is `scale` times as big, its top left at (`dx`, `dy`)
    pub fn mapped(&self, scale: f32, dx: f32, dy: f32) -> OcrLine {
        let x = |v: f32| v * scale + dx;
        let y = |v: f32| v * scale + dy;
        let r#box = |b: &BoxF| BoxF::new(x(b.left), y(b.top), x(b.right), y(b.bottom));
        let b = &self.bounds;
        OcrLine {
            text: self.text.clone(),
            bounds: Box::new(
                x(b.left as f32).floor() as i32,
                y(b.top as f32).floor() as i32,
                x(b.right as f32).ceil() as i32,
                y(b.bottom as f32).ceil() as i32,
            ),
            characters: self.characters.iter().map(|c| c.as_ref().map(r#box)).collect(),
            vertical: self.vertical,
            confidence: self.confidence,
            look: self.look.as_ref().map(|look| TextLook {
                glyphs: look.glyphs.iter().map(|g| g.as_ref().map(r#box)).collect(),
                stroke: look.stroke * scale,
                outline_width: look.outline_width * scale,
                ..look.clone()
            }),
        }
    }
}

/// How many lines are read at once by default: the cores, at most 4
pub fn default_workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).min(4)
}

/// PaddleOCR's PP-OCRv5 mobile models read a picture: `detector` finds the lines, as a map of how
/// likely each pixel is text, and `recognizer` reads each line, as which character is at each step
/// along it (CTC). The same on every platform: only the engine running the models differs
/// (`ocr::engines`: tract or ONNX Runtime).
///
/// Unlike ML Kit's, the detector finds a character standing alone (犇 as a picture's title), and
/// the recognizer knows rarer kanji (its 18,000 characters are Chinese and Japanese ones). What
/// Hiroi adds to PaddleOCR's own pipeline:
/// - The kanji only Chinese has can't be read (`characters`: 魉 is read as its next likeliest).
/// - A big glyph found in parts (a lone kanji's top and bottom) is one line ([merge]).
/// - A column of vertical text is read as the glyphs in it, cut apart at the gaps between them and
///   laid out side by side as a line (`read_column`): turned on its side as PaddleOCR does, it loses
///   its small kana and punctuation (待って read as 待て, no 、。). Its glyphs' boxes are the
///   characters' positions.
/// - A line's characters' positions are where the recognizer read them, between them where the
///   picture has least ink (`read_row`).
/// - A row or column at a slant (a sign in a photo) is read from a picture of it turned upright,
///   as PaddleOCR's own pipeline does for rows; its look (`text_looks`) says how far it's turned.
///   Whether it's turned enough for that is by how far its far end strays across it, so a long
///   line is turned upright at a slighter slant than a short one.
///
/// `characters` is the build's ocr/characters.txt (the root build.gradle.kts): the recognizer's
/// characters in its order, one a line, "+" before those it may read, "-" before the others.
/// `side` ([PaddleOcr::with_side]): how long the picture's longer side is for the detector (its
/// own default is 960). The lines found are read by `workers` threads at once
/// ([PaddleOcr::with_workers]), each running the recognizer, which gives the same lines as reading
/// them one after another.
pub struct PaddleOcr {
    detector: Arc<dyn OcrModel>,
    recognizer: Arc<dyn OcrModel>,
    side: i32,
    workers: usize,
    /// The recognizer's classes: 0 is the CTC blank, then the characters, then a space
    classes: Vec<String>,
    allowed: Vec<bool>,
}

/// A line the detector found: the `box` around it, and if it's at a slant, the picture of it
/// turned upright, a row's or a `column`'s (its picture's y down the column); else its `patch`,
/// to turn it as other lines are, if it's too short to say (`read_short`)
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub r#box: Box,
    pub slant: Option<Frame>,
    pub column: bool,
    pub patch: Option<Arc<Patch>>,
}

/// A patch of the detector's: its `members` (indexes into a map `w` wide), each `sx` by `sy` of
/// the picture's pixels; where its middle is, and its main `axis` (radians, clockwise from
/// across, -90° to 90°)
#[derive(Debug)]
pub(crate) struct Patch {
    members: Vec<i32>,
    w: i32,
    sx: f64,
    sy: f64,
    mx: f64,
    my: f64,
    pub axis: f64,
}

impl Patch {
    fn new(members: Vec<i32>, w: i32, sx: f64, sy: f64) -> Patch {
        let mut x = 0.0;
        let mut y = 0.0;
        for &m in &members {
            x += ((m % w) as f64 + 0.5) * sx;
            y += ((m / w) as f64 + 0.5) * sy;
        }
        let mx = x / members.len() as f64;
        let my = y / members.len() as f64;
        let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
        for &m in &members {
            let dx = ((m % w) as f64 + 0.5) * sx - mx;
            let dy = ((m / w) as f64 + 0.5) * sy - my;
            xx += dx * dx;
            yy += dy * dy;
            xy += dx * dy;
        }
        let axis = 0.5 * (2.0 * xy).atan2(xx - yy);
        Patch { members, w, sx, sy, mx, my, axis }
    }

    /// Whether its main axis is nearer upright than across
    pub fn column(&self) -> bool {
        self.axis.abs() > std::f64::consts::PI / 4.0
    }

    /// How far it's turned (radians, clockwise): a row's axis, or how far a column's is from pointing down
    pub fn slant(&self) -> f64 {
        if !self.column() {
            self.axis
        } else if self.axis > 0.0 {
            self.axis - std::f64::consts::PI / 2.0
        } else {
            self.axis + std::f64::consts::PI / 2.0
        }
    }

    /// Where it reaches, turned upright by `angle` about its middle: from u0 to u1 across, v0 to v1 down
    fn reach(&self, angle: f64) -> [f64; 4] {
        let c = angle.cos();
        let s = angle.sin();
        let (mut u0, mut u1, mut v0, mut v1) = (f64::MAX, -f64::MAX, f64::MAX, -f64::MAX);
        for &m in &self.members {
            let dx = ((m % self.w) as f64 + 0.5) * self.sx - self.mx;
            let dy = ((m / self.w) as f64 + 0.5) * self.sy - self.my;
            let u = dx * c + dy * s;
            let v = -dx * s + dy * c;
            u0 = java_min(u0, u);
            u1 = java_max(u1, u);
            v0 = java_min(v0, v);
            v1 = java_max(v1, v);
        }
        [u0, u1, v0, v1]
    }

    /// How far it reaches across and down when turned upright by `angle`
    pub fn extent(&self, angle: f64) -> (f64, f64) {
        let [u0, u1, v0, v1] = self.reach(angle);
        (u1 - u0 + self.sx, v1 - v0 + self.sy)
    }

    /// Turned upright by `angle`, grown as PaddleOCR grows a line; None if that's too small to read
    pub fn frame(&self, angle: f64) -> Option<Frame> {
        let c = angle.cos();
        let s = angle.sin();
        let [u0, u1, v0, v1] = self.reach(angle);
        let across = u1 - u0 + self.sx;
        let down = v1 - v0 + self.sy;
        let grow = across * down * UNCLIP / (2.0 * (across + down));
        let left = u0 - self.sx / 2.0 - grow;
        let top = v0 - self.sy / 2.0 - grow;
        let width = round_f64(across + 2.0 * grow);
        let height = round_f64(down + 2.0 * grow);
        if width < 5 || height < 5 {
            return None;
        }
        // How it looks is measured nearer the text: grown as much, a short word's picture
        // reaches past the sign it's on (a sign's frame, a light sign taken for a shadow)
        Some(Frame::new(
            (self.mx + left * c - top * s) as f32,
            (self.my + left * s + top * c) as f32,
            angle,
            width,
            height,
            (grow * LOOK_INSET) as i32,
        ))
    }
}

/// Java's `Math.min`/`Math.max` for doubles (-0.0 below 0.0)
fn java_min(a: f64, b: f64) -> f64 {
    if a < b || (a == b && a.is_sign_negative()) { a } else { b }
}

fn java_max(a: f64, b: f64) -> f64 {
    if a > b || (a == b && b.is_sign_negative()) { a } else { b }
}

/// A character the recognizer read, from step `first` to `last` along the line; `alternatives`
/// the other characters likeliest there, likeliest first ([ALTERNATIVES] at most)
struct Read {
    text: String,
    first: i32,
    last: i32,
    probability: f32,
    /// Each other class's best probability over the steps read as this one, in the order first seen
    others: IndexMap<usize, f32>,
    alternatives: Vec<String>,
}

/// A class of the recognizer's as a key of Java's `HashMap<Int, Float>`, for its order
struct ClassKey(usize);

impl JavaHash for ClassKey {
    fn java_hash(&self) -> i32 {
        self.0 as i32
    }
}

impl PaddleOcr {
    pub const SIDE: i32 = 960;

    /// An area read by hand is read at these sizes, and made at most [MAX_AREA_SIDE] pixels
    /// long: on the test manga page shrunk on a phone's screen, any one of them misreads what
    /// another doesn't (時間が as 時鼎 or 時界), and the one surest of reads best.
    pub const AREA_ZOOMS: [f32; 3] = [1.0, 2.0, 3.0];

    pub fn new(detector: Arc<dyn OcrModel>, recognizer: Arc<dyn OcrModel>, characters: &str) -> PaddleOcr {
        // As Kotlin's `split('\n').filter { it.length >= 2 }`: two UTF-16 units at least
        let lines: Vec<&str> = characters.split('\n').filter(|l| utf16_len(l) >= 2).collect();
        let mut classes = Vec::with_capacity(lines.len() + 2);
        classes.push(String::new());
        classes.extend(lines.iter().map(|l| l.chars().skip(1).collect::<String>()));
        classes.push(" ".to_string());
        let count = classes.len();
        let allowed = (0..count).map(|i| i == 0 || i == count - 1 || lines[i - 1].starts_with('+')).collect();
        PaddleOcr { detector, recognizer, side: Self::SIDE, workers: default_workers(), classes, allowed }
    }

    /// How long the picture's longer side is for the detector
    pub fn with_side(mut self, side: i32) -> PaddleOcr {
        self.side = side;
        self
    }

    /// How many lines are read at once (1: one after another, as the Kotlin)
    pub fn with_workers(mut self, workers: usize) -> PaddleOcr {
        self.workers = workers.max(1);
        self
    }

    pub fn workers(&self) -> usize {
        self.workers
    }

    /// The detector's input shape for a `width` by `height` picture: its longer side at most
    /// `side`, both rounded to multiples of 32. [1, 3, h, w]
    pub fn detector_shape(&self, width: i32, height: i32) -> [usize; 4] {
        let (w, h) = self.detector_size(width, height);
        [1, 3, h as usize, w as usize]
    }

    fn detector_size(&self, width: i32, height: i32) -> (i32, i32) {
        let scale = 1.0f64.min(self.side as f64 / width.max(height) as f64);
        let w = 32.max(round_f64(width as f64 * scale / 32.0) * 32);
        let h = 32.max(round_f64(height as f64 * scale / 32.0) * 32);
        (w, h)
    }

    /// Gets the detector ready for screens `width` by `height` (an engine's plan for that size),
    /// so the first one read doesn't wait for it. Takes a while: call it on a thread of its own
    /// ([PaddleOcr::warm_up_in_background]).
    pub fn warm_up(&self, width: i32, height: i32) {
        self.detector.prepare(&self.detector_shape(width, height));
    }

    /// [PaddleOcr::warm_up] on a thread of its own
    pub fn warm_up_in_background(ocr: &Arc<PaddleOcr>, width: i32, height: i32) -> std::thread::JoinHandle<()> {
        let ocr = Arc::clone(ocr);
        std::thread::spawn(move || ocr.warm_up(width, height))
    }

    /// The lines in `picture`; an error if an engine failed
    pub fn read(&self, picture: &Picture) -> Result<Vec<OcrLine>, OcrError> {
        self.read_with(picture, |_| {})
    }

    /// The lines in `picture`; `on_found`: where they are, as soon as they're found, before
    /// they're read (for what shows meanwhile)
    pub fn read_with(&self, picture: &Picture, on_found: impl FnOnce(&[Box])) -> Result<Vec<OcrLine>, OcrError> {
        let found = self.detect(picture)?;
        on_found(&found.iter().map(|f| f.r#box).collect::<Vec<_>>());
        let mut patches: HashMap<Box, Arc<Patch>> = HashMap::new();
        for f in found.iter().filter(|f| f.slant.is_none()) {
            if let Some(patch) = &f.patch {
                patches.insert(f.r#box, Arc::clone(patch));
            }
        }
        let upright = merge(&found.iter().filter(|f| f.slant.is_none()).map(|f| f.r#box).collect::<Vec<_>>())
            .into_iter()
            .map(|b| Found { r#box: b, slant: None, column: false, patch: patches.get(&b).cloned() });
        let mut all: Vec<Found> = upright.chain(found.iter().filter(|f| f.slant.is_some()).cloned()).collect();
        all.sort_by_key(|f| (f.r#box.top, f.r#box.left));
        let mut lines = self.parallel(&all, |found| match (&found.slant, found.column) {
            (Some(slant), true) => self.read_column(picture, slant),
            (Some(slant), false) => self.read_row(picture, slant),
            (None, _) if found.r#box.height() as f64 >= found.r#box.width() as f64 * VERTICAL => {
                self.read_column(picture, &Frame::of(&found.r#box))
            }
            (None, _) => self.read_row(picture, &Frame::of(&found.r#box)),
        })
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
        // The lines long enough to say how far they're turned, for the short ones near them
        let guides: Vec<OcrLine> = all
            .iter()
            .zip(&lines)
            .filter_map(|(found, line)| line.as_ref().filter(|l| !short(found) && l.confidence >= MIN_CONFIDENCE && !is_blank(&l.text)))
            .cloned()
            .collect();
        let shorts: Vec<usize> = (0..all.len()).filter(|&i| short(&all[i])).collect();
        let read_short = self.parallel(&shorts, |&i| self.read_short(picture, &all[i], lines[i].as_ref(), &guides));
        for (i, line) in shorts.into_iter().zip(read_short) {
            lines[i] = line?;
        }
        Ok(lines.into_iter().flatten().filter(|l| l.confidence >= MIN_CONFIDENCE && !is_blank(&l.text)).collect())
    }

    /// `f` of each of `items`, in their order, by [PaddleOcr::workers] threads at once
    fn parallel<T: Sync, R: Send>(&self, items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
        let workers = self.workers.min(items.len());
        if workers <= 1 {
            return items.iter().map(f).collect();
        }
        let next = AtomicUsize::new(0);
        let mut results: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        let mut done = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            if i >= items.len() {
                                break;
                            }
                            done.push((i, f(&items[i])));
                        }
                        done
                    })
                })
                .collect();
            for handle in handles {
                match handle.join() {
                    Ok(done) => {
                        for (i, r) in done {
                            results[i] = Some(r);
                        }
                    }
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
        });
        results.into_iter().map(|r| r.expect("every item read")).collect()
    }

    /// A short word ([short]), read as the recognizer is surest of: upright (`line`, as read), as
    /// far turned as the lines nearest it (`guides`, [NEAR] times its size away at most: a sign's
    /// or a photo's lines are turned alike), which it's read as unless upright is surer by
    /// [NEAR_MARGIN]; or, with no lines near it (a sticker on a photo), as far turned as its own
    /// patch, if that's read about as surely as upright ([OWN_MARGIN]), and only if it's
    /// [OWN_LONG] times as long as it's thick (a lone glyph's axis says nothing). Turned upright,
    /// it's a column if it's taller than wide ([VERTICAL]), or taller and its patch's axis is upright.
    fn read_short(&self, picture: &Picture, found: &Found, line: Option<&OcrLine>, guides: &[OcrLine]) -> Result<Option<OcrLine>, OcrError> {
        let Some(patch) = &found.patch else { return Ok(line.cloned()) };
        let b = &found.r#box;
        let cx = (b.left + b.right) as f64 / 2.0;
        let cy = (b.top + b.bottom) as f64 / 2.0;
        let reach = NEAR * b.width().max(b.height()) as f64;
        let distance =
            |o: &OcrLine| ((o.bounds.left + o.bounds.right) as f64 / 2.0 - cx).hypot((o.bounds.top + o.bounds.bottom) as f64 / 2.0 - cy);
        let mut near: Vec<(f64, &OcrLine)> = guides.iter().map(|g| (distance(g), g)).filter(|(d, _)| *d <= reach).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut near: Vec<f64> = near.iter().take(NEAR_LINES).map(|(_, l)| l.look.as_ref().map_or(0.0, |l| l.angle) as f64).collect();
        near.sort_by(f64::total_cmp);
        let mut candidates: Vec<(f64, f32)> = Vec::new();
        if let Some(&middle) = near.get(near.len() / 2)
            && middle.abs() >= MIN_SLANT
        {
            candidates.push((middle.to_radians(), NEAR_MARGIN));
        }
        // Its own axis only with no lines near it, which say better (a drawing's window read 口 turned
        // among upright speech bubbles), and if it's longer than wide: a lone glyph's says nothing
        // (猫 read surer turned 12°)
        let own = patch.slant();
        let (across, down) = patch.extent(own);
        let long = if patch.column() { down >= across * OWN_LONG } else { across >= down * OWN_LONG };
        if near.is_empty() && long && (MIN_OWN_SLANT..=MAX_SLANT).contains(&own.abs().to_degrees()) {
            candidates.push((own, OWN_MARGIN));
        }
        let mut best = line.cloned();
        let mut best_score = line.filter(|l| !is_blank(&l.text)).map_or(0.0, |l| l.confidence);
        for (angle, margin) in candidates {
            let Some(frame) = patch.frame(angle) else { continue };
            // A column if it's clearly taller than wide, or taller and its patch's axis is upright (入口, short and grown)
            let column = frame.height as f64 >= frame.width as f64 * VERTICAL || patch.column() && frame.height > frame.width;
            let turned = if column { self.read_column(picture, &frame)? } else { self.read_row(picture, &frame)? };
            let Some(turned) = turned else { continue };
            if is_blank(&turned.text) {
                continue;
            }
            let score = turned.confidence + margin;
            if score > best_score {
                best = Some(turned);
                best_score = score;
            }
        }
        Ok(best)
    }

    /// The lines in `area` of `picture` (an area marked by hand), read from it alone, at
    /// [PaddleOcr::AREA_ZOOMS]
    pub fn read_area(&self, picture: &Picture, area: &Box) -> Result<Vec<OcrLine>, OcrError> {
        self.read_area_with(picture, area, &Self::AREA_ZOOMS)
    }

    /// The lines in `area` of `picture` (an area marked by hand), read from it alone. The detector
    /// looks for text in a picture at most `side` pixels long, so in a whole phone screen at 40%
    /// of its size, where small text is too small to find; an area is read as it is and made
    /// bigger (`zooms`, as long as [MAX_AREA_SIDE] at most), and the reading the recognizer is
    /// surest of kept. A margin around it shows the detector the edges of the text in it; lines
    /// whose middle is outside it are left out. Where they are in `picture`.
    pub fn read_area_with(&self, picture: &Picture, area: &Box, zooms: &[f32]) -> Result<Vec<OcrLine>, OcrError> {
        let inside = Box::new(area.left.max(0), area.top.max(0), picture.width.min(area.right), picture.height.min(area.bottom));
        if inside.width() < MIN_AREA || inside.height() < MIN_AREA {
            return Ok(Vec::new());
        }
        let margin = MIN_AREA_MARGIN.max(inside.width().min(inside.height()) / AREA_MARGIN);
        let around = Box::new(
            (inside.left - margin).max(0),
            (inside.top - margin).max(0),
            picture.width.min(inside.right + margin),
            picture.height.min(inside.bottom + margin),
        );
        let cut = picture.crop(&around);
        let read = |zoom: f32| -> Result<Vec<OcrLine>, OcrError> {
            let bigger = if zoom > 1.0 {
                Cow::Owned(cut.scaled(round_f32(cut.width as f32 * zoom), round_f32(cut.height as f32 * zoom)))
            } else {
                Cow::Borrowed(&cut)
            };
            // Its own size over the zoom's rounded one, so the lines' edges land where they were
            let back = cut.width as f32 / bigger.width as f32;
            Ok(self
                .read(&bigger)?
                .into_iter()
                .map(|l| l.mapped(back, around.left as f32, around.top as f32))
                .filter(|l| inside.contains_point((l.bounds.left + l.bounds.right) / 2, (l.bounds.top + l.bounds.bottom) / 2))
                .collect())
        };
        let most = MAX_AREA_SIDE as f32 / cut.width.max(cut.height) as f32;
        // How sure the recognizer is of a reading, by its characters; nothing read, least of all
        let sureness = |lines: &[OcrLine]| {
            if lines.is_empty() {
                -1.0
            } else {
                lines.iter().map(|l| l.confidence as f64 * utf16_len(&l.text) as f64).sum::<f64>()
                    / 1.max(lines.iter().map(|l| utf16_len(&l.text)).sum::<usize>()) as f64
            }
        };
        let mut chosen: Vec<f32> = zooms.iter().copied().filter(|&z| z <= 1.0 || z <= most).collect();
        if chosen.is_empty() {
            chosen.push(1.0);
        }
        // The zooms read at once: an area has a line or two, too few to keep the workers busy
        // reading lines at once, and the recognizer runs each on one thread then (the Kotlin's
        // ONNX Runtime ran them one after another, each on several). The same readings as one after another.
        let readings: Vec<Result<Vec<OcrLine>, OcrError>> = if self.workers > 1 && chosen.len() > 1 {
            std::thread::scope(|scope| {
                let read = &read;
                let reading: Vec<_> = chosen.iter().map(|&zoom| scope.spawn(move || read(zoom))).collect();
                reading.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
            })
        } else {
            chosen.iter().map(|&zoom| read(zoom)).collect()
        };
        // Kotlin's maxBy: the first of the surest
        let mut best: Option<(f64, Vec<OcrLine>)> = None;
        for lines in readings {
            let lines = lines?;
            let score = sureness(&lines);
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, lines));
            }
        }
        Ok(best.map(|(_, lines)| lines).unwrap_or_default())
    }

    /// The lines: the pixels the detector takes for text, by the patches they make, grown as
    /// PaddleOCR grows them. A patch much longer than thick, at a slant (its pixels' main axis),
    /// is a row or column turned by that much.
    pub(crate) fn detect(&self, picture: &Picture) -> Result<Vec<Found>, OcrError> {
        let (w, h) = self.detector_size(picture.width, picture.height);
        let scaled = picture.scaled(w, h);
        let n = (w * h) as usize;
        let mut input = vec![0f32; 3 * n];
        // Blue, green, red, as PaddleOCR reads pictures (OpenCV), with ImageNet's mean and deviation in that order
        for c in 0..3 {
            let shift = c as i32 * 8;
            let mean = MEAN[c];
            let std = STD[c];
            for i in 0..n {
                input[c * n + i] = (((scaled.pixels[i] >> shift) & 0xff) as f32 / 255.0 - mean) / std;
            }
        }
        let probability = self.detector.run(&input, &[1, 3, h as usize, w as usize])?.values;
        if probability.len() < n {
            return Err(OcrError(format!("the detector gave {} values for {n} pixels", probability.len())));
        }
        let mut seen = vec![false; n];
        let mut stack = vec![0i32; n];
        let mut members = vec![0i32; n];
        let mut boxes = Vec::new();
        let sx = picture.width as f64 / w as f64;
        let sy = picture.height as f64 / h as f64;
        for start in 0..n {
            if seen[start] || probability[start] <= TEXT {
                continue;
            }
            let mut top = 0usize;
            stack[top] = start as i32;
            top += 1;
            seen[start] = true;
            let (mut left, mut up, mut right, mut down) = (w, h, 0, 0);
            let mut sum = 0.0f64;
            let mut count = 0usize;
            while top > 0 {
                top -= 1;
                let i = stack[top];
                members[count] = i;
                let x = i % w;
                let y = i / w;
                left = left.min(x);
                right = right.max(x);
                up = up.min(y);
                down = down.max(y);
                sum += probability[i as usize] as f64;
                count += 1;
                let mut visit = |j: i32| {
                    if !seen[j as usize] && probability[j as usize] > TEXT {
                        seen[j as usize] = true;
                        stack[top] = j;
                        top += 1;
                    }
                };
                if x > 0 {
                    visit(i - 1);
                }
                if x < w - 1 {
                    visit(i + 1);
                }
                if y > 0 {
                    visit(i - w);
                }
                if y < h - 1 {
                    visit(i + w);
                }
            }
            let bw = right - left + 1;
            let bh = down - up + 1;
            if bw.min(bh) < 3 || sum / (count as f64) < BOX_SCORE {
                continue;
            }
            // The detector marks a line's middle; PaddleOCR grows it by area × 1.5 / perimeter
            let grow = (bw * bh) as f64 * UNCLIP / (2.0 * (bw + bh) as f64);
            let r#box = Box::new(
                (((left as f64 - grow) * sx) as i32).max(0),
                (((up as f64 - grow) * sy) as i32).max(0),
                (((right as f64 + 1.0 + grow) * sx) as i32).min(picture.width),
                (((down as f64 + 1.0 + grow) * sy) as i32).min(picture.height),
            );
            if r#box.width() < 5 || r#box.height() < 5 {
                continue;
            }
            let patch = (count >= 20).then(|| Arc::new(Patch::new(members[..count].to_vec(), w, sx, sy)));
            match patch.as_ref().and_then(|p| self.slant(picture, p)) {
                Some((frame, column)) => boxes.push(Found { r#box, slant: Some(frame), column, patch: None }),
                None => boxes.push(Found { r#box, slant: None, column: false, patch }),
            }
        }
        Ok(boxes)
    }

    /// The row or column `patch` is, turned upright, and whether it's a column, if it's at a
    /// slant: much longer than thick ([LONG], [LONG_COLUMN]), turned by [MAX_SLANT] at most, and
    /// enough that its far end strays across it by [DRIFT] of its thickness (and by [MIN_SLANT]
    /// at least). Grown as PaddleOCR grows a line. A column's main axis is near upright: it's
    /// turned by that axis's slant from upright, its picture's x across it, or by as much as the
    /// gaps between its glyphs in `picture` say (`column_slant`).
    fn slant(&self, picture: &Picture, patch: &Patch) -> Option<(Frame, bool)> {
        let column = patch.column();
        // The patch turned upright by `angle`, if it's a line turned enough to read so
        let frame = |angle: f64| -> Option<Frame> {
            let degrees = angle.abs().to_degrees();
            if !(MIN_SLANT..=MAX_SLANT).contains(&degrees) {
                return None;
            }
            let (across, down) = patch.extent(angle);
            let length = if column { down } else { across };
            let thickness = if column { across } else { down };
            if length < thickness * (if column { LONG_COLUMN } else { LONG }) {
                return None;
            }
            if length * angle.sin().abs() < thickness * DRIFT {
                return None;
            }
            patch.frame(angle)
        };
        let estimate = frame(patch.slant())?;
        if !column {
            return Some((estimate, false));
        }
        let angle = column_slant(picture, &estimate);
        (if angle == estimate.angle { Some(estimate) } else { frame(angle) }).map(|f| (f, true))
    }

    /// One line of horizontal text, cut out of `picture` as `frame` says: its characters where the recognizer read them
    fn read_row(&self, picture: &Picture, frame: &Frame) -> Result<Option<OcrLine>, OcrError> {
        let crop = frame.cut(picture);
        let (read, steps) = self.recognize(&crop)?;
        if read.is_empty() {
            return Ok(None);
        }
        let mut ink = Ink::new(&crop);
        let (cw, ch) = (crop.width, crop.height);
        let profile: Vec<i32> = (0..cw).map(|x| (0..ch).filter(|&y| ink.mask[(y * cw + x) as usize]).count() as i32).collect();
        let first_ink = profile.iter().position(|&p| p > 0).map_or(0, |p| p as i32);
        let last_ink = profile.iter().rposition(|&p| p > 0).map_or(cw - 1, |p| p as i32);
        let centres: Vec<f32> = read.iter().map(|r| (r.first + r.last + 1) as f32 / 2.0 * cw as f32 / steps as f32).collect();
        let (c_first, c_last) = (centres[0], centres[centres.len() - 1]);
        let pitch = if centres.len() > 1 { (c_last - c_first) / (centres.len() - 1) as f32 } else { ch as f32 };
        // Between two characters, the column with least ink, the one nearest the middle of those
        let mut edges = vec![0f32; read.len() + 1];
        edges[0] = (first_ink as f32).max(c_first - pitch).min(c_first);
        edges[read.len()] = (last_ink as f32 + 1.0).min(c_last + pitch).max(c_last);
        for i in 1..read.len() {
            let from = centres[i - 1] as i32;
            let to = from.max(centres[i] as i32);
            let middle = (centres[i - 1] + centres[i]) / 2.0;
            let mut best = middle;
            let mut best_cost = f32::MAX;
            for x in from..=to.min(cw - 1) {
                let cost = profile[x as usize] as f32 + (x as f32 + 0.5 - middle).abs() / 1f32.max(pitch) * 0.5;
                if cost < best_cost {
                    best_cost = cost;
                    best = x as f32 + 0.5;
                }
            }
            edges[i] = best;
        }
        // Each character's ink, not a neighbouring line's strokes reaching into the box from above or below
        ink.drop_touching_top_and_bottom();
        let mask = symbols::Mask { ink: &ink.mask, width: cw };
        // Marks the recognizer read nothing at (※, ○, ◆; [symbols]), before, between or after the characters it read
        let kept: Vec<i32> = (0..cw).map(|x| (0..ch).filter(|&y| ink.mask[(y * cw + x) as usize]).count() as i32).collect();
        let inked_rows: Vec<i32> = (0..ch).filter(|&y| (0..cw).any(|x| ink.mask[(y * cw + x) as usize])).collect();
        let size = match (inked_rows.first(), inked_rows.last()) {
            (Some(&top), Some(&bottom)) => (bottom + 1 - top) as f32,
            _ => ch as f32,
        };
        let mut lefts: Vec<f32> = edges[..read.len()].to_vec();
        let mut rights: Vec<f32> = edges[1..].to_vec();
        let mut marks: Vec<(usize, char, i32, i32)> = Vec::new();
        for (from, to) in symbols::unread(&kept, &centres, size) {
            let Some(mark) = symbols::mark(&mask, [from, to, 0, ch]) else { continue };
            let at = centres.iter().filter(|&&c| c < (from + to) as f32 / 2.0).count();
            if at > 0 {
                rights[at - 1] = rights[at - 1].min(from as f32);
            }
            if at < read.len() {
                lefts[at] = lefts[at].max(to as f32);
            }
            marks.push((at, mark, from, to));
        }
        let mut glyphs: Vec<Glyph> = read
            .iter()
            .enumerate()
            .map(|(i, character)| {
                let position = (!is_blank(&character.text)).then(|| frame.bounds(lefts[i], 0.0, rights[i], ch as f32));
                let cell = position.map(|_| [lefts[i] as i32, rights[i].ceil() as i32, 0, ch]);
                // A mark misread as a character like it (※ as 米)
                let text = match cell.and_then(|cell| symbols::misread(&character.text, &mask, cell)) {
                    Some(mark) => mark.to_string(),
                    None => character.text.clone(),
                };
                Glyph { text, position, cell, alternatives: character.alternatives.clone() }
            })
            .collect();
        for &(at, mark, from, to) in marks.iter().rev() {
            let position = Some(frame.bounds(from as f32, 0.0, to as f32, ch as f32));
            glyphs.insert(at, Glyph { text: mark.to_string(), position, cell: Some([from, to, 0, ch]), alternatives: Vec::new() });
        }
        let (text, characters, cells, alternatives) = spelled(glyphs);
        let look = looks(&ink, &cells, false, frame.inset).map(|look| TextLook {
            glyphs: look.glyphs.iter().map(|g| g.as_ref().map(|g| frame.upright(g))).collect(),
            angle: frame.angle.to_degrees() as f32,
            alternatives,
            ..look
        });
        Ok(Some(OcrLine { text, bounds: bounds(picture, frame), characters, vertical: false, confidence: average(&read), look }))
    }

    /// One column of vertical text, read as its glyphs laid out side by side. The column's ink is
    /// cut into glyphs at the rows without any: strokes closer together than a glyph is wide
    /// (三's, 待's) are one glyph, small kana and punctuation one of their own. Ink touching the
    /// column's left or right edge isn't its (a speech bubble's outline). ー, 〜 and ︙, which
    /// stand on end in a column, are turned to lie as they do in a line. Cut out of `picture` as
    /// `frame` says, upright.
    ///
    /// Glyphs with a pale part (a radical in light blue or grey) are only ink where they're dark,
    /// so the column is cut and drawn without the pale parts (16% of a test page's characters
    /// read). If the column's ink less unlike its background ([PALE_INK]) is cut otherwise, and
    /// some of it is apart from the darker ink ([pale_share]: a stroke's soft edge or a JPEG's
    /// ringing around it is beside it), the column is read with that ink too, and that reading
    /// kept if the recognizer is sure of it ([PALE_SURE]) and surer than of the other by
    /// [PALE_MARGIN]: an inscription on a stone in a photo, all of it pale, read no better than
    /// half sure with it. A column without pale parts is read once, as before, and only scanned
    /// once more for them (a few milliseconds a screen on the emulator).
    fn read_column(&self, picture: &Picture, frame: &Frame) -> Result<Option<OcrLine>, OcrError> {
        let crop = frame.cut(picture);
        let mut ink = Ink::new(&crop);
        ink.drop_touching_sides();
        let dark = layout(crop.width, crop.height, &ink.mask);
        let pale = pale_mask(&crop, ink.background);
        let line = self.read_column_with(picture, &crop, frame, &ink)?;
        let Some(dark) = dark else { return Ok(line) };
        if cut_alike(&dark, layout(crop.width, crop.height, &pale).as_ref()) || pale_share(crop.width, &ink.mask, &pale) < PALE_SHARE {
            return Ok(line);
        }
        let mut paler = Ink::with_threshold(&crop, PALE_INK);
        paler.drop_touching_sides();
        let read = line.as_ref().filter(|l| !is_blank(&l.text)).map(|l| l.confidence);
        let read_paler = self.read_column_with(picture, &crop, frame, &paler)?.filter(|l| !is_blank(&l.text));
        Ok(match read_paler {
            Some(paler) if paler.confidence >= PALE_SURE && read.is_none_or(|c| paler.confidence > c + PALE_MARGIN) => Some(paler),
            _ => line,
        })
    }

    /// The column cut out of `picture` as `crop`, read with `ink` (without what touches the column's sides)
    fn read_column_with(&self, picture: &Picture, crop: &Picture, frame: &Frame, ink: &Ink<'_>) -> Result<Option<OcrLine>, OcrError> {
        let w = crop.width;
        let ch = crop.height;
        let mask = &ink.mask;
        let at = |x: i32, y: i32| mask[(y * w + x) as usize];
        // Read with paler ink, the glyph keeps all its pixels but others' (a stroke's softest edge too)
        let whole = ink.threshold < INK;
        let keep = |x: i32, y: i32| {
            let i = (y * w + x) as usize;
            mask[i] || whole && !ink.dropped[i]
        };
        let columns: Vec<i32> = (0..w).filter(|&x| (0..ch).any(|y| at(x, y))).collect();
        let (Some(&x0), Some(&last)) = (columns.first(), columns.last()) else { return Ok(None) };
        let x1 = last + 1;
        let glyph = x1 - x0;
        let rows: Vec<bool> = (0..ch).map(|y| (x0..x1).any(|x| at(x, y))).collect();
        // Runs of rows with ink (first, last), then glyphs of runs
        let mut runs: Vec<(i32, i32)> = Vec::new();
        let mut y = 0;
        while y < ch {
            if !rows[y as usize] {
                y += 1;
                continue;
            }
            let start = y;
            while y < ch && rows[y as usize] {
                y += 1;
            }
            runs.push((start, y - 1));
        }
        // How big a glyph is, for which strokes are one's: the column's width; turned upright, the
        // widest run's, since what's left of its slant widens the column (い would take う's dot)
        let size = if frame.angle == 0.0 {
            glyph
        } else {
            runs.iter()
                .map(|&(first, last)| (x0..x1).filter(|&x| (first..=last).any(|yy| at(x, yy))).count() as i32)
                .max()
                .expect("a run of ink")
        };
        let mut cells: Vec<Vec<(i32, i32)>> = Vec::new();
        for run in runs {
            match cells.last_mut() {
                Some(cell) if (run.1 + 1 - cell[0].0) as f64 <= size as f64 * GLYPH_SPAN => cell.push(run),
                _ => cells.push(vec![run]),
            }
        }
        let pad = 2.max(glyph / 4);
        let gap = 1.max(glyph / 8);
        let height = glyph + 2 * pad;
        let count = cells.len() as i32;
        let width = 2 * pad + count * glyph + (count - 1) * gap;
        let mut line = vec![ink.background; width as usize * height as usize];
        for (k, cell) in cells.iter().enumerate() {
            let top = cell[0].0;
            let bottom = cell[cell.len() - 1].1 + 1;
            let part_pixels = (0..glyph * (bottom - top))
                .map(|i| {
                    let px = x0 + i % glyph;
                    let py = top + i / glyph;
                    if keep(px, py) { crop.get(px, py) } else { ink.background }
                })
                .collect();
            let mut part = Picture::new(glyph, bottom - top, part_pixels);
            let ink_width = (0..glyph).filter(|&x| (top..bottom).any(|yy| at(x0 + x, yy))).count() as i32;
            let run_heights: Vec<i32> = cell.iter().map(|r| r.1 - r.0 + 1).collect();
            let longest = run_heights.iter().copied().max().unwrap_or(0);
            let shortest = run_heights.iter().copied().min().unwrap_or(0);
            // Not a glyph on its own: a lone bar is more likely 1 or | (a count beside an icon) than ー
            if cells.len() > 1 && ink_width > 0 && (bottom - top) as f64 >= ink_width as f64 * THIN && longest < 2 * shortest {
                part = part.turned_left();
            }
            if part.width > glyph || part.height > glyph {
                let f = glyph as f32 / part.width.max(part.height) as f32;
                part = part.scaled(1.max((part.width as f32 * f) as i32), 1.max((part.height as f32 * f) as i32));
            }
            let cell_x = pad + k as i32 * (glyph + gap);
            // Small kana and punctuation sit low in a line, as in horizontal text
            let small = (part.width.max(part.height) as f64) < glyph as f64 * SMALL;
            let px = if small { cell_x + (glyph - part.width) / 4 } else { cell_x + (glyph - part.width) / 2 };
            let py = if small { pad + glyph - part.height } else { pad + (glyph - part.height) / 2 };
            for yy in 0..part.height {
                for xx in 0..part.width {
                    line[((py + yy) * width + px + xx) as usize] = part.get(xx, yy);
                }
            }
        }
        let (read, steps) = self.recognize(&Picture::new(width, height, line))?;
        if read.is_empty() {
            return Ok(None);
        }
        let mask = symbols::Mask { ink: mask, width: w };
        let span = |k: usize| (cells[k][0].0, cells[k][cells[k].len() - 1].1 + 1);
        let mut glyphs: Vec<(usize, Glyph)> = Vec::new();
        for character in &read {
            let x = (character.first + character.last + 1) as f32 / 2.0 * width as f32 / steps as f32;
            let k = (((x - pad as f32) / (glyph + gap) as f32) as i32).clamp(0, count - 1) as usize;
            let value = vertical_form(&character.text).unwrap_or(&character.text);
            let (cell_top, cell_bottom) = span(k);
            let position = (!is_blank(value)).then(|| frame.bounds(x0 as f32, cell_top as f32, x1 as f32, cell_bottom as f32));
            let cell = position.map(|_| [x0, x1, cell_top, cell_bottom]);
            // A mark misread as a character like it (※ as 米)
            let text = match cell.and_then(|cell| symbols::misread(value, &mask, cell)) {
                Some(mark) => mark.to_string(),
                None => value.to_string(),
            };
            let alternatives = character.alternatives.iter().map(|a| vertical_form(a).unwrap_or(a).to_string()).collect();
            glyphs.push((k, Glyph { text, position, cell, alternatives }));
        }
        // Marks the recognizer read nothing at (※, ○, ◆; [symbols]): glyphs no character was read at
        for k in 0..cells.len() {
            if glyphs.iter().any(|(at, _)| *at == k) {
                continue;
            }
            let (cell_top, cell_bottom) = span(k);
            if let Some(mark) = symbols::mark(&mask, [x0, x1, cell_top, cell_bottom]) {
                let position = Some(frame.bounds(x0 as f32, cell_top as f32, x1 as f32, cell_bottom as f32));
                let at = glyphs.iter().position(|(other, _)| *other > k).unwrap_or(glyphs.len());
                let cell = Some([x0, x1, cell_top, cell_bottom]);
                glyphs.insert(at, (k, Glyph { text: mark.to_string(), position, cell, alternatives: Vec::new() }));
            }
        }
        let (text, characters, glyph_cells, alternatives) = spelled(glyphs.into_iter().map(|(_, g)| g).collect());
        let look = looks(ink, &glyph_cells, true, frame.inset).map(|look| TextLook {
            glyphs: look.glyphs.iter().map(|g| g.as_ref().map(|g| frame.upright(g))).collect(),
            angle: frame.angle.to_degrees() as f32,
            alternatives,
            ..look
        });
        Ok(Some(OcrLine { text, bounds: bounds(picture, frame), characters, vertical: true, confidence: average(&read), look }))
    }

    /// What `picture` of one character (handwriting's, `japanese::handwriting::picture`) may be:
    /// the `count` characters the recognizer finds likeliest anywhere along it, the likeliest first,
    /// of those it may read
    pub fn read_character(&self, picture: &Picture, count: usize) -> Result<Vec<String>, OcrError> {
        let (values, steps, classes) = self.recognizer_output(picture)?;
        let class_count = classes.min(self.classes.len());
        let mut best: Vec<(f32, usize)> = (1..class_count.saturating_sub(1))
            .filter(|&k| self.allowed[k])
            .map(|k| ((0..steps).map(|t| values[t * classes + k]).fold(0.0, f32::max), k))
            .filter(|&(p, _)| p > 0.0)
            .collect();
        best.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        Ok(best.into_iter().take(count).map(|(_, k)| self.classes[k].clone()).collect())
    }

    /// The characters read in `line`, and how many steps the recognizer took along it
    fn recognize(&self, line: &Picture) -> Result<(Vec<Read>, i32), OcrError> {
        let (values, steps, count) = self.recognizer_output(line)?;
        Ok((self.decode(&values, steps, count), steps as i32))
    }

    /// The recognizer's output for `line`: each step's likelihood of each class, how many steps, how many classes
    fn recognizer_output(&self, line: &Picture) -> Result<(Vec<f32>, usize, usize), OcrError> {
        let w = 16.max((REC_HEIGHT as f64 * line.width as f64 / line.height as f64).ceil() as i32);
        let scaled = line.scaled(w, REC_HEIGHT);
        let n = (w * REC_HEIGHT) as usize;
        let mut input = vec![0f32; 3 * n];
        for c in 0..3 {
            let shift = c as i32 * 8;
            for i in 0..n {
                input[c * n + i] = (((scaled.pixels[i] >> shift) & 0xff) as f32 / 255.0 - 0.5) / 0.5;
            }
        }
        let output = self.recognizer.run(&input, &[1, 3, REC_HEIGHT as usize, w as usize])?;
        let (Some(&steps), Some(&count)) = (output.shape.get(1), output.shape.get(2)) else {
            return Err(OcrError(format!("the recognizer gave an output of shape {:?}", output.shape)));
        };
        if output.values.len() < steps * count {
            return Err(OcrError(format!("the recognizer gave {} values for its shape {:?}", output.values.len(), output.shape)));
        }
        Ok((output.values, steps, count))
    }

    /// CTC: at each step the likeliest class it may read; repeats are one character, blanks none.
    /// Each character's alternatives: the other classes likeliest at its steps, each at least
    /// [MIN_ALTERNATIVE] likely somewhere there.
    fn decode(&self, values: &[f32], steps: usize, count: usize) -> Vec<Read> {
        let mut read: Vec<Read> = Vec::new();
        let mut previous = 0;
        let class_count = count.min(self.classes.len());
        for t in 0..steps {
            let mut best = 0;
            let mut probability = -1f32;
            for k in 0..class_count {
                let p = values[t * count + k];
                if p > probability && self.allowed[k] {
                    probability = p;
                    best = k;
                }
            }
            if best != 0 && best == previous {
                if let Some(current) = read.last_mut() {
                    current.last = t as i32;
                }
            } else if best != 0 {
                read.push(Read {
                    text: self.classes[best].clone(),
                    first: t as i32,
                    last: t as i32,
                    probability,
                    others: IndexMap::new(),
                    alternatives: Vec::new(),
                });
            }
            previous = best;
            if best == 0 {
                continue;
            }
            let Some(current) = read.last_mut() else { continue };
            for k in 1..class_count.saturating_sub(1) {
                let p = values[t * count + k];
                if k != best && p >= MIN_ALTERNATIVE && self.allowed[k] && p > current.others.get(&k).copied().unwrap_or(0.0) {
                    current.others.insert(k, p);
                }
            }
        }
        for character in &mut read {
            // As Kotlin sorts a HashMap<Int, Float>'s entries: equally likely ones in its order
            let mut keys: Vec<ClassKey> = character.others.keys().map(|&k| ClassKey(k)).collect();
            java_hash::order(&mut keys);
            keys.sort_by(|a, b| character.others[&b.0].total_cmp(&character.others[&a.0]));
            let mut alternatives: Vec<String> = Vec::new();
            for key in keys {
                let name = &self.classes[key.0];
                if *name != character.text && !is_blank(name) && !alternatives.contains(name) {
                    alternatives.push(name.clone());
                }
                if alternatives.len() == ALTERNATIVES {
                    break;
                }
            }
            character.alternatives = alternatives;
        }
        read
    }
}

/// What a line reads at one glyph: its `text` (a character, rarely more), where it is in the
/// picture, its `cell` in the line's cut-out picture (for its looks) and what else it may be
struct Glyph {
    text: String,
    position: Option<BoxF>,
    cell: Option<[i32; 4]>,
    alternatives: Vec<String>,
}

/// A line's `glyphs` as its text and, character by character, their positions, cells and
/// alternatives; a ring read as 〇 at its start as ○ ([symbols::ring_at_start])
#[allow(clippy::type_complexity)]
fn spelled(mut glyphs: Vec<Glyph>) -> (String, Vec<Option<BoxF>>, Vec<Option<[i32; 4]>>, Vec<Vec<String>>) {
    let shown: Vec<usize> = (0..glyphs.len()).filter(|&i| !is_blank(&glyphs[i].text)).collect();
    if let Some(&first) = shown.first() {
        let next = shown.get(1).and_then(|&i| glyphs[i].text.chars().next());
        if symbols::ring_at_start(&glyphs[first].text, next) {
            glyphs[first].text = "○".to_string();
        }
    }
    let mut text = String::new();
    let mut characters = Vec::new();
    let mut cells = Vec::new();
    let mut alternatives = Vec::new();
    for glyph in glyphs {
        text.push_str(&glyph.text);
        for _ in glyph.text.chars() {
            characters.push(glyph.position);
            cells.push(glyph.cell);
            alternatives.push(glyph.alternatives.clone());
        }
    }
    (text, characters, cells, alternatives)
}

/// The average of the characters' probabilities (Kotlin's `average()`: summed as doubles)
fn average(read: &[Read]) -> f32 {
    (read.iter().map(|r| r.probability as f64).sum::<f64>() / read.len() as f64) as f32
}

/// Whether `found` is a word too short for its patch to say how far it's turned ([LONG], [LONG_COLUMN])
fn short(found: &Found) -> bool {
    let b = &found.r#box;
    found.patch.is_some()
        && found.slant.is_none()
        && if b.height() > b.width() {
            (b.height() as f64) < b.width() as f64 * LONG_COLUMN
        } else {
            (b.width() as f64) < b.height() as f64 * LONG
        }
}

/// How far the column of text in `estimate` (its patch turned upright by its main axis) of
/// `picture` is turned (radians, clockwise): as much as `estimate` or near it, where its ink is
/// sharpest, both along it (clear gaps between its glyphs, rows without ink) and across it
/// (straight sides), if that's clearly sharper than upright ([COLUMN_GAIN]); else upright. A
/// patch's axis is no sure guide to a column's slant: a column of kana narrower than its
/// kanji, or ending in 、 or ……, which sit to one side, has a patch at a slant.
fn column_slant(picture: &Picture, estimate: &Frame) -> f64 {
    // Wider than the column, so its glyphs aren't cut off where `estimate` is off
    let pad = estimate.width as f32 * COLUMN_PAD;
    let crop = Frame::new(
        estimate.x0 - pad * estimate.angle.cos() as f32,
        estimate.y0 - pad * estimate.angle.sin() as f32,
        estimate.angle,
        round_f32(estimate.width as f32 + 2.0 * pad),
        estimate.height,
        0,
    )
    .cut(picture);
    let mut ink = Ink::new(&crop);
    ink.drop_touching_sides();
    let mut xs: Vec<f32> = Vec::new();
    let mut ys: Vec<f32> = Vec::new();
    for (i, &m) in ink.mask.iter().enumerate() {
        if m {
            let i = i as i32;
            xs.push((i % crop.width) as f32 + 0.5 - crop.width as f32 / 2.0);
            ys.push((i / crop.width) as f32 + 0.5 - crop.height as f32 / 2.0);
        }
    }
    if xs.is_empty() {
        return 0.0;
    }
    // How sharp the ink is turned by `turn` more: the sums of the squares of how much of it is in each row along the column and each across it
    let half = (crop.width + crop.height) / 2 + 1;
    let size = 2 * half;
    let mut rows = vec![0i32; size as usize];
    let mut across = vec![0i32; size as usize];
    let mut sharpness = |turn: f64| -> f64 {
        rows.fill(0);
        across.fill(0);
        let c = turn.cos() as f32;
        let s = turn.sin() as f32;
        for k in 0..xs.len() {
            rows[((half as f32 - xs[k] * s + ys[k] * c) as i32).clamp(0, size - 1) as usize] += 1;
            across[((half as f32 + xs[k] * c + ys[k] * s) as i32).clamp(0, size - 1) as usize] += 1;
        }
        rows.iter().map(|&r| r as f64 * r as f64).sum::<f64>() * across.iter().map(|&a| a as f64 * a as f64).sum::<f64>()
    };
    let step = COLUMN_STEP.to_radians();
    // Kotlin's maxByOrNull: the first of the sharpest
    let mut best: Option<(f64, f64)> = None;
    for k in -COLUMN_STEPS..=COLUMN_STEPS {
        let angle = estimate.angle + k as f64 * step;
        if angle.abs().to_degrees() > MAX_SLANT {
            continue;
        }
        let sharp = sharpness(angle - estimate.angle);
        if best.is_none_or(|(_, s)| sharp > s) {
            best = Some((angle, sharp));
        }
    }
    let Some((best, _)) = best else { return 0.0 };
    if sharpness(best - estimate.angle) >= sharpness(-estimate.angle) * COLUMN_GAIN { best } else { 0.0 }
}

/// How the text whose `ink` it is looks (`text_looks`), its characters in `cells`, measured
/// `inset` pixels in from its picture's edges; its glyphs where they are in the picture
fn looks(ink: &Ink, cells: &[Option<[i32; 4]>], sides: bool, inset: i32) -> Option<TextLook> {
    let picture = ink.for_looks();
    let others = ink.others_for_looks();
    let w = picture.width;
    if inset <= 0 || w <= 4 * inset || picture.height <= 4 * inset {
        return text_looks::measure(&picture, &ink.mask, &others, ink.background, cells, sides);
    }
    let r#box = Box::new(inset, inset, w - inset, picture.height - inset);
    let (bw, bh) = (r#box.width(), r#box.height());
    let inner = |a: &[bool]| -> Vec<bool> { (0..bw * bh).map(|i| a[((inset + i / bw) * w + inset + i % bw) as usize]).collect() };
    let moved: Vec<Option<[i32; 4]>> = cells
        .iter()
        .map(|cell| cell.map(|c| [(c[0] - inset).clamp(0, bw), (c[1] - inset).clamp(0, bw), (c[2] - inset).clamp(0, bh), (c[3] - inset).clamp(0, bh)]))
        .collect();
    let by = inset as f32;
    text_looks::measure(&picture.crop(&r#box), &inner(&ink.mask), &inner(&others), ink.background, &moved, sides).map(|look| TextLook {
        glyphs: look.glyphs.iter().map(|g| g.map(|g| BoxF::new(g.left + by, g.top + by, g.right + by, g.bottom + by))).collect(),
        ..look
    })
}

/// The box around `frame`'s line, inside `picture`
fn bounds(picture: &Picture, frame: &Frame) -> Box {
    let all = frame.bounds(0.0, 0.0, frame.width as f32, frame.height as f32);
    Box::new(
        (all.left as i32).max(0),
        (all.top as i32).max(0),
        (all.right.ceil() as i32).min(picture.width),
        (all.bottom.ceil() as i32).min(picture.height),
    )
}

/// Characters read as their forms for vertical text
fn vertical_form(text: &str) -> Option<&'static str> {
    Some(match text {
        "︙" => "…",
        "︰" => "‥",
        "﹁" => "「",
        "﹂" => "」",
        "﹃" => "『",
        "﹄" => "』",
        "︵" => "（",
        "︶" => "）",
        _ => return None,
    })
}

/// Where a column's ink (`mask`, `w` by `h` pixels) is: its first and last column of ink (x0,
/// x1), how many glyphs it's cut into (as [PaddleOcr::read_column] cuts them), how many rows
/// have ink and how many runs of them. None without any ink.
fn layout(w: i32, h: i32, mask: &[bool]) -> Option<[i32; 5]> {
    let mut x0 = w;
    let mut x1 = -1;
    let mut rows = vec![false; h as usize];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            if mask[(row + x) as usize] {
                rows[y as usize] = true;
                x0 = x0.min(x);
                x1 = x1.max(x);
            }
        }
    }
    if x1 < 0 {
        return None;
    }
    x1 += 1;
    let (mut glyphs, mut runs, mut inked) = (0, 0, 0);
    let mut glyph_start = -1;
    let mut y = 0;
    while y < h {
        if !rows[y as usize] {
            y += 1;
            continue;
        }
        let start = y;
        while y < h && rows[y as usize] {
            y += 1;
        }
        runs += 1;
        inked += y - start;
        if glyph_start < 0 || (y - glyph_start) as f64 > (x1 - x0) as f64 * GLYPH_SPAN {
            glyphs += 1;
            glyph_start = start;
        }
    }
    Some([x0, x1, glyphs, inked, runs])
}

/// Whether a column's ink cut as `dark` and its paler ink cut as `pale` ([layout]) are cut
/// alike: as many glyphs, as wide (an eighth of its width either way), and no more rows of ink
/// than a stroke's soft edges add (a row above and below each run)
fn cut_alike(dark: &[i32; 5], pale: Option<&[i32; 5]>) -> bool {
    let Some(pale) = pale else { return true };
    let slack = 1.max((dark[1] - dark[0]) / 8);
    dark[2] == pale[2] && (dark[0] - pale[0]).abs() <= slack && (dark[1] - pale[1]).abs() <= slack && pale[3] <= dark[3] + 2 * dark[4] + slack
}

/// `crop`'s pixels more than [PALE_INK] unlike `background` (the largest difference of a
/// channel, as [Ink]'s), without those connected to its left or right edge
fn pale_mask(crop: &Picture, background: i32) -> Vec<bool> {
    let w = crop.width as usize;
    let h = crop.height as usize;
    let pixels = &crop.pixels;
    let br = (background >> 16) & 0xff;
    let bg = (background >> 8) & 0xff;
    let bb = background & 0xff;
    let mut mask: Vec<bool> = pixels
        .iter()
        .map(|&p| (((p >> 16) & 0xff) - br).abs() > PALE_INK || (((p >> 8) & 0xff) - bg).abs() > PALE_INK || ((p & 0xff) - bb).abs() > PALE_INK)
        .collect();
    if w == 0 {
        return mask;
    }
    let mut stack: Vec<usize> = Vec::new();
    for y in 0..h {
        let left = y * w;
        if mask[left] {
            mask[left] = false;
            stack.push(left);
        }
        let right = left + w - 1;
        if mask[right] {
            mask[right] = false;
            stack.push(right);
        }
    }
    while let Some(i) = stack.pop() {
        let (cx, cy) = ((i % w) as i64, (i / w) as i64);
        for dy in -1..=1 {
            let ny = cy + dy;
            if ny < 0 || ny >= h as i64 {
                continue;
            }
            for dx in -1..=1 {
                let nx = cx + dx;
                if nx < 0 || nx >= w as i64 {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                if mask[j] {
                    mask[j] = false;
                    stack.push(j);
                }
            }
        }
    }
    mask
}

/// How much pale ink there is apart from the ink: the pixels only `pale` has, with none of
/// `dark`'s within [PALE_REACH] pixels, as a share of `dark`'s pixels (`w` wide). A glyph's pale
/// part is apart from its dark strokes; a stroke's soft edge, or a JPEG's ringing, is beside them.
fn pale_share(w: i32, dark: &[bool], pale: &[bool]) -> f32 {
    let h = dark.len() as i32 / w;
    let at = |x: i32, y: i32| (y * w + x) as usize;
    // The dark ink grown by PALE_REACH, across, then down
    let mut across = vec![false; dark.len()];
    for y in 0..h {
        let mut last = -PALE_REACH - 1;
        for x in 0..w {
            if dark[at(x, y)] {
                last = x;
            }
            if x - last <= PALE_REACH {
                across[at(x, y)] = true;
            }
        }
        last = w + PALE_REACH;
        for x in (0..w).rev() {
            if dark[at(x, y)] {
                last = x;
            }
            if last - x <= PALE_REACH {
                across[at(x, y)] = true;
            }
        }
    }
    let mut near = vec![false; h as usize];
    let (mut apart, mut inked) = (0i32, 0i32);
    for x in 0..w {
        near.fill(false);
        let mut last = -PALE_REACH - 1;
        for y in 0..h {
            if across[at(x, y)] {
                last = y;
            }
            if y - last <= PALE_REACH {
                near[y as usize] = true;
            }
        }
        last = h + PALE_REACH;
        for y in (0..h).rev() {
            if across[at(x, y)] {
                last = y;
            }
            if last - y <= PALE_REACH {
                near[y as usize] = true;
            }
        }
        for y in 0..h {
            let i = at(x, y);
            if dark[i] {
                inked += 1;
            } else if pale[i] && !near[y as usize] {
                apart += 1;
            }
        }
    }
    if inked == 0 { 0.0 } else { apart as f32 / inked as f32 }
}

/// Where a picture of text has ink: the pixels unlike its edges' usual colour (by more than
/// `threshold` in a channel); or, where that's
/// most of it ([INK_SHARE]) and mostly of one colour ([SIGN_SHARE]: the picture reaches past the
/// sign the text is on, whose colour is then no edge's) filling the box around it
/// ([SIGN_FILL]), unlike that colour, without what touches the edges (around the sign).
/// Outlined text on a gradient is mostly ink too, but its fill is only its strokes.
struct Ink<'a> {
    picture: &'a Picture,
    /// How unlike the edges' colour a channel is for ink
    threshold: i32,
    background: i32,
    mask: Vec<bool>,
    /// The ink left out as not the line's ([Ink::drop_touching_sides], [Ink::drop_touching_top_and_bottom])
    dropped: Vec<bool>,
    /// Whether the text is on a sign that the picture reaches past
    on_sign: bool,
    /// What's around the sign, if `on_sign`, and the sign's own pixels' colours
    around: Vec<bool>,
    sign_colours: Vec<i32>,
    red: i32,
    green: i32,
    blue: i32,
}

impl<'a> Ink<'a> {
    fn new(picture: &'a Picture) -> Ink<'a> {
        Self::with_threshold(picture, INK)
    }

    /// Ink unlike the edges' colour by more than `threshold` in a channel
    fn with_threshold(picture: &'a Picture, threshold: i32) -> Ink<'a> {
        let w = picture.width;
        let h = picture.height;
        let size = picture.pixels.len();
        let mut edge = vec![0i32; (2 * w + 2 * h) as usize];
        for x in 0..w {
            edge[(2 * x) as usize] = picture.get(x, 0);
            edge[(2 * x + 1) as usize] = picture.get(x, h - 1);
        }
        for y in 0..h {
            edge[(2 * w + 2 * y) as usize] = picture.get(0, y);
            edge[(2 * w + 2 * y + 1) as usize] = picture.get(w - 1, y);
        }
        let median = |shift: i32| {
            let mut values: Vec<i32> = edge.iter().map(|e| (e >> shift) & 0xff).collect();
            values.sort_unstable();
            values[edge.len() / 2]
        };
        let unlike = |r: i32, g: i32, b: i32| -> Vec<bool> {
            picture
                .pixels
                .iter()
                .map(|&p| (((p >> 16) & 0xff) - r).abs() > threshold || (((p >> 8) & 0xff) - g).abs() > threshold || ((p & 0xff) - b).abs() > threshold)
                .collect()
        };
        let (mut r, mut g, mut b) = (median(16), median(8), median(0));
        let mut mask = unlike(r, g, b);
        let mut on_sign = false;
        let mut sign_colours = Vec::new();
        let inked = mask.iter().filter(|&&m| m).count();
        if inked as f64 > size as f64 * INK_SHARE {
            // Its commonest colour, by 16 levels a channel, and that colour's middle from its pixels
            let bin = |p: i32| (((p >> 20) & 0xf) << 8) | (((p >> 12) & 0xf) << 4) | ((p >> 4) & 0xf);
            let mut counts = vec![0i32; 4096];
            for (i, &m) in mask.iter().enumerate() {
                if m {
                    counts[bin(picture.pixels[i]) as usize] += 1;
                }
            }
            let common = first_max(&counts) as i32;
            let (mut sr, mut sg, mut sb, mut m) = (0i64, 0i64, 0i64, 0i64);
            for (i, &u) in mask.iter().enumerate() {
                let p = picture.pixels[i];
                if !u || bin(p) != common {
                    continue;
                }
                sr += ((p >> 16) & 0xff) as i64;
                sg += ((p >> 8) & 0xff) as i64;
                sb += (p & 0xff) as i64;
                m += 1;
            }
            let (cr, cg, cb) = ((sr / m) as i32, (sg / m) as i32, (sb / m) as i32);
            let near = |p: i32| {
                (((p >> 16) & 0xff) - cr).abs() <= SIGN_NEAR && (((p >> 8) & 0xff) - cg).abs() <= SIGN_NEAR && ((p & 0xff) - cb).abs() <= SIGN_NEAR
            };
            // The pixels of about that colour (a photo's or a JPEG's straddle levels); a sign fills
            // the box around them, but for the text on it; a text's fill, its strokes only
            let (mut x0, mut x1, mut y0, mut y1) = (w, -1, h, -1);
            let mut n = 0i32;
            for (i, &u) in mask.iter().enumerate() {
                let p = picture.pixels[i];
                if !u || !near(p) {
                    continue;
                }
                n += 1;
                let i = i as i32;
                x0 = x0.min(i % w);
                x1 = x1.max(i % w);
                y0 = y0.min(i / w);
                y1 = y1.max(i / w);
            }
            if n as f64 >= inked as f64 * SIGN_SHARE && n as f64 >= ((x1 - x0 + 1) * (y1 - y0 + 1)) as f64 * SIGN_FILL {
                sign_colours = mask.iter().zip(&picture.pixels).filter(|&(&u, &p)| u && near(p)).map(|(_, &p)| p).collect();
                r = cr;
                g = cg;
                b = cb;
                mask = unlike(r, g, b);
                on_sign = true;
            }
        }
        let mut ink = Ink {
            picture,
            threshold,
            background: (0xff << 24) | (r << 16) | (g << 8) | b,
            mask,
            dropped: vec![false; size],
            on_sign,
            around: vec![false; size],
            sign_colours,
            red: r,
            green: g,
            blue: b,
        };
        if on_sign {
            let starts: Vec<usize> =
                (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).map(|i| i as usize).collect();
            ink.drop(&starts);
            ink.around.copy_from_slice(&ink.dropped);
        }
        ink
    }

    /// The picture as `text_looks` should see it: on a sign, what's around the sign painted with
    /// the sign's pixels (as unevenly coloured as it is in a photo or a JPEG), so the sign is
    /// what's around the text, not what stands out from the picture
    fn for_looks(&self) -> Cow<'a, Picture> {
        if !self.on_sign {
            return Cow::Borrowed(self.picture);
        }
        let n = self.sign_colours.len();
        let pixels =
            (0..self.picture.pixels.len()).map(|i| if self.around[i] { self.sign_colours[i % n] } else { self.picture.pixels[i] }).collect();
        Cow::Owned(Picture::new(self.picture.width, self.picture.height, pixels))
    }

    /// The ink left out as another line's, for `text_looks`: not what's around a sign, which
    /// [Ink::for_looks] paints as the sign
    fn others_for_looks(&self) -> Vec<bool> {
        if !self.on_sign {
            return self.dropped.clone();
        }
        self.dropped.iter().zip(&self.around).map(|(&d, &a)| d && !a).collect()
    }

    /// Leaves out the ink that touches the left or right edge
    fn drop_touching_sides(&mut self) {
        let w = self.picture.width;
        let starts: Vec<usize> = (0..self.picture.height).flat_map(|y| [y * w, y * w + w - 1]).map(|i| i as usize).collect();
        self.drop(&starts);
    }

    /// Leaves out the ink that touches the top or bottom edge
    fn drop_touching_top_and_bottom(&mut self) {
        let (w, h) = (self.picture.width, self.picture.height);
        let starts: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).map(|i| i as usize).collect();
        self.drop(&starts);
    }

    /// The text's colours, its ink's and the `background`'s: the ink's is the median, channel
    /// by channel, of the half of its pixels least like the background (not those blending into
    /// it at a stroke's edge). None without any ink.
    fn colors(&self) -> Option<(i32, i32)> {
        let pixels = &self.picture.pixels;
        let distance =
            |p: i32| (((p >> 16) & 0xff) - self.red).abs() + (((p >> 8) & 0xff) - self.green).abs() + ((p & 0xff) - self.blue).abs();
        let mut distances = vec![0i32; 3 * 255 + 1];
        let mut inked = 0i32;
        for (i, &m) in self.mask.iter().enumerate() {
            if m {
                distances[distance(pixels[i]) as usize] += 1;
                inked += 1;
            }
        }
        if inked == 0 {
            return None;
        }
        // The median distance: half the ink is at least as far from the background
        let mut threshold = distances.len() - 1;
        let mut count = 0;
        while threshold > 0 && count + distances[threshold] <= inked / 2 {
            count += distances[threshold];
            threshold -= 1;
        }
        let mut channels = [[0i32; 256]; 3];
        let mut strong = 0;
        for (i, &m) in self.mask.iter().enumerate() {
            if !m || (distance(pixels[i]) as usize) < threshold {
                continue;
            }
            let p = pixels[i];
            channels[0][((p >> 16) & 0xff) as usize] += 1;
            channels[1][((p >> 8) & 0xff) as usize] += 1;
            channels[2][(p & 0xff) as usize] += 1;
            strong += 1;
        }
        let median = |histogram: &[i32; 256]| -> i32 {
            let mut seen = 0;
            for (v, &n) in histogram.iter().enumerate() {
                seen += n;
                if seen > strong / 2 {
                    return v as i32;
                }
            }
            255
        };
        let ink = (0xff << 24) | (median(&channels[0]) << 16) | (median(&channels[1]) << 8) | median(&channels[2]);
        Some((ink, self.background))
    }

    /// Leaves out the ink connected to the pixels `starts`
    fn drop(&mut self, starts: &[usize]) {
        let w = self.picture.width;
        let h = self.picture.height;
        let mut seen = vec![false; self.mask.len()];
        let mut stack = vec![0usize; self.mask.len()];
        for &start in starts {
            if !self.mask[start] || seen[start] {
                continue;
            }
            let mut top = 0;
            stack[top] = start;
            top += 1;
            seen[start] = true;
            while top > 0 {
                top -= 1;
                let i = stack[top];
                self.mask[i] = false;
                self.dropped[i] = true;
                let cx = i as i32 % w;
                let cy = i as i32 / w;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let nx = cx + dx;
                        let ny = cy + dy;
                        if nx < 0 || ny < 0 || nx >= w || ny >= h {
                            continue;
                        }
                        let j = (ny * w + nx) as usize;
                        if self.mask[j] && !seen[j] {
                            seen[j] = true;
                            stack[top] = j;
                            top += 1;
                        }
                    }
                }
            }
        }
    }
}

/// Kotlin's `indices.maxBy { counts[it] }`: the first index of the largest
fn first_max(counts: &[i32]) -> usize {
    let mut best = 0;
    for (i, &c) in counts.iter().enumerate() {
        if c > counts[best] {
            best = i;
        }
    }
    best
}

/// The detector's boxes with those that are parts of one glyph as one: they overlap by at
/// least a third of the smaller one, and neither is long and thin (a line: the lines of a
/// paragraph and a column's furigana overlap their neighbours a little too).
pub(crate) fn merge(boxes: &[Box]) -> Vec<Box> {
    let mut list = boxes.to_vec();
    let squarish = |b: &Box| b.width().max(b.height()) <= 2 * b.width().min(b.height());
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for i in 0..list.len() {
            for j in i + 1..list.len() {
                let (a, b) = (list[i], list[j]);
                let overlap = 0.max(a.right.min(b.right) - a.left.max(b.left)) as i64 * 0.max(a.bottom.min(b.bottom) - a.top.max(b.top)) as i64;
                if overlap > 0 && squarish(&a) && squarish(&b) && overlap * 3 >= a.area().min(b.area()) {
                    list[i] = Box::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom));
                    list.remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
    }
    list
}

const MAX_AREA_SIDE: i32 = 2400;
/// A smaller area has nothing to read
const MIN_AREA: i32 = 8;
/// The margin around an area read by hand: this much of its shorter side, at least [MIN_AREA_MARGIN] pixels
const AREA_MARGIN: i32 = 8;
const MIN_AREA_MARGIN: i32 = 6;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];
const TEXT: f32 = 0.3;
const BOX_SCORE: f64 = 0.6;
const UNCLIP: f64 = 1.5;
const REC_HEIGHT: i32 = 48;

/// A character's alternatives: at most this many, each at least this likely at one of its steps
const ALTERNATIVES: usize = 3;
const MIN_ALTERNATIVE: f32 = 0.01;
const MIN_CONFIDENCE: f32 = 0.5;
/// A box this many times as tall as it is wide is a column of vertical text (PaddleOCR's 1.5)
const VERTICAL: f64 = 1.5;
/// How much taller than wide a glyph's strokes may span
const GLYPH_SPAN: f64 = 1.1;
/// A glyph this many times as tall as its ink is wide stands on end (ー in a column)
const THIN: f64 = 2.5;
/// A glyph this much of the column's width or less is small kana or punctuation
const SMALL: f64 = 0.75;
const INK: i32 = 60;
/// A column's pale ink is this unlike its background; read with it, a column is kept if the
/// recognizer is surer of it by [PALE_MARGIN]. Only if its pale ink apart from the dark ink, more
/// than [PALE_REACH] pixels from it, is at least [PALE_SHARE] of the dark ink: in columns with a
/// pale radical it was 0.34 to 0.57 of it, in JPEGs of columns at most 0.01 (ringing around the
/// strokes), pale parts in a JPEG 0.04 to 0.15.
const PALE_INK: i32 = 30;
const PALE_MARGIN: f32 = 0.08;
const PALE_SURE: f32 = 0.8;
const PALE_REACH: i32 = 2;
const PALE_SHARE: f32 = 0.03;
/// How the text looks is measured this much of its picture's growth in from its edges
const LOOK_INSET: f64 = 0.25;
/// More of a picture of text than this taken for ink, this much of it of one colour, is a sign the text is on
const INK_SHARE: f64 = 0.3;
const SIGN_SHARE: f64 = 0.6;
const SIGN_FILL: f64 = 0.6;
/// A sign's pixels are this near its colour, channel by channel
const SIGN_NEAR: i32 = 32;
/// A line turned this many degrees or more may be read turned upright, up to this many
const MIN_SLANT: f64 = 1.0;
const MAX_SLANT: f64 = 40.0;
/// A short word is read turned as the lines at most this many times its size away are, the
/// middle of the nearest of them, unless it's read surer by this much upright; or as its own
/// patch is, turned this many degrees at least, if it's read surer by this much
const NEAR: f64 = 4.0;
const NEAR_LINES: usize = 3;
const NEAR_MARGIN: f32 = 0.08;
const MIN_OWN_SLANT: f64 = 4.0;
const OWN_MARGIN: f32 = 0.03;
const OWN_LONG: f64 = 1.5;
/// A line is read turned upright if its far end strays across it by this much of its thickness
const DRIFT: f64 = 0.15;
/// A row at a slant is at least this many times as long as it's thick, a column this many
const LONG: f64 = 3.0;
const LONG_COLUMN: f64 = 2.0;
/// A column's slant is looked for this many degrees apart, this many steps either side of
/// its patch's, and taken if its ink is this much sharper than upright: in the test pages
/// turned 6°, columns are about 1.2 to 3 times as sharp at their slant; upright, hardly any
/// was more than 1.08 times as sharp at a slant, only bits of a drawing more
const COLUMN_STEP: f64 = 0.5;
const COLUMN_STEPS: i32 = 12;
const COLUMN_GAIN: f64 = 1.1;
/// A column's slant is looked for in a picture of it this much of its width wider on either side
const COLUMN_PAD: f32 = 0.25;

#[cfg(test)]
#[path = "paddle_ocr_tests.rs"]
mod tests;

#[cfg(all(test, any(feature = "tract", feature = "ort")))]
#[path = "paddle_ocr_models_tests.rs"]
mod models_tests;
