//! No Kotlin tests of its own (Java's ZipFile and ZipOutputStream); these are mine.

use std::io::Cursor;

use super::super::zip_stream::ZipStream;
use super::*;

fn big() -> Vec<u8> {
    (0..200_000u32).flat_map(|i| (i % 251).to_le_bytes()).collect()
}

/// Every entry's name and data, read from the central directory
fn read_all(zip: &[u8]) -> io::Result<Vec<(String, Vec<u8>)>> {
    let mut archive = ZipArchive::new(Cursor::new(zip))?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        out.push((entry.entry().name.clone(), data));
    }
    Ok(out)
}

/// Every entry's name and data, read as it comes
fn streamed(zip: &[u8]) -> io::Result<Vec<(String, Vec<u8>)>> {
    let mut stream = ZipStream::new(io::BufReader::with_capacity(7, zip));
    let mut out = Vec::new();
    while let Some(name) = stream.next_entry()? {
        let mut data = Vec::new();
        stream.read_to_end(&mut data)?;
        out.push((name, data));
    }
    Ok(out)
}

fn entries(list: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
    list.iter().map(|(n, d)| (n.to_string(), d.to_vec())).collect()
}

#[test]
fn writes_entries_stored_deflated_and_streamed_that_read_back_both_ways() {
    let mut zip = ZipWriter::new(Vec::new());
    zip.start_file("a.txt", FileOptions::stored()).unwrap();
    zip.write_all(b"stored").unwrap();
    zip.add_directory("img").unwrap();
    zip.start_file("img/猫.png", FileOptions::default()).unwrap();
    zip.write_all(&big()).unwrap();
    zip.start_stream("1.hd", 1, false).unwrap();
    zip.write_all(&big()).unwrap();
    zip.start_stream("2.hd", 1, true).unwrap();
    zip.write_all(b"large").unwrap();
    zip.start_file("empty", FileOptions::default()).unwrap();
    let bytes = zip.finish().unwrap();
    let expected = entries(&[
        ("a.txt", b"stored"),
        ("img/", b""),
        ("img/猫.png", &big()),
        ("1.hd", &big()),
        ("2.hd", b"large"),
        ("empty", b""),
    ]);
    assert_eq!(expected, read_all(&bytes).unwrap());
    assert_eq!(expected, streamed(&bytes).unwrap());
    let archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    assert!(archive.entries()[1].is_dir());
    assert_eq!(Some(2), archive.index_of("img/猫.png"));
    assert!(archive.entries()[2].compressed_size < 200_000);
    assert_eq!(800_000, archive.entries()[3].size);
}

#[test]
fn the_same_entries_make_the_same_zip() {
    let write = || {
        let mut zip = ZipWriter::new(Vec::new());
        zip.start_file("a", FileOptions::default()).unwrap();
        zip.write_all(b"text").unwrap();
        zip.finish().unwrap()
    };
    assert_eq!(write(), write());
}

#[test]
fn a_zip_after_something_else_or_with_a_comment_is_read() {
    let mut zip = ZipWriter::new(Vec::new());
    zip.start_file("a", FileOptions::default()).unwrap();
    zip.write_all(b"text").unwrap();
    let written = zip.finish().unwrap();
    let mut bytes = b"something before it".to_vec();
    bytes.extend(&written);
    assert_eq!(entries(&[("a", b"text")]), read_all(&bytes).unwrap());
    // A comment after the end of the central directory
    let mut bytes = written.clone();
    let at = bytes.len() - 2;
    bytes[at..].copy_from_slice(&7u16.to_le_bytes());
    bytes.extend(b"comment");
    assert_eq!(entries(&[("a", b"text")]), read_all(&bytes).unwrap());
}

#[test]
fn more_than_65535_entries_take_zip64s_end_of_central_directory() {
    let mut zip = ZipWriter::new(Vec::new());
    for i in 0..70_000 {
        zip.start_file(&i.to_string(), FileOptions::stored()).unwrap();
        zip.write_all(&[i as u8]).unwrap();
    }
    let bytes = zip.finish().unwrap();
    let mut archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    assert_eq!(70_000, archive.len());
    let mut data = Vec::new();
    archive.by_name("69999").unwrap().read_to_end(&mut data).unwrap();
    assert_eq!(vec![69_999u32 as u8], data);
}

#[test]
fn damaged_entries_and_other_files_are_errors() {
    assert!(ZipArchive::new(Cursor::new(b"not a zip at all")).is_err());
    assert!(ZipArchive::new(Cursor::new(Vec::new())).is_err());
    let mut zip = ZipWriter::new(Vec::new());
    zip.start_file("a", FileOptions::stored()).unwrap();
    zip.write_all(b"text").unwrap();
    let mut bytes = zip.finish().unwrap();
    // Its data changed: the CRC doesn't match
    let at = bytes.windows(4).position(|w| w == b"text").unwrap();
    bytes[at] = b'n';
    let mut archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut data = Vec::new();
    assert!(archive.by_index(0).unwrap().read_to_end(&mut data).is_err());
    assert_eq!(io::ErrorKind::NotFound, archive.by_name("b").err().unwrap().kind());
}

#[test]
fn names_not_in_utf8_are_code_page_437s() {
    assert_eq!("Ä.txt", entry_name(&[0x8E, b'.', b't', b'x', b't'], 0));
    assert_eq!("猫", entry_name("猫".as_bytes(), 0));
}

#[test]
fn another_handle_reads_the_same_entries() {
    let mut zip = ZipWriter::new(Vec::new());
    zip.start_file("a", FileOptions::default()).unwrap();
    zip.write_all(b"text").unwrap();
    let bytes = zip.finish().unwrap();
    let archive = ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
    let mut other = archive.with_input(Cursor::new(&bytes[..]));
    let mut text = String::new();
    other.by_name("a").unwrap().read_to_string(&mut text).unwrap();
    assert_eq!("text", text);
}
