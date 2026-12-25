//! OCR engine benchmark: PaddleOCR PP-OCRv5 mobile (det.onnx, rec.onnx) through tract and ONNX
//! Runtime (ort), fed as `core/.../ocr/PaddleOcr.kt` feeds them.

use std::error::Error;
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

pub const SIDE: usize = 960;
pub const REC_HEIGHT: usize = 48;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];

pub fn models_dir() -> PathBuf {
    std::env::var_os("HIROI_OCR_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/kevth/repos/hiroi/build/ocr-models/ocr"))
}

pub fn test_pictures_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/ocr"))
}

/// A picture as ARGB pixels, row by row (PaddleOcr.kt's Picture)
#[derive(Clone)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

impl Picture {
    pub fn load_png(path: &Path) -> Result<Picture> {
        let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info()?;
        let mut buf = vec![0; reader.output_buffer_size().ok_or("png too big")?];
        let info = reader.next_frame(&mut buf)?;
        let (w, h) = (info.width as usize, info.height as usize);
        let channels = match info.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            other => return Err(format!("{other:?}").into()),
        };
        let mut pixels = Vec::with_capacity(w * h);
        for y in 0..h {
            let row = &buf[y * info.line_size..];
            for x in 0..w {
                let p = &row[x * channels..];
                let (r, g, b) = if channels >= 3 { (p[0], p[1], p[2]) } else { (p[0], p[0], p[0]) };
                pixels.push(0xff00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32);
            }
        }
        Ok(Picture { width: w, height: h, pixels })
    }

    pub fn crop(&self, left: usize, top: usize, w: usize, h: usize) -> Picture {
        let mut pixels = Vec::with_capacity(w * h);
        for y in top..top + h {
            pixels.extend_from_slice(&self.pixels[y * self.width + left..y * self.width + left + w]);
        }
        Picture { width: w, height: h, pixels }
    }

    /// Bilinear, pixel centres aligned (OpenCV's resize), as PaddleOcr.kt's `scaled`
    pub fn scaled(&self, w: usize, h: usize) -> Picture {
        if w == self.width && h == self.height {
            return self.clone();
        }
        let (width, height) = (self.width, self.height);
        let mut out = vec![0u32; w * h];
        let sx = width as f32 / w as f32;
        let sy = height as f32 / h as f32;
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, height as f32 - 1.0);
            let y0 = fy as usize;
            let y1 = (y0 + 1).min(height - 1);
            let wy = fy - y0 as f32;
            for x in 0..w {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, width as f32 - 1.0);
                let x0 = fx as usize;
                let x1 = (x0 + 1).min(width - 1);
                let wx = fx - x0 as f32;
                let a = self.pixels[y0 * width + x0];
                let b = self.pixels[y0 * width + x1];
                let c = self.pixels[y1 * width + x0];
                let d = self.pixels[y1 * width + x1];
                let wa = (1.0 - wx) * (1.0 - wy);
                let wb = wx * (1.0 - wy);
                let wc = (1.0 - wx) * wy;
                let wd = wx * wy;
                let ch = |s: u32| {
                    let v = ((a >> s) & 0xff) as f32 * wa
                        + ((b >> s) & 0xff) as f32 * wb
                        + ((c >> s) & 0xff) as f32 * wc
                        + ((d >> s) & 0xff) as f32 * wd;
                    ((v + 0.5) as i32).clamp(0, 255) as u32
                };
                out[y * w + x] = 0xff00_0000 | ch(16) << 16 | ch(8) << 8 | ch(0);
            }
        }
        Picture { width: w, height: h, pixels: out }
    }

    /// A quarter turn to the left (PaddleOcr.kt's turnedLeft)
    pub fn turned_left(&self) -> Picture {
        let mut out = vec![0u32; self.width * self.height];
        for y in 0..self.height {
            for x in 0..self.width {
                out[(self.width - 1 - x) * self.height + y] = self.pixels[y * self.width + x];
            }
        }
        Picture { width: self.height, height: self.width, pixels: out }
    }

    /// A synthetic picture (for a phone screenshot size without a real one): stripes of "text"
    pub fn synthetic(w: usize, h: usize) -> Picture {
        let mut pixels = vec![0xffff_ffffu32; w * h];
        for y in 0..h {
            for x in 0..w {
                if (y / 40) % 3 == 1 && (x / 30) % 2 == 0 && x > 40 && x < w - 40 && (y % 40) > 6 {
                    pixels[y * w + x] = 0xff10_1010;
                }
            }
        }
        Picture { width: w, height: h, pixels }
    }
}

/// The detector's input size for a picture, as PaddleOcr.kt's `detect`: the longer side at most
/// [SIDE], each side rounded to a multiple of 32. (width, height)
pub fn det_size(width: usize, height: usize) -> (usize, usize) {
    let scale = (SIDE as f64 / width.max(height) as f64).min(1.0);
    let w = 32.max(kotlin_round(width as f64 * scale / 32.0) * 32);
    let h = 32.max(kotlin_round(height as f64 * scale / 32.0) * 32);
    (w, h)
}

/// Kotlin's `roundToInt` (half up)
fn kotlin_round(v: f64) -> usize {
    (v + 0.5).floor() as usize
}

/// The detector's input: BGR, ImageNet's mean and deviation in that order. Shape [1, 3, h, w]
pub fn det_input(picture: &Picture) -> (Vec<f32>, [usize; 4]) {
    let (w, h) = det_size(picture.width, picture.height);
    let scaled = picture.scaled(w, h);
    let mut input = vec![0f32; 3 * w * h];
    for c in 0..3 {
        let shift = c * 8;
        for i in 0..w * h {
            input[c * w * h + i] = (((scaled.pixels[i] >> shift) & 0xff) as f32 / 255.0 - MEAN[c]) / STD[c];
        }
    }
    (input, [1, 3, h, w])
}

/// The recognizer's input for a line's picture: 48 high, as wide as keeps its shape. [1, 3, 48, w]
pub fn rec_input(line: &Picture) -> (Vec<f32>, [usize; 4]) {
    let w = 16.max((REC_HEIGHT as f64 * line.width as f64 / line.height as f64).ceil() as usize);
    let scaled = line.scaled(w, REC_HEIGHT);
    let n = w * REC_HEIGHT;
    let mut input = vec![0f32; 3 * n];
    for c in 0..3 {
        let shift = c * 8;
        for i in 0..n {
            input[c * n + i] = (((scaled.pixels[i] >> shift) & 0xff) as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    (input, [1, 3, REC_HEIGHT, w])
}

/// A recognizer input of [width] filled with a deterministic pattern (for timing only)
pub fn rec_pattern(width: usize, batch: usize) -> (Vec<f32>, [usize; 4]) {
    let n = batch * 3 * REC_HEIGHT * width;
    let v = (0..n).map(|i| ((i * 7919) % 255) as f32 / 127.5 - 1.0).collect();
    (v, [batch, 3, REC_HEIGHT, width])
}

/// A line the crude detection found: its box on the picture
#[derive(Debug, Clone, Copy)]
pub struct LineBox {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

/// The detector's map's patches of text (> 0.3), grown as PaddleOCR grows them, on the picture.
/// Cruder than PaddleOcr.kt (no box score, slants, merges), enough to cut realistic strips.
pub fn boxes(probability: &[f32], w: usize, h: usize, picture: &Picture) -> Vec<LineBox> {
    let sx = picture.width as f64 / w as f64;
    let sy = picture.height as f64 / h as f64;
    let mut seen = vec![false; w * h];
    let mut stack = Vec::new();
    let mut out = Vec::new();
    for start in 0..w * h {
        if seen[start] || probability[start] <= 0.3 {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut x0, mut y0, mut x1, mut y1, mut count) = (w, h, 0, 0, 0usize);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            count += 1;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            let mut push = |j: usize| {
                if !seen[j] && probability[j] > 0.3 {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < w {
                push(i + 1);
            }
            if y > 0 {
                push(i - w);
            }
            if y + 1 < h {
                push(i + w);
            }
        }
        if count < 4 {
            continue;
        }
        let across = (x1 - x0 + 1) as f64 * sx;
        let down = (y1 - y0 + 1) as f64 * sy;
        let grow = across * down * 1.5 / (2.0 * (across + down));
        let left = (x0 as f64 * sx - grow).max(0.0);
        let top = (y0 as f64 * sy - grow).max(0.0);
        let right = ((x1 + 1) as f64 * sx + grow).min(picture.width as f64);
        let bottom = ((y1 + 1) as f64 * sy + grow).min(picture.height as f64);
        let (l, t) = (left as usize, top as usize);
        let (bw, bh) = (right as usize - l, bottom as usize - t);
        if bw >= 5 && bh >= 5 {
            out.push(LineBox { left: l, top: t, width: bw, height: bh });
        }
    }
    out.sort_by_key(|b| (b.top, b.left));
    out
}

/// A line's picture for the recognizer: a column (1.5 times taller than wide) turned to lie as
/// a row, as PaddleOCR does (PaddleOcr.kt cuts columns into glyphs instead; same widths roughly)
pub fn strip(picture: &Picture, b: &LineBox) -> Picture {
    let cut = picture.crop(b.left, b.top, b.width, b.height);
    if b.height as f64 >= b.width as f64 * 1.5 { cut.turned_left() } else { cut }
}

/// The recognizer's classes as PaddleOcr.kt has them: 0 the CTC blank, the characters, a space;
/// and which it may read
pub struct Classes {
    pub names: Vec<String>,
    pub allowed: Vec<bool>,
}

impl Classes {
    pub fn load(path: &Path) -> Result<Classes> {
        let text = std::fs::read_to_string(path)?;
        let lines: Vec<&str> = text.split('\n').filter(|l| l.chars().count() >= 2).collect();
        let mut names = vec![String::new()];
        let mut allowed = vec![true];
        for l in &lines {
            let mut chars = l.chars();
            let flag = chars.next().unwrap();
            names.push(chars.collect());
            allowed.push(flag == '+');
        }
        names.push(" ".into());
        allowed.push(true);
        Ok(Classes { names, allowed })
    }

    /// Greedy CTC over a [steps, count] output: the likeliest allowed class at each step,
    /// repeats one character, blanks none
    pub fn decode(&self, values: &[f32], steps: usize, count: usize) -> String {
        let mut out = String::new();
        let mut previous = 0;
        let classes = count.min(self.names.len());
        for t in 0..steps {
            let mut best = 0;
            let mut p = -1f32;
            for k in 0..classes {
                let v = values[t * count + k];
                if v > p && self.allowed[k] {
                    p = v;
                    best = k;
                }
            }
            if best != 0 && best != previous {
                out.push_str(&self.names[best]);
            }
            previous = best;
        }
        out
    }
}

/// A model run on a [batch, channels, height, width] input; its first output and shape
pub trait Model {
    fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<(Vec<f32>, Vec<usize>)>;
}

#[cfg(feature = "tract")]
pub mod tract {
    use super::{Model, Result};
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Arc;
    use tract_onnx::prelude::*;
    use tract_onnx::tract_core::prelude::multithread::Executor;
    use tract_onnx::tract_core::prelude::RunOptions;

    pub type Plan = Arc<TypedRunnableModel>;

    pub fn options(threads: usize) -> RunOptions {
        #[cfg(feature = "tract-mt")]
        let executor = if threads > 1 { Some(Executor::multithread(threads)) } else { Some(Executor::SingleThread) };
        #[cfg(not(feature = "tract-mt"))]
        let executor = {
            assert!(threads <= 1, "built without tract-mt");
            Some(Executor::SingleThread)
        };
        RunOptions { executor, ..Default::default() }
    }

    /// The model without the shapes the file records for its inner values and outputs (they're
    /// in the exporter's own symbols, DynamicDimension.0 for the batch, which then can't be set
    /// to 1 or to a concrete size: tract fails to unify them)
    pub fn parse(path: &Path) -> Result<InferenceModel> {
        Ok(tract_onnx::onnx().with_ignore_value_info(true).with_ignore_output_shapes(true).model_for_path(path)?)
    }

    /// The model as the file has it, inner shapes included
    pub fn parse_as_is(path: &Path) -> Result<InferenceModel> {
        Ok(tract_onnx::onnx().model_for_path(path)?)
    }

    /// The input as the ONNX file declares it
    pub fn declared_input(model: &InferenceModel) -> Result<String> {
        Ok(format!("{:?}", model.input_fact(0)?))
    }

    /// Optimized with symbolic dims: one plan for every input size. [dims] concrete, or None for
    /// a symbol times [multiple]. [1, 3, 32h, 32w] for the detector (its feature pyramid's
    /// shapes only agree for sides that are multiples of 32, which tract can't prove for a bare
    /// symbol), [1, 3, 48, w] for the recognizer.
    pub fn symbolic(model: InferenceModel, dims: [Option<usize>; 4], multiple: i64, threads: usize) -> Result<Plan> {
        let model = with_symbols(model, dims, multiple)?;
        let typed = model.into_optimized()?;
        Ok(typed.into_runnable_with_options(&options(threads))?)
    }

    pub fn with_symbols(model: InferenceModel, dims: [Option<usize>; 4], multiple: i64) -> Result<InferenceModel> {
        let names = ["n", "c", "h", "w"];
        let shape: TVec<TDim> = dims
            .iter()
            .zip(names)
            .map(|(d, n)| match d {
                Some(v) => TDim::from(*v as i64),
                None => TDim::from(model.sym(n)) * multiple,
            })
            .collect();
        Ok(model.with_input_fact(0, InferenceFact::dt_shape(f32::datum_type(), shape))?)
    }

    /// Optimized for one input size
    pub fn fixed(model: InferenceModel, shape: [usize; 4], threads: usize) -> Result<Plan> {
        let model = model.with_input_fact(0, f32::fact(shape).into())?;
        Ok(model.into_optimized()?.into_runnable_with_options(&options(threads))?)
    }

    fn run_plan(plan: &Plan, input: &[f32], shape: [usize; 4]) -> Result<(Vec<f32>, Vec<usize>)> {
        let t = Tensor::from_shape(&shape, input)?;
        let out = plan.run(tvec!(t.into()))?;
        let o = &out[0];
        let shape = o.shape().to_vec();
        let values = o.try_as_plain_ram()?.as_slice::<f32>()?.to_vec();
        Ok((values, shape))
    }

    /// One plan with symbolic dims
    pub struct Symbolic(pub Plan);

    impl Model for Symbolic {
        fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<(Vec<f32>, Vec<usize>)> {
            run_plan(&self.0, input, shape)
        }
    }

    /// A plan optimized for each input size, made the first time the size is seen and kept
    pub struct PerShape {
        pub model: InferenceModel,
        pub threads: usize,
        pub plans: HashMap<[usize; 4], Plan>,
    }

    impl Model for PerShape {
        fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<(Vec<f32>, Vec<usize>)> {
            if !self.plans.contains_key(&shape) {
                let plan = fixed(self.model.clone(), shape, self.threads)?;
                self.plans.insert(shape, plan);
            }
            run_plan(&self.plans[&shape], input, shape)
        }
    }
}

#[cfg(feature = "ort")]
pub mod ort {
    use super::{Model, Result};
    use ort::session::Session;
    use ort::session::builder::GraphOptimizationLevel;
    use ort::value::TensorRef;
    use std::path::Path;

    /// A session as the app makes it (PaddleScreenOcr.kt: intra-op threads, default optimization)
    pub fn load(path: &Path, threads: usize) -> Result<Session> {
        static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
        let env = match ENV.get() {
            Some(env) => env,
            None => {
                let env = ort::init().build()?;
                ENV.get_or_init(|| env)
            }
        };
        let session = Session::builder(env)
            .map_err(|e| e.to_string())?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| e.to_string())?
            .with_intra_threads(threads)
            .map_err(|e| e.to_string())?
            .with_inter_threads(1)
            .map_err(|e| e.to_string())?
            .commit_from_file(path)?;
        Ok(session)
    }

    pub struct Ort(pub Session);

    impl Model for Ort {
        fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<(Vec<f32>, Vec<usize>)> {
            let t = TensorRef::from_array_view((shape, input))?;
            let out = self.0.run(ort::inputs![t])?;
            let (s, values) = out[0].try_extract_tensor::<f32>()?;
            Ok((values.to_vec(), s.iter().map(|&d| d as usize).collect()))
        }
    }
}
