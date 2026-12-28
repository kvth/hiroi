//! PaddleOcr with the real models (the Kotlin build downloads them: the root build.gradle.kts;
//! `HIROI_OCR_MODELS` names their folder, else the main checkout's build/ocr-models/ocr is used if
//! it's there, else these tests pass without running) on the pages in test resources' ocr/ and the
//! saved screens' screenshots in captures/: how many of the Japanese characters ocr/truth.json
//! says each has it reads. The pages are ocr/p1.html to p7.html as Android's WebView shows them:
//! small text and rare kanji, vertical text with furigana, lone kanji, subtitles on busy
//! backgrounds, speech bubbles, vertical text with ー, small kana and ……, a big lone kanji as a
//! reel's title; p10 to p12 (lists, notes with ※, rows starting with 米, bubbles) as headless
//! Chrome renders them at the emulator's size. Run by tract (the default engine), its lines read in
//! parallel.

use std::collections::HashMap;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

use super::*;
use crate::ocr::engines::ModelFiles;
#[cfg(feature = "tract")]
use crate::ocr::engines::TractModel;
use crate::ocr_blocks;
use crate::screen_text::ScreenBlock;

/// The test manga page in mokuro's reader with its text hidden, saved with Hiroi
const MANGA_PAGE: &str = "2026-12-07_21-28-39_WebView-Shell";

const SWEEP_ANGLES: [f64; 11] = [0.0, 1.0, 2.0, 3.5, 6.0, 10.0, 15.0, 22.0, 30.0, 38.0, -8.0];

fn models_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("HIROI_OCR_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/kevth/repos/hiroi/build/ocr-models/ocr"));
    dir.join("rec.onnx").is_file().then_some(dir)
}

/// The models, loaded once for all the tests
struct Models {
    ocr: PaddleOcr,
    detector: Arc<dyn OcrModel>,
    recognizer: Arc<dyn OcrModel>,
    characters: String,
}

/// tract's, or with the `ort` feature and HIROI_OCR_ENGINE=ort ONNX Runtime's (as the Android app:
/// the detector on 4 threads, the recognizer for lines read at once)
fn engines(files: &ModelFiles) -> (Arc<dyn OcrModel>, Arc<dyn OcrModel>) {
    #[cfg(feature = "ort")]
    if std::env::var("HIROI_OCR_ENGINE").as_deref() == Ok("ort") || cfg!(not(feature = "tract")) {
        use crate::ocr::engines::OrtModel;
        let detector = OrtModel::load(&files.detector, 4).unwrap().shrinking_after_runs().unwrap();
        let recognizer = OrtModel::load(&files.recognizer, 1).unwrap().at_once().shrinking_after_runs().unwrap();
        return (Arc::new(detector), Arc::new(recognizer));
    }
    #[cfg(feature = "tract")]
    return (Arc::new(TractModel::detector(&files.detector).unwrap()), Arc::new(TractModel::recognizer(&files.recognizer).unwrap()));
    #[allow(unreachable_code)]
    {
        unreachable!("an engine")
    }
}

static MODELS: LazyLock<Option<Models>> = LazyLock::new(|| {
    let dir = models_dir()?;
    let files = ModelFiles::in_dir(&dir);
    let characters = files.read_characters().unwrap();
    let (detector, recognizer) = engines(&files);
    let ocr = PaddleOcr::new(detector.clone(), recognizer.clone(), &characters);
    Some(Models { ocr, detector, recognizer, characters })
});

/// The OCR, or None (the test passes) without the models
fn ocr() -> Option<&'static PaddleOcr> {
    match MODELS.as_ref() {
        Some(models) => Some(&models.ocr),
        None => {
            eprintln!("no OCR models (the build's ocrModels task, or HIROI_OCR_MODELS)");
            None
        }
    }
}

fn resources() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata"))
}

fn truth_json() -> Value {
    serde_json::from_str(&std::fs::read_to_string(resources().join("ocr/truth.json")).unwrap()).unwrap()
}

fn truth_texts(name: &str) -> Vec<String> {
    truth_json()[name].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

/// The Japanese characters ocr/truth.json says `name` has
fn truth(name: &str) -> Vec<char> {
    truth_texts(name).iter().flat_map(|t| japanese(t)).collect()
}

fn japanese(text: &str) -> Vec<char> {
    text.nfkc()
        .filter(|&c| matches!(c, '぀'..='ヿ' | '一'..='鿿' | '㐀'..='䶿' | '々' | '〆'))
        .collect()
}

fn nfkc(text: &str) -> String {
    text.nfkc().collect()
}

/// How many of `expected`'s characters `lines` have, each once
fn found(expected: &[char], lines: &[OcrLine]) -> usize {
    let mut read: HashMap<char, usize> = HashMap::new();
    for c in lines.iter().flat_map(|l| japanese(&l.text)) {
        *read.entry(c).or_default() += 1;
    }
    expected
        .iter()
        .filter(|c| match read.get_mut(c) {
            Some(n) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        })
        .count()
}

/// Java's ImageIO gives a grey PNG's pixels through its linear grey colour space, lighter: what
/// it makes of each level (read with JDK 21), so the pictures are the Kotlin tests' to the pixel
const JAVA_GREY: [u8; 256] = [
    0, 13, 22, 28, 34, 38, 42, 46, 50, 53, 56, 59, 61, 64, 66, 69, 71, 73, 75, 77, 79, 81, 83, 85, 86, 88, 90, 92, 93, 95, 96, 98, 99, 101,
    102, 104, 105, 106, 108, 109, 110, 112, 113, 114, 115, 117, 118, 119, 120, 121, 122, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133,
    134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 148, 149, 150, 151, 152, 153, 154, 155, 155, 156, 157, 158,
    159, 159, 160, 161, 162, 163, 163, 164, 165, 166, 167, 167, 168, 169, 170, 170, 171, 172, 173, 173, 174, 175, 175, 176, 177, 178, 178,
    179, 180, 180, 181, 182, 182, 183, 184, 185, 185, 186, 187, 187, 188, 189, 189, 190, 190, 191, 192, 192, 193, 194, 194, 195, 196, 196,
    197, 197, 198, 199, 199, 200, 200, 201, 202, 202, 203, 203, 204, 205, 205, 206, 206, 207, 208, 208, 209, 209, 210, 210, 211, 212, 212,
    213, 213, 214, 214, 215, 215, 216, 216, 217, 218, 218, 219, 219, 220, 220, 221, 221, 222, 222, 223, 223, 224, 224, 225, 226, 226, 227,
    227, 228, 228, 229, 229, 230, 230, 231, 231, 232, 232, 233, 233, 234, 234, 235, 235, 236, 236, 237, 237, 238, 238, 238, 239, 239, 240,
    240, 241, 241, 242, 242, 243, 243, 244, 244, 245, 245, 246, 246, 246, 247, 247, 248, 248, 249, 249, 250, 250, 251, 251, 251, 252, 252,
    253, 253, 254, 254, 255, 255,
];

fn argb(a: u8, r: u8, g: u8, b: u8) -> i32 {
    ((a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32) as i32
}

fn load_png(path: &Path) -> Picture {
    let mut decoder = png::Decoder::new(BufReader::new(std::fs::File::open(path).unwrap()));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let (w, h) = (info.width as usize, info.height as usize);
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &buf[y * info.line_size..];
        for x in 0..w {
            pixels.push(match info.color_type {
                png::ColorType::Rgb => argb(0xff, row[3 * x], row[3 * x + 1], row[3 * x + 2]),
                png::ColorType::Rgba => argb(row[4 * x + 3], row[4 * x], row[4 * x + 1], row[4 * x + 2]),
                png::ColorType::Grayscale => {
                    let g = JAVA_GREY[row[x] as usize];
                    argb(0xff, g, g, g)
                }
                png::ColorType::GrayscaleAlpha => {
                    let g = JAVA_GREY[row[2 * x] as usize];
                    argb(row[2 * x + 1], g, g, g)
                }
                other => panic!("{other:?}"),
            });
        }
    }
    Picture::new(w as i32, h as i32, pixels)
}

fn load_webp(path: &Path) -> Picture {
    let bytes = std::fs::read(path).unwrap();
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).unwrap();
    let (w, h) = decoder.dimensions();
    let mut buf = vec![0; decoder.output_buffer_size().unwrap()];
    decoder.read_image(&mut buf).unwrap();
    let pixels = if decoder.has_alpha() {
        buf.as_chunks::<4>().0.iter().map(|p| argb(p[3], p[0], p[1], p[2])).collect()
    } else {
        buf.as_chunks::<3>().0.iter().map(|p| argb(0xff, p[0], p[1], p[2])).collect()
    };
    Picture::new(w as i32, h as i32, pixels)
}

/// A page in ocr/, or a saved screen's screenshot in captures/
fn picture(name: &str) -> Option<Picture> {
    let png = resources().join(format!("ocr/{name}.png"));
    if png.is_file() {
        return Some(load_png(&png));
    }
    let webp = resources().join(format!("captures/{name}.hiroi.webp"));
    webp.is_file().then(|| load_webp(&webp))
}

/// `picture` turned `degrees` clockwise about its middle, white where it has nothing
fn turned(picture: &Picture, degrees: f64) -> Picture {
    let r = degrees.to_radians();
    let c = r.cos() as f32;
    let s = r.sin() as f32;
    let (pw, ph) = (picture.width, picture.height);
    let cx = pw as f32 / 2.0;
    let cy = ph as f32 / 2.0;
    let pixels = (0..pw * ph)
        .map(|i| {
            let dx = (i % pw) as f32 + 0.5 - cx;
            let dy = (i / pw) as f32 + 0.5 - cy;
            let x = dx * c + dy * s + cx;
            let y = -dx * s + dy * c + cy;
            if x < 0.0 || y < 0.0 || x >= pw as f32 || y >= ph as f32 { -1 } else { picture.at(x, y) }
        })
        .collect();
    Picture::new(pw, ph, pixels)
}

/// `picture` turned `degrees` clockwise, on a canvas big enough for all of it, white around it
fn turned_whole(picture: &Picture, degrees: f64) -> Picture {
    if degrees == 0.0 {
        return picture.clone();
    }
    let r = degrees.to_radians();
    let c = r.cos() as f32;
    let s = r.sin() as f32;
    let (pw, ph) = (picture.width, picture.height);
    let w = (pw as f32 * c.abs() + ph as f32 * s.abs()).ceil() as i32;
    let h = (pw as f32 * s.abs() + ph as f32 * c.abs()).ceil() as i32;
    let cx = pw as f32 / 2.0;
    let cy = ph as f32 / 2.0;
    let pixels = (0..w * h)
        .map(|i| {
            let dx = (i % w) as f32 + 0.5 - w as f32 / 2.0;
            let dy = (i / w) as f32 + 0.5 - h as f32 / 2.0;
            let x = dx * c + dy * s + cx;
            let y = -dx * s + dy * c + cy;
            if x < 0.0 || y < 0.0 || x >= pw as f32 || y >= ph as f32 { -1 } else { picture.at(x, y) }
        })
        .collect();
    Picture::new(w, h, pixels)
}

/// OCR's Japanese lines of a page, as ocr_blocks puts them together
fn blocks(ocr: &PaddleOcr, name: &str) -> Vec<String> {
    let lines: Vec<ScreenBlock> = ocr
        .read(&picture(name).unwrap()).unwrap()
        .into_iter()
        .filter(|l| !japanese(&l.text).is_empty())
        .map(|l| ScreenBlock { characters: Some(l.characters), ocr: true, ..ScreenBlock::new(l.text, l.bounds) })
        .collect();
    ocr_blocks::group(&lines).into_iter().map(|b| b.text).collect()
}

fn texts(lines: &[OcrLine]) -> Vec<&str> {
    lines.iter().map(|l| l.text.as_str()).collect()
}

fn near(expected: i32, actual: i32, by: i32) -> bool {
    (0..3).all(|k| (((expected >> (8 * k)) & 0xff) - ((actual >> (8 * k)) & 0xff)).abs() <= by)
}

fn hex(c: i32) -> String {
    format!("#{:06x}", c & 0xffffff)
}

fn page_names() -> Vec<String> {
    let truth = truth_json();
    let mut names: Vec<String> = truth.as_object().unwrap().keys().cloned().collect();
    names.sort();
    names
}

#[test]
fn reads_the_pages_and_saved_screens() {
    let Some(ocr) = ocr() else { return };
    let (mut hits_all, mut total) = (0, 0);
    let mut report = String::new();
    for name in page_names() {
        let Some(picture) = picture(&name) else { continue };
        let started = Instant::now();
        let lines = ocr.read(&picture).unwrap();
        let ms = started.elapsed().as_millis();
        let expected = truth(&name);
        let hits = found(&expected, &lines);
        hits_all += hits;
        total += expected.len();
        report += &format!("{name}: {hits}/{} in {ms} ms: {}\n", expected.len(), texts(&lines).join(" | "));
        assert!(hits as f64 >= expected.len() as f64 * 0.85, "{name}: {hits} of {}\n{report}", expected.len());
    }
    println!("{report}");
    println!("PaddleOcr read {hits_all} of {total}");
    assert!(hits_all as f64 >= total as f64 * 0.96, "{hits_all} of {total}\n{report}");
}

/// `kanji` as KanjiVG writes it in a pad 900 px wide, each stroke moved and its points wobbling by
/// up to `shake` of the pad (a little random generator, the same each time)
fn handwritten(kanji: &str, shake: f32, seed: u64) -> Vec<Vec<(f32, f32)>> {
    let mut state = seed;
    let mut next = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    };
    let a = shake * 900.0;
    crate::japanese::handwriting::kanjivg_strokes(kanji)
        .unwrap()
        .into_iter()
        .map(|s| {
            let (dx, dy) = (next() * a, next() * a);
            s.into_iter().map(|(x, y)| (x * 6.5 + 60.0 + dx + next() * a * 0.3, y * 6.5 + 110.0 + dy + next() * a * 0.3)).collect()
        })
        .collect()
}

#[test]
fn reads_a_kanji_written_by_hand() {
    use crate::japanese::handwriting::picture;
    let Some(ocr) = ocr() else { return };
    let kanji = ["日", "本", "語", "字", "書", "右", "左", "雨", "電", "話", "東", "京", "駅", "食", "飲", "見", "聞", "読", "強", "勉"];
    let (mut first, mut five) = (0, 0);
    let started = Instant::now();
    for (i, k) in kanji.iter().enumerate() {
        let read = ocr.read_character(&picture(&handwritten(k, 0.015, i as u64 + 1), 900.0, 900.0, 48), 10).unwrap();
        match read.iter().position(|r| r == k) {
            Some(0) => first += 1,
            Some(r) if r < 5 => five += 1,
            other => println!("{k}: {other:?} {read:?}"),
        }
    }
    println!("first {first}, in the first five {} of {} ({:?} each)", first + five, kanji.len(), started.elapsed() / kanji.len() as u32);
    assert!(first >= 15 && first + five >= 18, "first {first}, five {five}");
    // Nothing written: nothing likely, or nothing at all that's a kanji
    let read = ocr.read_character(&picture(&[], 900.0, 900.0, 48), 10).unwrap();
    assert!(read.len() <= 10);
}

#[test]
fn reads_a_lone_kanji() {
    let Some(ocr) = ocr() else { return };
    // 犇 on its own, big as a reel's title, which ML Kit doesn't find at all; and on cards
    let title = ocr.read(&picture("p7").unwrap()).unwrap();
    assert!(title.iter().any(|l| l.text == "犇" && l.bounds.height() > 200), "{:?}", texts(&title));
    let cards = ocr.read(&picture("p3").unwrap()).unwrap();
    let cards = texts(&cards);
    for kanji in ["犇", "轟", "猫", "龍", "雪", "薔薇"] {
        assert!(cards.contains(&kanji), "{kanji}: {cards:?}");
    }
}

#[test]
fn columns_whose_glyphs_are_partly_pale_are_read_whole() {
    let Some(ocr) = ocr() else { return };
    // Without their pale parts 会 or 雨 read as 云 or 币, 34 of 209 characters of such columns
    let lines = ocr.read(&picture("p9").unwrap()).unwrap();
    let expected = truth("p9");
    let hits = found(&expected, &lines);
    assert!(hits as f64 >= expected.len() as f64 * 0.95, "{hits} of {}: {}", expected.len(), texts(&lines).join(" | "));
}

/// The blocks of a page read alone, as the desktop and a picture opened put them together
fn picture_blocks(ocr: &PaddleOcr, name: &str) -> Vec<String> {
    ocr_blocks::of_picture(&ocr.read(&picture(name).unwrap()).unwrap()).into_iter().map(|b| b.text).collect()
}

#[test]
fn a_lists_items_are_each_a_block_and_marks_read_from_their_glyphs() {
    let Some(ocr) = ocr() else { return };
    // p10: lists with ・ ● ■ ① 1. (1) ○ ◆, wrapped items with hanging indents, and a lone ・ row
    // in a paragraph. The recognizer has no ○ or ◆: they were read as 〇, ●, ` or nothing, and
    // the heading, the items and the paragraphs around them ran together (14 blocks for 22)
    let p10 = picture_blocks(ocr, "p10");
    for block in [
        "遠足の持ち物",
        "・お弁当と水筒",
        "・雨具（折りたたみ傘やレインコートなど、軽くて小さく畳めるもの)",
        "・帽子とタオル",
        "当日は午前八時に校門の前に集まってください。",
        "●集合場所は正門です",
        "■申し込みの締め切りは来週の金曜日です",
        "■参加費は当日集めます",
        "①受付で名前を伝える",
        "②番号札を受け取って、呼ばれるまで待合室の椅子に座ってお待ちください",
        "③診察室に入る",
        "2.鍋に湯を沸かし、塩をひとつまみ入れてから麺を袋の表示通りに茹でる",
        "3.皿に盛り付ける",
        "(1) 本人確認書類（運転免許証、マイナンバーカードなど顔写真付きのもの)",
        "持ち物には全部名前を書いてください。特に、・印のものは必ず持ってきてください。",
        "○晴れの日は外で遊ぶ",
        "○雨の日は図書室で本を読む",
        "◆駅から徒歩五分",
        "◆駐車場はありません",
    ] {
        assert!(p10.iter().any(|b| b == block), "{block}: {p10:#?}");
    }
    // p11: notes (※ under a price, ※1, ※ご注意), rows starting with 米, footnotes' marks inside rows.
    // The recognizer read every ※ as nothing
    let p11 = picture_blocks(ocr, "p11");
    for block in [
        "※価格は税込みです。",
        "※１土日祝日は除きます。",
        "※ご注意：数量限定のため、売り切れの際はご容赦ください。お一人様二点までとさせていただきます。",
        "今年の新米は甘くて美味しい。",
        "米を研いでから三十分ほど水に浸す。米国でも日本の米が人気だという。",
        "この制度は昨年始まった※1が、利用者はまだ少ない。詳しくは別紙*1を参照し、前述の注1の通りに手続きを進めてください。",
        "※2申請書は窓口でも受け取れます。",
        "米粉のパンは小麦のパンより重い。",
        "※３アレルギーのある方は店員にお申し出ください。",
    ] {
        assert!(p11.iter().any(|b| b == block), "{block}: {p11:#?}");
    }
    // p12: speech bubbles' columns stay one block each, a column's ※ read too
    assert_eq!(vec!["米を炊いて待ってるから早く帰ってきてね", "明日は晴れるかな", "※冗談だよ本気にしないで"], picture_blocks(ocr, "p12"));
}

#[test]
fn each_character_knows_what_else_it_may_be() {
    let Some(ocr) = ocr() else { return };
    let found_boxes: Mutex<Vec<Box>> = Mutex::new(Vec::new());
    let lines: Vec<OcrLine> = ["p1", "p6"]
        .iter()
        .flat_map(|name| ocr.read_with(&picture(name).unwrap(), |boxes| *found_boxes.lock().unwrap() = boxes.to_vec()).unwrap())
        .collect();
    // Where the lines are, told before they're read
    assert!(!found_boxes.lock().unwrap().is_empty());
    let looks: Vec<&OcrLine> = lines.iter().filter(|l| l.look.is_some()).collect();
    assert!(!looks.is_empty());
    for line in &looks {
        let alternatives = &line.look.as_ref().unwrap().alternatives;
        assert_eq!(line.text.chars().count(), alternatives.len(), "{}", line.text);
        for (i, c) in line.text.chars().enumerate() {
            assert!(!alternatives[i].contains(&c.to_string()) && alternatives[i].len() <= 3, "{c}: {:?}", alternatives[i]);
        }
    }
    // Some characters were close calls
    let close: Vec<String> = looks
        .iter()
        .flat_map(|line| {
            let alternatives = &line.look.as_ref().unwrap().alternatives;
            line.text.chars().enumerate().filter(|(i, _)| !alternatives[*i].is_empty()).map(|(i, c)| format!("{c}→{:?}", alternatives[i])).collect::<Vec<_>>()
        })
        .collect();
    println!("Alternatives: {close:?}");
    assert!(!close.is_empty());
}

#[test]
fn vertical_text_keeps_its_small_kana_and_punctuation() {
    let Some(ocr) = ocr() else { return };
    // The page's own lines, not the browser's buttons around it
    let lines: Vec<OcrLine> = ocr.read(&picture("p6").unwrap()).unwrap().into_iter().filter(|l| !japanese(&l.text).is_empty()).collect();
    let texts = texts(&lines);
    assert!(lines.iter().all(|l| l.vertical), "{texts:?}");
    // The detector may cut a column at a wide gap (after 、), so in pieces
    for expected in ["シャワーを浴びた。", "やっぱり、", "ゆっくりしていってね", "ちょっと待ってよ！"] {
        assert!(texts.iter().any(|t| t.contains(expected)), "{expected}: {texts:?}");
    }
    // Each character has its glyph's box, one under the other
    let line = lines.iter().find(|l| l.text.contains("やっぱり")).unwrap();
    let boxes: Vec<BoxF> = line.characters.iter().flatten().copied().collect();
    assert!(boxes.windows(2).all(|p| p[1].top >= p[0].top));
}

#[test]
fn a_line_knows_its_colours_and_its_characters_ink() {
    let Some(ocr) = ocr() else { return };
    // p4's banners: #fbb on #c33, #ddd on #222
    let lines = ocr.read(&picture("p4").unwrap()).unwrap();
    for (text, ink, background) in [("期間限定", 0xffbbbb, 0xcc3333), ("再生回数", 0xdddddd, 0x222222)] {
        let look = lines.iter().find(|l| l.text.contains(text)).unwrap().look.as_ref().unwrap();
        assert!(near(ink, look.ink, 24), "{text}: ink {}", hex(look.ink));
        assert!(near(background, look.background, 24), "{text}: background {}", hex(look.background));
        assert_eq!(None, look.outline, "{text}: outline");
    }
    // Its subtitles: white and yellow, outlined in black, about 6 pixels wide
    for (text, ink) in [("こんな所で", 0xffffff), ("おすすめ", 0xffff00)] {
        let look = lines.iter().find(|l| l.text.contains(text)).unwrap().look.as_ref().unwrap();
        assert!(near(ink, look.ink, 24), "{text}: ink {}", hex(look.ink));
        assert!(look.outline.is_some_and(|o| near(0x000000, o, 24)), "{text}: outline {:?}", look.outline.map(hex));
        assert!((3.0..=9.0).contains(&look.outline_width), "{text}: outline {} wide", look.outline_width);
    }
    // Rows and columns: almost every character's ink, inside where the character is, and a row's glyphs as tall as each other
    let columns: Vec<OcrLine> = ocr.read(&picture("p6").unwrap()).unwrap().into_iter().filter(|l| !japanese(&l.text).is_empty()).collect();
    for line in lines.iter().filter(|l| !japanese(&l.text).is_empty()).chain(&columns) {
        let look = line.look.as_ref().unwrap();
        let pairs: Vec<(BoxF, Option<BoxF>)> =
            line.characters.iter().zip(&look.glyphs).filter_map(|(cell, glyph)| cell.map(|c| (c, *glyph))).collect();
        assert!(pairs.iter().filter(|(_, g)| g.is_some()).count() as f64 >= pairs.len() as f64 * 0.9, "{}: {:?}", line.text, look.glyphs);
        for (cell, glyph) in pairs {
            if let Some(glyph) = glyph {
                assert!(
                    glyph.left >= cell.left - 1.0 && glyph.right <= cell.right + 1.0 && glyph.top >= cell.top && glyph.bottom <= cell.bottom,
                    "{}: {glyph:?} outside {cell:?}",
                    line.text
                );
            }
        }
    }
    let row = lines.iter().find(|l| l.text.contains("再生回数")).unwrap();
    let height = row.bounds.height() as f32;
    let heights: Vec<f32> = row.look.as_ref().unwrap().glyphs.iter().take(4).map(|g| g.unwrap().height()).collect();
    assert!(heights.iter().all(|&h| (height * 0.4..=height * 0.95).contains(&h)), "{heights:?} of {height}");
}

#[test]
fn a_row_at_a_slant_is_read_turned_upright() {
    let Some(ocr) = ocr() else { return };
    // p1's paragraphs as a photo of them would have them, turned 8° clockwise
    let page = picture("p1").unwrap();
    let expected = truth("p1");
    let lines: Vec<OcrLine> = ocr.read(&turned(&page, 8.0)).unwrap().into_iter().filter(|l| japanese(&l.text).len() >= 5).collect();
    let hits = found(&expected, &lines);
    assert!(hits as f64 >= expected.len() as f64 * 0.9, "{hits} of {}: {:?}", expected.len(), texts(&lines));
    for line in &lines {
        let angle = line.look.as_ref().unwrap().angle;
        assert!((angle - 8.0).abs() <= 1.5, "{}: turned {angle}", line.text);
    }
    // Each glyph where its character is: upright boxes centred inside the turned characters' boxes
    for line in &lines {
        for (cell, glyph) in line.characters.iter().zip(&line.look.as_ref().unwrap().glyphs) {
            let (Some(cell), Some(glyph)) = (cell, glyph) else { continue };
            assert!(
                (cell.left..=cell.right).contains(&glyph.center_x()) && (cell.top..=cell.bottom).contains(&glyph.center_y()),
                "{}: {glyph:?} outside {cell:?}",
                line.text
            );
        }
    }
    // A long row strays across itself even at 1.5°: read turned upright too
    let slight: Vec<OcrLine> = ocr.read(&turned_whole(&page, 1.5)).unwrap().into_iter().filter(|l| japanese(&l.text).len() >= 15).collect();
    assert!(!slight.is_empty(), "{:?}", texts(&slight));
    for line in &slight {
        let angle = line.look.as_ref().unwrap().angle;
        assert!((angle - 1.5).abs() <= 0.75, "{}: turned {angle}", line.text);
    }
}

#[test]
fn a_column_at_a_slant_is_read_turned_upright() {
    let Some(ocr) = ocr() else { return };
    // p6's columns turned 8° clockwise, p5's speech bubbles 12° the other way: read as
    // columns cut at the gaps between their glyphs, which a slant hides
    for (name, degrees) in [("p6", 8.0), ("p5", -12.0)] {
        let expected = truth(name);
        let lines: Vec<OcrLine> =
            ocr.read(&turned_whole(&picture(name).unwrap(), degrees)).unwrap().into_iter().filter(|l| japanese(&l.text).len() >= 3).collect();
        let hits = found(&expected, &lines);
        assert!(hits as f64 >= expected.len() as f64 * 0.9, "{name}: {hits} of {}: {:?}", expected.len(), texts(&lines));
        for line in &lines {
            assert!(line.vertical, "{}: a column", line.text);
        }
        // Turned as the page is; a short column whose …… and 、 make its ink look as sharp
        // upright (p6's ……やっぱり、) may be read upright, which it reads as well
        let upright: Vec<&OcrLine> = lines.iter().filter(|l| l.look.as_ref().unwrap().angle == 0.0).collect();
        assert!(upright.len() <= 1, "{name}: {:?} upright", upright.iter().map(|l| &l.text).collect::<Vec<_>>());
        for line in lines.iter().filter(|l| l.look.as_ref().unwrap().angle != 0.0) {
            let look = line.look.as_ref().unwrap();
            assert!((look.angle - degrees as f32).abs() <= 1.5, "{}: turned {}", line.text, look.angle);
            // Each glyph where its character is, its characters one after the other down the column
            for (cell, glyph) in line.characters.iter().zip(&look.glyphs) {
                let (Some(cell), Some(glyph)) = (cell, glyph) else { continue };
                assert!(
                    (cell.left..=cell.right).contains(&glyph.center_x()) && (cell.top..=cell.bottom).contains(&glyph.center_y()),
                    "{}: {glyph:?} outside {cell:?}",
                    line.text
                );
            }
            let boxes: Vec<BoxF> = line.characters.iter().flatten().copied().collect();
            assert!(boxes.windows(2).all(|p| p[1].center_y() >= p[0].center_y()), "{}: {boxes:?}", line.text);
        }
    }
    // A photo of p6 at 8° opened on a phone's screen (1080 × 2400, black above and below):
    // smaller, so the detector finds each column whole, and what's left of its slant once
    // turned upright mustn't join い to the dot of the う under it (そうり?こと)
    let photo = turned_whole(&picture("p6").unwrap(), 8.0);
    let photo = photo.scaled(1080, photo.height * 1080 / photo.width);
    let top = (2400 - photo.height) / 2;
    let screen = Picture::new(
        1080,
        2400,
        (0..1080 * 2400)
            .map(|i| {
                let y = i / 1080 - top;
                if (0..photo.height).contains(&y) { photo.get(i % 1080, y) } else { 0xff000000u32 as i32 }
            })
            .collect(),
    );
    let on_screen = ocr.read(&screen).unwrap();
    let on_screen = texts(&on_screen);
    for expected in ["そういうことだったのか", "シャワーを浴びた", "ちょっと待ってよ"] {
        assert!(on_screen.iter().any(|t| t.contains(expected)), "{expected}: {on_screen:?}");
    }
    // Upright, a column whose ……, 、 or narrow kana make its patch lean is read upright
    for line in ocr.read(&picture("p6").unwrap()).unwrap().into_iter().filter(|l| !japanese(&l.text).is_empty()) {
        assert_eq!(0.0, line.look.as_ref().unwrap().angle, "{}", line.text);
    }
}

#[test]
fn short_words_at_a_slant_are_read_turned_as_the_lines_near_them() {
    let Some(ocr) = ocr() else { return };
    // p8's signs and stickers: words of one to five characters, too short for their own
    // patch to say how far they're turned, read turned as the lines near them are
    let words: Vec<String> = truth_texts("p8").iter().map(|t| nfkc(t).chars().filter(|&c| !japanese(&c.to_string()).is_empty()).collect()).collect();
    for degrees in [15.0, -22.0] {
        let lines: Vec<OcrLine> =
            ocr.read(&turned_whole(&picture("p8").unwrap(), degrees)).unwrap().into_iter().filter(|l| !japanese(&l.text).is_empty()).collect();
        let texts = texts(&lines);
        for word in &words {
            assert!(texts.iter().any(|t| nfkc(t).contains(word.as_str())), "{degrees}°, {word}: {texts:?}");
        }
        // Turned as the page is, so they're drawn so too (入口 and 準備中 as columns)
        let turned = lines.iter().filter(|l| (l.look.as_ref().unwrap().angle - degrees as f32).abs() <= 2.0).count();
        assert!(
            turned + 1 >= lines.len(),
            "{degrees}°: {:?}",
            lines.iter().map(|l| format!("{} {}", l.text, l.look.as_ref().unwrap().angle)).collect::<Vec<_>>()
        );
        for column in ["入口", "準備中"] {
            let matching: Vec<&OcrLine> = lines.iter().filter(|l| l.text.contains(column)).collect();
            assert!(matching.len() == 1 && matching[0].vertical, "{degrees}°, {column}: {texts:?}");
        }
        // Read past the edges of its sign, white on green: not green ink on white, which would
        // draw over the sign as if it were the text
        for (word, ink, background) in [("出口", 0xffffff, 0x1a7f3c), ("営業中", 0xffffff, 0x1e4fa3), ("入口", 0xffffff, 0x7b3f00)] {
            let look = lines.iter().find(|l| l.text.contains(word)).unwrap().look.as_ref().unwrap();
            assert!(
                near(ink, look.ink, 40) && near(background, look.background, 40),
                "{degrees}°, {word}: ink {:06x}, background {:06x}",
                look.ink & 0xffffff,
                look.background & 0xffffff
            );
        }
        // 禁煙's glyphs as big as 営業中's (about the same size of text), not taking in its sign's frame
        let height = |word: &str| {
            lines.iter().find(|l| l.text.contains(word)).unwrap().look.as_ref().unwrap().glyphs.iter().flatten().map(|g| g.height()).fold(f32::MIN, f32::max)
        };
        assert!(height("禁煙") <= height("営業中") * 1.4, "{degrees}°: 禁煙 {}, 営業中 {}", height("禁煙"), height("営業中"));
    }
    // Upright, none turned: not a lone glyph read surer at a slant (p3's 猫), nor a drawing's window
    for name in ["p8", "p3", MANGA_PAGE] {
        for line in ocr.read(&picture(name).unwrap()).unwrap().into_iter().filter(|l| !japanese(&l.text).is_empty()) {
            assert_eq!(0.0, line.look.as_ref().map_or(0.0, |l| l.angle), "{name}: {}", line.text);
        }
    }
}

/// Not a check: how many of each page's characters are read with the page turned by each of
/// [SWEEP_ANGLES], as a photo of it might be: rows (p1, p4: long lines of small text and
/// subtitles), short words (p3's cards, p8's signs and stickers) and columns (p2, p5, p6). Run
/// with HIROI_OCR_SWEEP=1 in the environment.
#[test]
fn sweep_of_angles() {
    let Some(ocr) = ocr() else { return };
    if std::env::var("HIROI_OCR_SWEEP").as_deref() != Ok("1") {
        return;
    }
    let mut report = format!("page {}\n", SWEEP_ANGLES.iter().map(|a| format!("{:>7}", format!("{a}°"))).collect::<String>());
    let mut all = vec![0usize; SWEEP_ANGLES.len()];
    let mut total = 0;
    let mut ms = 0;
    for name in ["p1", "p4", "p3", "p8", "p2", "p5", "p6"] {
        let page = picture(name).unwrap();
        let expected = truth(name);
        let hits: Vec<usize> = SWEEP_ANGLES
            .iter()
            .map(|&angle| {
                let started = Instant::now();
                let lines = ocr.read(&turned_whole(&page, angle)).unwrap();
                ms += started.elapsed().as_millis();
                found(&expected, &lines)
            })
            .collect();
        for (a, h) in all.iter_mut().zip(&hits) {
            *a += h;
        }
        total += expected.len();
        report += &format!(
            "{name:<4}{}\n",
            hits.iter().map(|&h| format!("{:>7}", format!("{:.0}%", 100.0 * h as f64 / expected.len() as f64))).collect::<String>()
        );
    }
    report += &format!("all {}\n", all.iter().map(|&h| format!("{:>7}", format!("{:.0}%", 100.0 * h as f64 / total as f64))).collect::<String>());
    report += &format!("{} pages read in {ms} ms\n", SWEEP_ANGLES.len() * 7);
    println!("{report}");
}

#[test]
fn a_speech_bubble_is_one_box() {
    let Some(ocr) = ocr() else { return };
    let blocks = blocks(ocr, "p5");
    // Each bubble's columns, right to left; the sound effect on its own
    assert_eq!(4, blocks.len(), "{blocks:?}");
    for columns in [vec!["本気で", "行くつもりか"], vec!["当たり前だろ", "約束したんだ"], vec!["待って", "私も一緒に", "連れて行って"]] {
        let matching: Vec<&String> = blocks.iter().filter(|b| b.contains(columns[0])).collect();
        assert_eq!(1, matching.len(), "{blocks:?}");
        let block = matching[0];
        assert!(columns.windows(2).all(|p| block.find(p[0]).unwrap() < block.find(p[1]).unwrap_or(0)), "{block}");
    }
    assert!(blocks.iter().any(|b| b.starts_with("ドン") && b.chars().count() <= 3), "{blocks:?}");
}

#[test]
fn a_paragraph_is_one_box_and_paragraphs_stay_apart() {
    let Some(ocr) = ocr() else { return };
    // Rows, each paragraph a box of its own (the heading too)
    let rows = blocks(ocr, "p1");
    let truth = truth_texts("p1");
    assert_eq!(truth.len(), rows.len(), "{rows:?}");
    for paragraph in &truth {
        let chars = japanese(paragraph);
        assert!(
            rows.iter().any(|r| japanese(r).iter().filter(|c| chars.contains(c)).count() as f64 >= chars.len() as f64 * 0.9),
            "{paragraph}: {rows:?}"
        );
    }
    // Columns: each a paragraph of its own, in pieces where the detector cut one (……やっぱり、 | そういうことだったのか)
    let columns = blocks(ocr, "p6");
    assert_eq!(5, columns.len(), "{columns:?}");
    assert!(columns.iter().any(|c| c.contains("やっぱり") && c.contains("そういうこと")), "{columns:?}");
    // Furigana stays beside its column, which stays apart from the next
    let ruby = blocks(ocr, "p2");
    assert!(ruby.iter().all(|r| !(r.contains("夜更け") && r.contains("祖母"))), "{ruby:?}");
    assert!(ruby.iter().any(|r| r == "とどろ"), "{ruby:?}");
}

#[test]
fn a_manga_pages_bubbles_are_one_box_each() {
    let Some(ocr) = ocr() else { return };
    // The page drawn for the tests (scripts/make-test-manga.py) in mokuro's reader, its text
    // hidden: a box for each bubble, the narration, the sound effect and the sign, as truth.json
    // has them (the sign's two rows in one box)
    let blocks = blocks(ocr, MANGA_PAGE);
    let texts = truth_texts(MANGA_PAGE);
    assert_eq!(texts.len() - 1, blocks.len(), "{blocks:?}");
    for text in &texts {
        let expected = japanese(text);
        assert!(
            blocks.iter().any(|b| japanese(b).iter().filter(|c| expected.contains(c)).count() as f64 >= expected.len() as f64 * 0.8),
            "{text}: {blocks:?}"
        );
    }
    // Each box a bubble's whole text, not two bubbles': no box has more than one's
    let most = texts.iter().map(|t| japanese(t).len()).max().unwrap();
    for block in &blocks {
        assert!(japanese(block).len() <= most + 2, "{block}: {blocks:?}");
    }
}

/// The test manga page at 40% on a phone's screen (1080 × 2400)
fn snow_page() -> Picture {
    load_png(&resources().join("mokuro/snow/001.png"))
}

#[test]
fn an_area_read_by_hand_finds_small_text_the_whole_screen_doesnt() {
    let Some(ocr) = ocr() else { return };
    // The test manga page at 40% on a phone's screen (1080 × 2400), so small: the detector
    // looks for text on the whole screen shrunk to 960 pixels long, and finds little of it
    let page = snow_page();
    let small = page.scaled(page.width * 2 / 5, page.height * 2 / 5);
    let screen = Picture::new(
        1080,
        2400,
        (0..1080 * 2400).map(|i| if i % 1080 < small.width && i / 1080 < small.height { small.get(i % 1080, i / 1080) } else { -1 }).collect(),
    );
    let whole = ocr.read(&screen).unwrap();
    // Its bubbles and the narration, as mokuro has their boxes (on the page)
    let areas = [
        (Box::new(346, 653, 525, 922), "早くしないと雪だるまを作る時間がなくなっちゃう"),
        (Box::new(961, 621, 1093, 894), "うーんあと五分だけ寝かせてくれ"),
        (Box::new(1074, 83, 1156, 383), "その日の朝町は一面の雪だった"),
        (Box::new(429, 95, 527, 400), "ねえ起きて外が真っ白だよ"),
        (Box::new(659, 1167, 758, 1428), "わかったよ行けばいいんだろ"),
    ];
    let (mut by_area, mut by_screen, mut total) = (0, 0, 0);
    for (b, text) in areas {
        // Drawn a little bigger than the text, as a finger would
        let area = Box::new(b.left * 2 / 5 - 8, b.top * 2 / 5 - 8, b.right * 2 / 5 + 8, b.bottom * 2 / 5 + 8);
        let lines = ocr.read_area(&screen, &area).unwrap();
        let middle = |l: &OcrLine| area.contains_point((l.bounds.left + l.bounds.right) / 2, (l.bounds.top + l.bounds.bottom) / 2);
        for line in &lines {
            assert!(middle(line), "{} at {:?}, outside {area:?}", line.text, line.bounds);
        }
        let inside: Vec<OcrLine> = whole.iter().filter(|l| middle(l)).cloned().collect();
        by_area += found(&japanese(text), &lines);
        by_screen += found(&japanese(text), &inside);
        total += japanese(text).len();
    }
    println!("Areas read by hand: {by_area} of {total} characters; the whole screen read: {by_screen}");
    assert!(by_area as f64 >= total as f64 * 0.9, "{by_area} of {total}");
    assert!(by_area > by_screen + total / 4, "{by_area}, the whole screen {by_screen}");
}

#[test]
fn an_area_read_by_hand_has_its_lines_where_they_are() {
    let Some(ocr) = ocr() else { return };
    // The bubble 早くしないと…, its columns where mokuro found them on the page
    let lines = ocr.read_area(&snow_page(), &Box::new(330, 630, 545, 940)).unwrap();
    let firsts: Vec<&OcrLine> = lines.iter().filter(|l| l.text.starts_with("早く")).collect();
    assert_eq!(1, firsts.len(), "{:?}", texts(&lines));
    let first = firsts[0];
    let b = first.bounds;
    assert!((b.left - 480).abs() <= 12 && (b.right - 525).abs() <= 12 && (b.top - 655).abs() <= 15, "{b:?}");
    assert!(first.vertical);
    // Its characters one under the other, inside the column
    let boxes: Vec<BoxF> = first.characters.iter().flatten().copied().collect();
    assert!(boxes.windows(2).all(|p| p[1].center_y() > p[0].center_y()), "{boxes:?}");
    assert!(boxes.iter().all(|c| (b.left as f32..=b.right as f32).contains(&c.center_x())), "{boxes:?}");
}

// ---- Of the port's own -------------------------------------------------------------------------

/// The same models, the lines read one after another
fn sequential() -> Option<PaddleOcr> {
    let models = MODELS.as_ref()?;
    Some(PaddleOcr::new(models.detector.clone(), models.recognizer.clone(), &models.characters).with_workers(1))
}

#[test]
fn lines_read_at_once_are_the_lines_read_one_after_another() {
    let (Some(ocr), Some(sequential)) = (ocr(), sequential()) else { return };
    let ocr = PaddleOcr::new(MODELS.as_ref().unwrap().detector.clone(), MODELS.as_ref().unwrap().recognizer.clone(), &MODELS.as_ref().unwrap().characters)
        .with_workers(4.max(ocr.workers()));
    for name in ["p3", "p5", "p8"] {
        let picture = picture(name).unwrap();
        assert_eq!(sequential.read(&picture).unwrap(), ocr.read(&picture).unwrap(), "{name}");
    }
    // Short words turned as the lines near them, read at once too
    let turned = turned_whole(&picture("p8").unwrap(), 15.0);
    assert_eq!(sequential.read(&turned).unwrap(), ocr.read(&turned).unwrap());
}

/// ONNX Runtime's one session run by many threads at once, on lines of different lengths, gives
/// exactly what it gives them one after another. Needs its library, ORT_DYLIB_PATH, else skipped
#[cfg(feature = "ort")]
#[test]
fn a_session_run_by_many_threads_at_once_gives_the_same() {
    use crate::ocr::engines::OrtModel;
    let Some(dir) = models_dir() else { return };
    if std::env::var_os("ORT_DYLIB_PATH").is_none() {
        eprintln!("no ONNX Runtime library (ORT_DYLIB_PATH)");
        return;
    }
    let recognizer = ModelFiles::in_dir(&dir).recognizer;
    // A page's rows of 48 pixels, 80 to 780 wide, as the recognizer takes them
    let page = picture("p1").unwrap();
    let lines: Vec<(Vec<f32>, [usize; 4])> = (0..24)
        .map(|i| {
            let (top, width) = (i * 48, 80 + i * 700 / 23);
            let channel = |shift: i32| (0..48 * width).map(move |p| (shift, p));
            let values = [0, 8, 16].into_iter().flat_map(channel);
            let values = values.map(|(shift, p)| ((page.get(p % width, top + p / width) >> shift) & 0xff) as f32 / 127.5 - 1.0);
            (values.collect(), [1, 3, 48, width as usize])
        })
        .collect();
    let one_at_a_time = OrtModel::load(&recognizer, 1).unwrap();
    let expected: Vec<Tensor> = lines.iter().map(|(values, shape)| one_at_a_time.run(values, shape).unwrap()).collect();
    let at_once = OrtModel::load(&recognizer, 1).unwrap().at_once().shrinking_after_runs().unwrap();
    std::thread::scope(|scope| {
        for thread in 0..8 {
            let (at_once, lines, expected) = (&at_once, &lines, &expected);
            scope.spawn(move || {
                for run in 0..2 * lines.len() {
                    let i = (thread * 3 + run) % lines.len();
                    let out = at_once.run(&lines[i].0, &lines[i].1).unwrap();
                    assert!(out.shape == expected[i].shape && out.values == expected[i].values, "line {i}, thread {thread}");
                }
            });
        }
    });
}

#[cfg(feature = "tract")]
#[test]
fn warming_up_makes_the_detectors_plan_for_the_screen() {
    let Some(dir) = models_dir() else { return };
    let files = ModelFiles::in_dir(&dir);
    let detector = Arc::new(TractModel::detector(&files.detector).unwrap());
    let recognizer = |_: &[f32], _: &[usize]| Tensor { values: vec![1.0], shape: vec![1, 1, 1] };
    let ocr = Arc::new(PaddleOcr::new(detector.clone(), Arc::new(recognizer), "+あ"));
    assert!(detector.cached_plans().is_empty());
    PaddleOcr::warm_up_in_background(&ocr, 1080, 2400).join().unwrap();
    assert_eq!(vec![vec![1, 3, 960, 448]], detector.cached_plans());
}

#[cfg(feature = "tract")]
#[test]
fn the_screens_plans_are_kept_ahead_of_others() {
    let Some(dir) = models_dir() else { return };
    let files = ModelFiles::in_dir(&dir);
    let detector = Arc::new(TractModel::detector(&files.detector).unwrap().with_cached_plans(3));
    let recognizer = |_: &[f32], _: &[usize]| Tensor { values: vec![1.0], shape: vec![1, 1, 1] };
    let ocr = PaddleOcr::new(detector.clone(), Arc::new(recognizer), "+あ");
    let run = |h: usize, w: usize| detector.run(&vec![0.0; 3 * h * w], &[1, 3, h, w]).unwrap();
    ocr.warm_up(1080, 2400);
    run(96, 320);
    run(160, 640);
    // Three sizes kept: a fourth pushes out the one used longest ago, but not the screen's
    run(224, 960);
    assert_eq!(vec![vec![1, 3, 960, 448], vec![1, 3, 160, 640], vec![1, 3, 224, 960]], detector.cached_plans());
    // The last two sizes warmed up for are the screen's (upright and turned)
    ocr.warm_up(2400, 1080);
    ocr.warm_up(1080, 1080);
    assert_eq!(vec![vec![1, 3, 224, 960], vec![1, 3, 448, 960], vec![1, 3, 960, 960]], detector.cached_plans());
}

fn box_json(b: &Option<BoxF>) -> Value {
    match b {
        Some(b) => json!([b.left as f64, b.top as f64, b.right as f64, b.bottom as f64]),
        None => Value::Null,
    }
}

fn lines_json(lines: &[OcrLine]) -> Value {
    Value::Array(
        lines
            .iter()
            .map(|l| {
                let mut o = json!({
                    "text": l.text,
                    "bounds": [l.bounds.left, l.bounds.top, l.bounds.right, l.bounds.bottom],
                    "vertical": l.vertical,
                    "confidence": l.confidence as f64,
                    "characters": l.characters.iter().map(box_json).collect::<Vec<_>>(),
                });
                if let Some(look) = &l.look {
                    o["look"] = json!({
                        "ink": look.ink, "background": look.background, "stroke": look.stroke as f64,
                        "outline": look.outline, "outlineWidth": look.outline_width as f64, "angle": look.angle as f64,
                        "shadow": look.shadow, "glyphs": look.glyphs.iter().map(box_json).collect::<Vec<_>>(),
                        "alternatives": look.alternatives,
                    });
                }
                o
            })
            .collect(),
    )
}

/// A model timed: how long its runs took, all told
struct Timed {
    model: Arc<dyn OcrModel>,
    nanos: std::sync::atomic::AtomicU64,
}

impl OcrModel for Timed {
    fn run(&self, input: &[f32], shape: &[usize]) -> Result<Tensor, OcrError> {
        let started = Instant::now();
        let out = self.model.run(input, shape);
        self.nanos.fetch_add(started.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        out
    }

    fn prepare(&self, shape: &[usize]) {
        self.model.prepare(shape)
    }
}

/// How long the test pictures take, warm (plans made for every size), the lines read by
/// `workers` at once; and how much of it is the detector's and the recognizer's (summed over the
/// threads reading lines at once)
fn time_pages(pictures: &[(String, Picture)], detector: Arc<dyn OcrModel>, recognizer: Arc<dyn OcrModel>, workers: usize) {
    let detector = Arc::new(Timed { model: detector, nanos: Default::default() });
    let recognizer = Arc::new(Timed { model: recognizer, nanos: Default::default() });
    let ocr = PaddleOcr::new(detector.clone(), recognizer.clone(), &MODELS.as_ref().unwrap().characters).with_workers(workers);
    for (_, picture) in pictures {
        ocr.read(picture).unwrap();
    }
    for round in 0..3 {
        detector.nanos.store(0, std::sync::atomic::Ordering::Relaxed);
        recognizer.nanos.store(0, std::sync::atomic::Ordering::Relaxed);
        let mut total = 0;
        let mut each = String::new();
        for (name, picture) in pictures {
            let started = Instant::now();
            ocr.read(picture).unwrap();
            let ms = started.elapsed().as_millis();
            total += ms;
            each += &format!("  {name} {ms}\n");
        }
        if round == 2 {
            print!("{each}");
        }
        let ms = |t: &Timed| t.nanos.load(std::sync::atomic::Ordering::Relaxed) / 1_000_000;
        println!("{workers} workers: round {round} total {total} ms (detector {} ms, recognizer {} ms of threads)", ms(&detector), ms(&recognizer));
    }
}

/// An area read by hand (p1's line of opening hours, as the app's OcrBenchmarkTest reads it) 5
/// times with a detector as the app's, after the page: each read's time and the plans made
fn time_area(models: &Models) {
    #[cfg(feature = "tract")]
    let tract = Arc::new(TractModel::detector(&ModelFiles::in_dir(&models_dir().unwrap()).detector).unwrap());
    #[cfg(feature = "tract")]
    let detector: Arc<dyn OcrModel> = tract.clone();
    #[cfg(not(feature = "tract"))]
    let detector = models.detector.clone();
    let detector = Arc::new(Timed { model: detector, nanos: Default::default() });
    let recognizer = Arc::new(Timed { model: models.recognizer.clone(), nanos: Default::default() });
    let ocr = PaddleOcr::new(detector.clone(), recognizer.clone(), &models.characters);
    let page = picture("p1").unwrap();
    let started = Instant::now();
    ocr.read(&page).unwrap();
    println!("p1, plan made: {} ms", started.elapsed().as_millis());
    let area = Box::new(0, page.height * 33 / 100, page.width * 70 / 100, page.height * 38 / 100);
    let mut each = Vec::new();
    let ms = |t: &Timed| t.nanos.swap(0, std::sync::atomic::Ordering::Relaxed) / 1_000_000;
    let (_, _) = (ms(&detector), ms(&recognizer));
    for _ in 0..5 {
        let started = Instant::now();
        ocr.read_area(&page, &area).unwrap();
        each.push((started.elapsed().as_millis(), ms(&detector), ms(&recognizer)));
    }
    let started = Instant::now();
    ocr.read(&page).unwrap();
    println!(
        "area of p1 {}x{} at {:?}: (ms, of it the detector's, the recognizer's of threads) {each:?}; p1 again {} ms",
        area.width(),
        area.height(),
        PaddleOcr::AREA_ZOOMS,
        started.elapsed().as_millis()
    );
    #[cfg(feature = "tract")]
    println!("plans kept: {:?}", tract.cached_plans());
}

/// Not a check: every line read on the test pictures, as JSON (HIROI_OCR_DUMP=file), to compare
/// with the Kotlin's (a test of the same shape run on the JVM); and how long the pages take
/// (HIROI_OCR_TIMINGS=1), the lines read at once and one after another
#[test]
fn dump_and_timings() {
    let Some(ocr) = ocr() else { return };
    let names: Vec<String> = (1..=8).map(|i| format!("p{i}")).chain(["2026-12-05_12-08-01_dev-GitJournal".into(), MANGA_PAGE.into()]).collect();
    if std::env::var("HIROI_OCR_TIMINGS").as_deref() == Ok("1") {
        let pictures: Vec<(String, Picture)> = names.iter().map(|n| (n.clone(), picture(n).unwrap())).collect();
        let models = MODELS.as_ref().unwrap();
        // The tests' detector keeps two sizes' plans, and these pictures have five: one that keeps them all
        #[cfg(feature = "tract")]
        let detector: Arc<dyn OcrModel> = {
            let dir = models_dir().unwrap();
            let detector = TractModel::detector(&ModelFiles::in_dir(&dir).detector).unwrap().with_cached_plans(8);
            for (_, picture) in &pictures {
                let started = Instant::now();
                detector.prepare(&ocr.detector_shape(picture.width, picture.height));
                println!("plan for {:?}: {} ms", ocr.detector_shape(picture.width, picture.height), started.elapsed().as_millis());
            }
            if std::env::var("HIROI_OCR_ENGINE").as_deref() == Ok("ort") { models.detector.clone() } else { Arc::new(detector) }
        };
        #[cfg(not(feature = "tract"))]
        let detector = models.detector.clone();
        for workers in [ocr.workers(), 1] {
            time_pages(&pictures, detector.clone(), models.recognizer.clone(), workers);
        }
        time_area(models);
    }
    let Some(file) = std::env::var_os("HIROI_OCR_DUMP") else { return };
    let mut all = serde_json::Map::new();
    for name in &names {
        all.insert(name.clone(), lines_json(&ocr.read(&picture(name).unwrap()).unwrap()));
    }
    for (name, degrees) in [("p1", 8.0), ("p6", 8.0), ("p5", -12.0), ("p8", 15.0), ("p8", -22.0), ("p1", 1.5)] {
        all.insert(format!("{name}@{degrees:?}"), lines_json(&ocr.read(&turned_whole(&picture(name).unwrap(), degrees)).unwrap()));
    }
    all.insert("p1@turned8".into(), lines_json(&ocr.read(&turned(&picture("p1").unwrap(), 8.0)).unwrap()));
    let page = snow_page();
    let small = page.scaled(page.width * 2 / 5, page.height * 2 / 5);
    let screen = Picture::new(
        1080,
        2400,
        (0..1080 * 2400).map(|i| if i % 1080 < small.width && i / 1080 < small.height { small.get(i % 1080, i / 1080) } else { -1 }).collect(),
    );
    all.insert("snow-screen".into(), lines_json(&ocr.read(&screen).unwrap()));
    let b = Box::new(346, 653, 525, 922);
    all.insert(
        "snow-area".into(),
        lines_json(&ocr.read_area(&screen, &Box::new(b.left * 2 / 5 - 8, b.top * 2 / 5 - 8, b.right * 2 / 5 + 8, b.bottom * 2 / 5 + 8)).unwrap()),
    );
    all.insert("snow-page-area".into(), lines_json(&ocr.read_area(&page, &Box::new(330, 630, 545, 940)).unwrap()));
    std::fs::write(file, serde_json::to_string_pretty(&Value::Object(all)).unwrap()).unwrap();
    let sum = page.pixels.iter().fold(0i64, |a, &p| a.wrapping_mul(31).wrapping_add(p as i64));
    println!("snow page checksum {sum}");
}

/// Handwriting's recognizers side by side (run with --ignored --nocapture): the strokes
/// (japanese::handwriting, lenient and strict) and the OCR's recognizer, on kanji from the JLPT
/// levels written as KanjiVG has them, shaky, very shaky, out of order, and with two strokes joined
/// into one as a hurried hand writes them: how often each finds the kanji first and in the first five
#[test]
#[ignore]
fn compares_the_handwriting_recognizers() {
    use crate::japanese::handwriting::{Templates, picture};
    use crate::japanese::kanji_lists::kanji_levels;
    let Some(ocr) = ocr() else { return };
    let templates = Templates::app();
    let kanji: Vec<String> = kanji_levels::all()
        .values()
        .filter(|l| l.jlpt.is_some())
        .map(|l| l.kanji.clone())
        .step_by(5)
        .filter(|k| templates.check(&[], 900.0, 900.0, k).is_some())
        .take(200)
        .collect();
    type Writing = fn(&str, u64) -> Vec<Vec<(f32, f32)>>;
    let ways: [(&str, Writing); 5] = [
        ("as KanjiVG has it", |k, _| handwritten(k, 0.0, 1)),
        ("shaky (1.5%)", |k, s| handwritten(k, 0.015, s)),
        ("very shaky (3%)", |k, s| handwritten(k, 0.03, s)),
        ("first two strokes swapped", |k, s| {
            let mut w = handwritten(k, 0.015, s);
            if w.len() > 1 {
                w.swap(0, 1);
            }
            w
        }),
        ("first two strokes joined", |k, s| {
            let mut w = handwritten(k, 0.015, s);
            if w.len() > 1 {
                let second = w.remove(1);
                w[0].extend(second);
            }
            w
        }),
    ];
    println!("{} kanji", kanji.len());
    println!("{:<28} {:>16} {:>16} {:>16}", "", "strokes", "strokes strict", "OCR");
    for (name, write) in ways {
        let mut counts = [[0usize; 2]; 3];
        let mut times = [std::time::Duration::ZERO; 3];
        for (i, k) in kanji.iter().enumerate() {
            let strokes = write(k, i as u64 + 1);
            let mut tally = |n: usize, found: Vec<String>, started: Instant| {
                times[n] += started.elapsed();
                let found = crate::japanese::written_kanji::of_all(&found);
                match found.iter().position(|f| f == k) {
                    Some(0) => {
                        counts[n][0] += 1;
                        counts[n][1] += 1
                    }
                    Some(r) if r < 5 => counts[n][1] += 1,
                    _ => {}
                }
            };
            let started = Instant::now();
            tally(0, templates.recognize(&strokes, 900.0, 900.0, false, 10), started);
            let started = Instant::now();
            tally(1, templates.recognize(&strokes, 900.0, 900.0, true, 10), started);
            let started = Instant::now();
            tally(2, ocr.read_character(&picture(&strokes, 900.0, 900.0, 48), 40).unwrap(), started);
        }
        let cell = |n: usize| format!("{:>3}% / {:>3}%", 100 * counts[n][0] / kanji.len(), 100 * counts[n][1] / kanji.len());
        println!("{name:<28} {:>16} {:>16} {:>16}", cell(0), cell(1), cell(2));
        println!("{:<28} {:>16?} {:>16?} {:>16?}", "  (each)", times[0] / kanji.len() as u32, times[1] / kanji.len() as u32, times[2] / kanji.len() as u32);
    }
}
