//! OCR: core's PaddleOcr, for app/src/main/java/io/github/kvth/hiroi/ocr/RustOcr.kt, its models run
//! by ONNX Runtime (the `ort` feature, the default) or tract (the `tract` feature alone).
//!
//! The models are loaded from their files' bytes (the APK's assets have no path), and an engine is
//! kept in [ENGINES] under the handle the Kotlin holds. Lines read go back as one `int[]` and one
//! `String` ([encode]), from which RustOcr.kt makes core's Kotlin `OcrLine`s and `TextLook`s.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use hiroi_core::japanese::handwriting;
use hiroi_core::ocr::engines;
use hiroi_core::ocr::paddle_ocr::{OcrLine, PaddleOcr, Picture};
use hiroi_core::screen_source::{Box as Area, BoxF};
use jni::objects::{JByteArray, JClass, JFloatArray, JIntArray, JObject, JObjectArray, JString};
use jni::sys::{jfloat, jint, jlong};
use jni::{Env, EnvUnowned, JValue, jni_sig, jni_str};

use crate::{Error, Thrown};

#[cfg(not(any(feature = "ort", feature = "tract")))]
compile_error!("hiroi-android needs an OCR engine: the feature ort or tract");

/// The engine that runs the models, as the app's log names it
#[cfg(feature = "ort")]
pub const ENGINE: &str = "ONNX Runtime";
#[cfg(all(feature = "tract", not(feature = "ort")))]
pub const ENGINE: &str = "tract";

/// PaddleOcr with these models (det.onnx's and rec.onnx's bytes, characters.txt's text): on ONNX
/// Runtime with the Kotlin app's settings, the cores (at most 4) for each model run, lines read
/// one after another; on tract the detector on one thread, lines read by up to 4 at once
pub(crate) fn paddle_ocr(detector: &[u8], recognizer: &[u8], characters: &str) -> Result<PaddleOcr, engines::Error> {
    #[cfg(feature = "ort")]
    {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4);
        engines::ort_paddle_ocr_from_bytes(detector, recognizer, characters, threads)
    }
    #[cfg(all(feature = "tract", not(feature = "ort")))]
    {
        engines::tract_paddle_ocr_from_bytes(detector, recognizer, characters)
    }
}

/// The engines loaded, by their handles (never 0, which is no engine)
static ENGINES: LazyLock<Mutex<HashMap<i64, Arc<PaddleOcr>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT: AtomicI64 = AtomicI64::new(1);

fn engine(handle: jlong) -> Result<Arc<PaddleOcr>, Error> {
    let engines = ENGINES.lock().unwrap_or_else(|e| e.into_inner());
    engines.get(&handle).cloned().ok_or_else(|| Error::Failed(format!("no OCR engine {handle}")))
}

/// `HiroiNative.ocrLoad(detector, recognizer, characters)`: the engine with these models (det.onnx's
/// and rec.onnx's bytes, characters.txt's text); its handle
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_ocrLoad<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    detector: JByteArray<'local>,
    recognizer: JByteArray<'local>,
    characters: JString<'local>,
) -> jlong {
    env.with_env(|env| -> Result<jlong, Error> {
        let detector = env.convert_byte_array(&detector)?;
        let recognizer = env.convert_byte_array(&recognizer)?;
        let characters = characters.try_to_string(env)?;
        let ocr = paddle_ocr(&detector, &recognizer, &characters).map_err(|e| Error::Failed(e.to_string()))?;
        let handle = NEXT.fetch_add(1, Ordering::Relaxed);
        ENGINES.lock().unwrap_or_else(|e| e.into_inner()).insert(handle, Arc::new(ocr));
        Ok(handle)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.ocrEngine()`: what runs the models ([ENGINE])
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_ocrEngine<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>) -> JString<'local> {
    env.with_env(|env| -> Result<JString<'local>, Error> { Ok(JString::from_str(env, ENGINE)?) }).resolve::<Thrown>()
}

/// `HiroiNative.ocrClose(handle)`: lets the engine go (once a read running on it is done)
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_ocrClose<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, handle: jlong) {
    env.with_env(|_| -> Result<(), Error> {
        ENGINES.lock().unwrap_or_else(|e| e.into_inner()).remove(&handle);
        Ok(())
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.ocrWarmUp(handle, width, height)`: gets the detector ready for pictures of this
/// size (tract's plan for it; nothing to do for ONNX Runtime), so the first one read doesn't wait
/// for it. Takes a while.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_ocrWarmUp<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    width: jint,
    height: jint,
) {
    env.with_env(|_| -> Result<(), Error> {
        engine(handle)?.warm_up(width, height);
        Ok(())
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.ocrRead(handle, pixels, width, height, onFound)`: the lines in the picture (ARGB
/// pixels, row by row), as [encode]s them; `onFound` (an `OcrFound`, or null) is told where they
/// are, as soon as they're found, before they're read: `found(int[])`, left, top, right, bottom
/// of each
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_ocrRead<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    pixels: JIntArray<'local>,
    width: jint,
    height: jint,
    on_found: JObject<'local>,
) -> JObject<'local> {
    env.with_env(|env| -> Result<JObject<'local>, Error> {
        let ocr = engine(handle)?;
        let picture = picture(env, &pixels, width, height)?;
        let mut told = Ok(());
        let lines = ocr.read_with(&picture, |found| {
            if !on_found.is_null() {
                told = tell_found(env, &on_found, found);
            }
        });
        drop(picture);
        crate::release_memory();
        // Its exception is thrown on in Java, and no other JNI call may be made meanwhile
        told?;
        let lines = lines.map_err(|e| Error::Failed(e.to_string()))?;
        lines_object(env, &lines)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.ocrReadArea(handle, pixels, width, height, left, top, right, bottom, scale, dx, dy)`:
/// the lines in that area of the picture, read from it alone (PaddleOcr::read_area), where they are
/// with the picture drawn `scale` times as big at `dx`, `dy` (OcrLine::mapped), as [encode]s them
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_ocrReadArea<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    pixels: JIntArray<'local>,
    width: jint,
    height: jint,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
    scale: jfloat,
    dx: jfloat,
    dy: jfloat,
) -> JObject<'local> {
    env.with_env(|env| -> Result<JObject<'local>, Error> {
        let ocr = engine(handle)?;
        let picture = picture(env, &pixels, width, height)?;
        let lines = ocr.read_area(&picture, &Area::new(left, top, right, bottom));
        drop(picture);
        crate::release_memory();
        let mut lines = lines.map_err(|e| Error::Failed(e.to_string()))?;
        if scale != 1.0 || dx != 0.0 || dy != 0.0 {
            lines = lines.iter().map(|line| line.mapped(scale, dx, dy)).collect();
        }
        lines_object(env, &lines)
    })
    .resolve::<Thrown>()
}

/// How high handwriting is drawn for the recognizer: its own height for a line, so it isn't scaled
const HANDWRITING_SIDE: i32 = 48;

/// How many of the recognizer's likeliest characters handwriting gets, kana and the like among them
const HANDWRITING_CANDIDATES: usize = 40;

/// `HiroiNative.ocrReadCharacter(handle, points, counts, width, height)`: what's written by hand
/// (`points`: each stroke's x, y… one after another, `counts` the points of each, in a pad `width` ×
/// `height`) drawn as a picture (handwriting::picture) and read as one character
/// (PaddleOcr::read_character): its likeliest characters, one a line
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_ocrReadCharacter<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    points: JFloatArray<'local>,
    counts: JIntArray<'local>,
    width: jfloat,
    height: jfloat,
) -> JString<'local> {
    env.with_env(|env| -> Result<JString<'local>, Error> {
        let ocr = engine(handle)?;
        let mut xy = vec![0f32; points.len(env)?];
        points.get_region(env, 0, &mut xy)?;
        let mut sizes = vec![0; counts.len(env)?];
        counts.get_region(env, 0, &mut sizes)?;
        let strokes = handwritten(&xy, &sizes)?;
        let picture = handwriting::picture(&strokes, width, height, HANDWRITING_SIDE);
        let read = ocr.read_character(&picture, HANDWRITING_CANDIDATES).map_err(|e| Error::Failed(e.to_string()))?;
        Ok(JString::from_str(env, read.join("\n"))?)
    })
    .resolve::<Thrown>()
}

/// The strokes in `xy` (x, y, x, y…), `counts` points each
fn handwritten(xy: &[f32], counts: &[jint]) -> Result<Vec<Vec<handwriting::Point>>, Error> {
    let total: usize = counts.iter().map(|&n| n.max(0) as usize).sum();
    if total * 2 != xy.len() {
        return Err(Error::Failed(format!("{} numbers for {total} points", xy.len())));
    }
    let mut strokes = Vec::with_capacity(counts.len());
    let mut i = 0;
    for &n in counts {
        let n = n.max(0) as usize;
        strokes.push(xy[i..i + 2 * n].as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect());
        i += 2 * n;
    }
    Ok(strokes)
}

fn picture(env: &Env, pixels: &JIntArray, width: jint, height: jint) -> Result<Picture, Error> {
    let size = pixels.len(env)?;
    if width <= 0 || height <= 0 || size != width as usize * height as usize {
        return Err(Error::Failed(format!("{size} pixels for a picture {width}x{height}")));
    }
    let mut values = vec![0; size];
    pixels.get_region(env, 0, &mut values)?;
    Ok(Picture::new(width, height, values))
}

fn tell_found(env: &mut Env, on_found: &JObject, found: &[Area]) -> Result<(), Error> {
    let values: Vec<jint> = found.iter().flat_map(|b| [b.left, b.top, b.right, b.bottom]).collect();
    let array = JIntArray::new(env, values.len())?;
    array.set_region(env, 0, &values)?;
    env.call_method(on_found, jni_str!("found"), jni_sig!("([I)V"), &[JValue::Object(&array)])?;
    Ok(())
}

/// `Object[] { int[], String }`: [encode]'s
fn lines_object<'local>(env: &mut Env<'local>, lines: &[OcrLine]) -> Result<JObject<'local>, Error> {
    let (ints, strings) = encode(lines);
    let array = JIntArray::new(env, ints.len())?;
    array.set_region(env, 0, &ints)?;
    let text = JString::from_str(env, strings)?;
    let both = JObjectArray::<JObject>::new(env, 2, JObject::null())?;
    both.set_element(env, 0, &array)?;
    both.set_element(env, 1, &text)?;
    Ok(both.into())
}

/// Version of [encode]'s layout, its first int, which RustOcr.kt checks
pub(crate) const FORMAT: i32 = 1;

/// Separates [encode]'s strings: never in what OCR reads
pub(crate) const SEPARATOR: char = '\0';

/// `lines` as ints and strings (joined by [SEPARATOR]), in the Kotlin's terms: its characters' and
/// glyphs' boxes and alternatives one for each UTF-16 unit of the text (a character outside the
/// BMP has two, the same), as Kotlin's `OcrLine` and `TextLook` index them. Floats are their bits
/// (`Float.fromBits` in Kotlin). Ints:
/// `FORMAT, lines`, then for each line `left, top, right, bottom, vertical, confidence, n, n boxes,
/// has look`, and with a look `ink, background, stroke, has outline, outline, outline width,
/// angle, has shadow, shadow, g, g glyphs, a, a counts of alternatives`. A box is `0` (none) or
/// `1, left, top, right, bottom`. Strings: each line's text, then its alternatives, in order.
pub(crate) fn encode(lines: &[OcrLine]) -> (Vec<i32>, String) {
    let mut ints = vec![FORMAT, lines.len() as i32];
    let mut strings = String::new();
    let mut first = true;
    let mut push_string = |s: &str| {
        if !std::mem::take(&mut first) {
            strings.push(SEPARATOR);
        }
        strings.push_str(s);
    };
    let bits = |v: f32| v.to_bits() as i32;
    let push_box = |ints: &mut Vec<i32>, b: &Option<BoxF>| match b {
        None => ints.push(0),
        Some(b) => ints.extend([1, bits(b.left), bits(b.top), bits(b.right), bits(b.bottom)]),
    };
    for line in lines {
        let b = &line.bounds;
        ints.extend([b.left, b.top, b.right, b.bottom, line.vertical as i32, bits(line.confidence)]);
        push_string(&line.text);
        let characters = per_utf16_unit(&line.text, &line.characters);
        ints.push(characters.len() as i32);
        characters.iter().for_each(|c| push_box(&mut ints, c));
        let Some(look) = &line.look else {
            ints.push(0);
            continue;
        };
        ints.extend([1, look.ink, look.background, bits(look.stroke)]);
        ints.extend([look.outline.is_some() as i32, look.outline.unwrap_or(0), bits(look.outline_width), bits(look.angle)]);
        ints.extend([look.shadow.is_some() as i32, look.shadow.unwrap_or(0)]);
        let glyphs = per_utf16_unit(&line.text, &look.glyphs);
        ints.push(glyphs.len() as i32);
        glyphs.iter().for_each(|g| push_box(&mut ints, g));
        let alternatives = per_utf16_unit(&line.text, &look.alternatives);
        ints.push(alternatives.len() as i32);
        for others in alternatives.iter() {
            ints.push(others.len() as i32);
            others.iter().for_each(|o| push_string(o));
        }
    }
    (ints, strings)
}

/// `values`, one for each char of `text`, as one for each of its UTF-16 units (a char outside the
/// BMP's twice); as they are if they aren't one a char
fn per_utf16_unit<'v, T: Clone>(text: &str, values: &'v [T]) -> std::borrow::Cow<'v, [T]> {
    if text.chars().count() != values.len() || text.chars().all(|c| c.len_utf16() == 1) {
        return std::borrow::Cow::Borrowed(values);
    }
    let mut out = Vec::with_capacity(values.len() + 4);
    for (c, v) in text.chars().zip(values) {
        for _ in 0..c.len_utf16() {
            out.push(v.clone());
        }
    }
    std::borrow::Cow::Owned(out)
}

#[cfg(test)]
#[path = "ocr_tests.rs"]
mod tests;
