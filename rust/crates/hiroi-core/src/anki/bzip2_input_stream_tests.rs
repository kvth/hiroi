use super::*;
use std::io::{BufRead, BufReader};

fn fixture() -> Vec<u8> {
    std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/bzip2/two-streams.bz2")).unwrap()
}

/// What two-streams.bz2 holds, as bzip2 wrote it: 6,000 lines in 100 kB blocks (bzip2 -1;
/// runs of x up to 299 long, Japanese text), then a second stream (bzip2 -9) with a line of
/// 500 あ, the two files one after the other as `cat` puts them together.
fn expected() -> String {
    let mut s = String::new();
    for i in 0..6000 {
        s.push_str(&format!("{i}\t日本語の文{}です。\t{}\n", i % 97, "x".repeat(i % 300)));
    }
    s.push_str(&format!("tail\t{}\n", "あ".repeat(500)));
    s
}

fn read_all(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    Bzip2InputStream::new(bytes)?.read_to_end(&mut out)?;
    Ok(out)
}

#[test]
fn reads_what_bzip2_wrote_in_several_blocks_and_streams() {
    let text = String::from_utf8(read_all(&fixture()).unwrap()).unwrap();
    assert_eq!(expected(), text);
}

#[test]
fn reads_line_by_line() {
    let bytes = fixture();
    let lines: Vec<String> =
        BufReader::new(Bzip2InputStream::new(&bytes[..]).unwrap()).lines().map(|l| l.unwrap()).collect();
    assert_eq!(6001, lines.len());
    assert_eq!(format!("5999\t日本語の文82です。\t{}", "x".repeat(299)), lines[5999]);
}

#[test]
fn a_broken_file_throws() {
    let mut bytes = fixture();
    let i = bytes.len() / 3;
    bytes[i] ^= 0x10;
    assert!(read_all(&bytes).is_err());
}

#[test]
fn a_file_that_ends_too_soon_throws() {
    let bytes = &fixture()[..5000];
    assert!(read_all(bytes).is_err());
}

#[test]
fn another_file_is_no_bzip2() {
    assert!(Bzip2InputStream::new(&b"hello"[..]).is_err());
}
