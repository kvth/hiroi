use std::io::BufReader;
use std::path::{Path, PathBuf};

use hiroi_core::screen_text::TextLook;

use super::*;

fn line(text: &str, characters: Vec<Option<BoxF>>, look: Option<TextLook>) -> OcrLine {
    OcrLine { text: text.to_string(), bounds: Area::new(1, 2, 30, 40), characters, vertical: true, confidence: 0.75, look }
}

fn b(v: f32) -> Option<BoxF> {
    Some(BoxF::new(v, v + 1.0, v + 2.0, v + 3.0))
}

#[test]
fn lines_are_encoded_as_the_kotlin_reads_them() {
    let look = TextLook {
        ink: 0xff102030u32 as i32,
        background: -1,
        glyphs: vec![b(1.0), None],
        stroke: 2.5,
        outline: Some(7),
        outline_width: 1.5,
        angle: -3.0,
        shadow: None,
        alternatives: vec![vec!["末".into(), "朱".into()], vec![]],
    };
    let (ints, strings) = encode(&[line("未 ", vec![b(1.0), None], Some(look)), line("x", vec![b(5.0)], None)]);
    let f = |v: f32| v.to_bits() as i32;
    let mut expected = vec![FORMAT, 2, 1, 2, 30, 40, 1, f(0.75), 2, 1, f(1.0), f(2.0), f(3.0), f(4.0), 0, 1, 0xff102030u32 as i32, -1, f(2.5)];
    expected.extend([1, 7, f(1.5), f(-3.0), 0, 0, 2, 1, f(1.0), f(2.0), f(3.0), f(4.0), 0, 2, 2, 0]);
    expected.extend([1, 2, 30, 40, 1, f(0.75), 1, 1, f(5.0), f(6.0), f(7.0), f(8.0), 0]);
    assert_eq!(ints, expected);
    assert_eq!(strings.split(SEPARATOR).collect::<Vec<_>>(), ["未 ", "末", "朱", "x"]);
}

#[test]
fn characters_outside_the_bmp_have_a_box_for_each_utf16_unit() {
    let look = TextLook { glyphs: vec![b(1.0), b(2.0)], alternatives: vec![vec![], vec!["叱".into()]], ..Default::default() };
    let (ints, strings) = encode(&[line("a𠮟", vec![b(1.0), b(2.0)], Some(look))]);
    // 3 boxes for "a𠮟" (1 + 2 UTF-16 units), the second char's twice
    assert_eq!(ints[8], 3);
    let boxes = &ints[9..24];
    assert_eq!(boxes[5..10], boxes[10..15]);
    assert_eq!(boxes[5..10], [1, 2.0f32.to_bits() as i32, 3.0f32.to_bits() as i32, 4.0f32.to_bits() as i32, 5.0f32.to_bits() as i32]);
    // Alternatives' counts: [], [叱], [叱]
    assert_eq!(ints[ints.len() - 3..], [0, 1, 1]);
    assert_eq!(strings.split(SEPARATOR).collect::<Vec<_>>(), ["a𠮟", "叱", "叱"]);
}

fn models_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("HIROI_OCR_MODELS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/home/kevth/repos/hiroi/build/ocr-models/ocr"));
    dir.join("rec.onnx").is_file().then_some(dir)
}

fn load_png(path: &Path) -> Picture {
    let mut decoder = png::Decoder::new(BufReader::new(std::fs::File::open(path).unwrap()));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let (w, h) = (info.width as usize, info.height as usize);
    let argb = |a: u8, r: u8, g: u8, b: u8| ((a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32) as i32;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &buf[y * info.line_size..];
        for x in 0..w {
            pixels.push(match info.color_type {
                png::ColorType::Rgb => argb(0xff, row[3 * x], row[3 * x + 1], row[3 * x + 2]),
                png::ColorType::Rgba => argb(row[4 * x + 3], row[4 * x], row[4 * x + 1], row[4 * x + 2]),
                other => panic!("{other:?}"),
            });
        }
    }
    Picture::new(w as i32, h as i32, pixels)
}

/// The models loaded from their bytes (as from the APK's assets), by this build's engine, read a
/// page as from their files, there with the lines one after another. ONNX Runtime's needs its library: ORT_DYLIB_PATH (the onnxruntime
/// jar's linux-x64 libonnxruntime.so on a computer), else the test is skipped
#[test]
fn models_from_bytes_read_as_from_files() {
    let Some(dir) = models_dir() else {
        eprintln!("no OCR models (HIROI_OCR_MODELS)");
        return;
    };
    #[cfg(feature = "ort")]
    if std::env::var_os("ORT_DYLIB_PATH").is_none() {
        eprintln!("no ONNX Runtime library (ORT_DYLIB_PATH)");
        return;
    }
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    let characters = String::from_utf8(read("characters.txt")).unwrap();
    let from_bytes = paddle_ocr(&read("det.onnx"), &read("rec.onnx"), &characters).unwrap();
    #[cfg(feature = "ort")]
    let from_files = engines::ort_paddle_ocr(&dir, from_bytes_threads(), 1).unwrap();
    #[cfg(all(feature = "tract", not(feature = "ort")))]
    let from_files = engines::tract_paddle_ocr(&dir).unwrap();
    let page = load_png(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/ocr/p1.png")));
    let lines = from_bytes.read(&page).unwrap();
    assert!(lines.len() >= 10, "{} lines", lines.len());
    assert_eq!(lines, from_files.read(&page).unwrap());
}

#[cfg(feature = "ort")]
fn from_bytes_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4)
}

#[test]
fn handwriting_is_split_into_its_strokes() {
    let strokes = handwritten(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &[2, 1]).unwrap();
    assert_eq!(vec![vec![(1.0, 2.0), (3.0, 4.0)], vec![(5.0, 6.0)]], strokes);
    assert!(handwritten(&[1.0, 2.0, 3.0], &[2]).is_err());
    assert_eq!(Vec::<Vec<handwriting::Point>>::new(), handwritten(&[], &[]).unwrap());
}
