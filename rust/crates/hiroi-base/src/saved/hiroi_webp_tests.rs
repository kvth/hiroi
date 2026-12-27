use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

fn entries_map() -> IndexMap<String, Vec<u8>> {
    IndexMap::from([
        ("capture.json".to_string(), br#"{"format":1}"#.to_vec()),
        ("tree.json".to_string(), b"{}".to_vec()),
    ])
}

fn written(image: &[u8], entries: &IndexMap<String, Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    write(image, entries, &mut out).unwrap();
    out
}

/// A file of `bytes`, deleted when dropped
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn file(bytes: &[u8]) -> TempFile {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "hiroi-{}-{}.webp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, bytes).unwrap();
    TempFile(path)
}

/// The VP8X chunk's flags and the canvas size it says
fn header(webp: &[u8]) -> (u32, u32, u32) {
    assert_eq!(b"VP8X", &webp[12..16]);
    let u24 = |at: usize| u32::from(webp[at]) | (u32::from(webp[at + 1]) << 8) | (u32::from(webp[at + 2]) << 16);
    (u32::from(webp[20]), u24(24) + 1, u24(27) + 1)
}

/// What another reader makes of a WebP: its width, height and pixels as RGB(A)
fn decode(webp: &[u8]) -> (u32, u32, Vec<u8>, bool) {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(webp)).unwrap();
    let (width, height) = decoder.dimensions();
    let mut pixels = vec![0; decoder.output_buffer_size().unwrap()];
    decoder.read_image(&mut pixels).unwrap();
    (width, height, pixels, decoder.has_alpha())
}

#[test]
fn a_lossless_picture_gets_the_extended_header_and_the_data() {
    let webp = written(&LOSSLESS, &entries_map());
    assert_eq!((0, 3, 2), header(&webp));
    // The RIFF size is the rest of the file
    assert_eq!(
        webp.len() - 8,
        (usize::from(webp[4])) | (usize::from(webp[5]) << 8) | (usize::from(webp[6]) << 16)
    );
    let f = file(&webp);
    let read = entries(&f.0).unwrap().unwrap();
    assert_eq!(entries_map().keys().collect::<Vec<_>>(), read.keys().collect::<Vec<_>>());
    for (name, bytes) in entries_map() {
        assert_eq!(bytes, read[&name]);
    }
    assert!(has_data(&mut Cursor::new(webp.as_slice())));
    // Still a picture other readers read
    let (width, height, pixels, alpha) = decode(&webp);
    assert_eq!(3, width);
    assert_eq!(2, height);
    let channels = if alpha { 4 } else { 3 };
    assert_eq!([0x0a, 0x14, 0x1e], pixels[0..3]);
    assert_eq!(3 * 2 * channels, pixels.len());
}

#[test]
fn alpha_and_lossy_pictures_are_said_so() {
    assert_eq!((0x10, 3, 2), header(&written(&LOSSLESS_ALPHA, &entries_map())));
    let lossy = written(&LOSSY, &entries_map());
    assert_eq!((0, 3, 2), header(&lossy));
    assert_eq!((3, 2), size(&lossy).unwrap());
    assert_eq!(3, decode(&lossy).0);
}

#[test]
fn writing_again_replaces_the_data() {
    let again = written(
        &written(&LOSSLESS, &entries_map()),
        &IndexMap::from([("capture.json".to_string(), b"{}".to_vec())]),
    );
    let f = file(&again);
    assert_eq!(vec!["capture.json"], entries(&f.0).unwrap().unwrap().keys().collect::<Vec<_>>());
    assert_eq!(1, again.windows(4).filter(|w| w == b"VP8X").count());
}

#[test]
fn a_picture_without_data_or_no_picture_has_none() {
    assert!(entries(&file(&LOSSLESS).0).unwrap().is_none());
    assert!(!has_data(&mut Cursor::new(LOSSLESS.as_slice())));
    assert!(entries(&file(b"PK\x03\x04 not a picture").0).unwrap().is_none());
    assert!(!has_data(&mut Cursor::new([0u8; 4])));
    // Cut off in the middle of the picture
    assert!(!has_data(&mut Cursor::new(&written(&LOSSLESS, &entries_map())[..30])));
}

#[test]
fn the_saved_screens_in_the_tests_are_such() {
    let folder = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/captures"));
    let captures: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".hiroi.webp"))
        .collect();
    assert!(!captures.is_empty());
    for file in captures {
        let name = file.display().to_string();
        let entries = entries(&file).unwrap().unwrap_or_else(|| panic!("{name} has no data"));
        for needed in ["capture.json", "blocks.json", "source.json"] {
            assert!(entries.contains_key(needed), "{name}");
        }
        assert!(has_data(&mut std::io::BufReader::new(File::open(&file).unwrap())), "{name}");
    }
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

/// 3 × 2 pixels of #0a141e, as libwebp writes them: lossless, lossless with alpha, lossy
static LOSSLESS: std::sync::LazyLock<Vec<u8>> =
    std::sync::LazyLock::new(|| hex("524946461e000000574542505650384c110000002f0240000007508a2ad4a3ff8188e87f0000"));
static LOSSLESS_ALPHA: std::sync::LazyLock<Vec<u8>> =
    std::sync::LazyLock::new(|| hex("524946461e000000574542505650384c110000002f0240001007508a2ad4a3808188e87f0000"));
static LOSSY: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
    hex("524946462e0000005745425056503820220000007001009d012a030002000140262594027401400000fefc378157f7d4e83e2be00000")
});
