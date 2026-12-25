//! No Kotlin tests of its own (Java's ZipInputStream); these are mine.

use std::io::{Cursor, Write};

use flate2::Compression;
use flate2::write::DeflateEncoder;
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use super::*;

fn entries(zip: &[u8]) -> io::Result<Vec<(String, Vec<u8>)>> {
    let mut stream = ZipStream::new(io::BufReader::with_capacity(7, zip));
    let mut out = Vec::new();
    while let Some(name) = stream.next_entry()? {
        let mut data = Vec::new();
        stream.read_to_end(&mut data)?;
        out.push((name, data));
    }
    Ok(out)
}

fn big() -> Vec<u8> {
    (0..200_000u32).flat_map(|i| (i % 251).to_le_bytes()).collect()
}

#[test]
fn reads_entries_whose_sizes_follow_their_data_as_collections_are_written() {
    let mut zip = zip::ZipWriter::new_stream(Vec::new());
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    zip.start_file("hiroi-dictionaries.json", options).unwrap();
    zip.write_all(b"{}").unwrap();
    zip.start_file("1.hd", options).unwrap();
    zip.write_all(&big()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    assert_eq!(
        vec![("hiroi-dictionaries.json".to_string(), b"{}".to_vec()), ("1.hd".to_string(), big())],
        entries(&bytes).unwrap()
    );
}

#[test]
fn reads_entries_with_their_sizes_first_stored_or_deflated() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("a", SimpleFileOptions::default().compression_method(CompressionMethod::Stored))
        .unwrap();
    zip.write_all(b"stored").unwrap();
    zip.add_directory("d/", SimpleFileOptions::default()).unwrap();
    zip.start_file("b", SimpleFileOptions::default().compression_method(CompressionMethod::Deflated))
        .unwrap();
    zip.write_all(&big()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let read = entries(&bytes).unwrap();
    assert_eq!(vec!["a", "d/", "b"], read.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>());
    assert_eq!(b"stored".to_vec(), read[0].1);
    assert_eq!(big(), read[2].1);
}

/// An entry as Java's ZipOutputStream writes one: deflated, its CRC and sizes after it in a
/// descriptor without its signature
fn java_entry(name: &str, data: &[u8], signature: bool) -> Vec<u8> {
    let mut deflated = DeflateEncoder::new(Vec::new(), Compression::default());
    deflated.write_all(data).unwrap();
    let deflated = deflated.finish().unwrap();
    let mut crc = Crc::new();
    crc.update(data);
    let mut out = Vec::new();
    out.extend(LOCAL_HEADER.to_le_bytes());
    out.extend([20, 0, 8, 0, 8, 0, 0, 0, 0, 0]);
    out.extend([0u8; 12]);
    out.extend((name.len() as u16).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(name.as_bytes());
    out.extend(&deflated);
    if signature {
        out.extend(DESCRIPTOR.to_le_bytes());
    }
    out.extend(crc.sum().to_le_bytes());
    out.extend((deflated.len() as u32).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

#[test]
fn reads_what_javas_zip_output_stream_wrote() {
    let mut zip = java_entry("hiroi-dictionaries.json", b"{\"version\":2}", false);
    zip.extend(java_entry("1.hd", &big(), true));
    zip.extend(CENTRAL_HEADER.to_le_bytes());
    let read = entries(&zip).unwrap();
    assert_eq!(2, read.len());
    assert_eq!(b"{\"version\":2}".to_vec(), read[0].1);
    assert_eq!(big(), read[1].1);
}

#[test]
fn an_entry_not_read_to_its_end_is_read_past() {
    let mut zip = java_entry("a", &big(), false);
    zip.extend(java_entry("b", b"bee", false));
    let mut stream = ZipStream::new(io::BufReader::new(&zip[..]));
    assert_eq!(Some("a".to_string()), stream.next_entry().unwrap());
    let mut some = [0u8; 10];
    stream.read_exact(&mut some).unwrap();
    assert_eq!(Some("b".to_string()), stream.next_entry().unwrap());
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    assert_eq!("bee", text);
    // The zip ends there
    assert_eq!(None, stream.next_entry().unwrap());
}

#[test]
fn damaged_data_is_an_error() {
    let mut zip = java_entry("a", b"some text", false);
    // Its CRC
    let at = zip.len() - 12;
    zip[at] ^= 1;
    assert!(entries(&zip).is_err());
    assert!(entries(b"not a zip at all").is_err());
}
