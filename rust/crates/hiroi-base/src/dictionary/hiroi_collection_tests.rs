use std::io::{Cursor, Write};

use super::*;
use crate::dictionary::zip_archive::{FileOptions, ZipArchive, ZipWriter};

#[test]
fn lists_the_dictionaries_in_their_order_with_their_switches() {
    let items = vec![Item::new("Jitendex", path(1), true), Item::new("JPDB", path(2), false)];
    assert_eq!(items, super::items(&manifest(&items)).unwrap());
    assert_eq!("dictionaries/2.hd", items[1].path);
}

#[test]
fn refuses_other_files_and_newer_collections() {
    assert!(matches!(items(r#"{"formatName":"dexie"}"#), Err(CollectionError::Invalid(_))));
    assert!(matches!(
        items(&format!(r#"{{"hiroiDictionaries":{}}}"#, VERSION + 1)),
        Err(CollectionError::Invalid(_))
    ));
    // Collections of SQLite files, before Hiroi's own format
    assert!(matches!(items(r#"{"hiroiDictionaries":1}"#), Err(CollectionError::Invalid(_))));
}

fn zip(names: &[&str]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Vec::new());
    for name in names {
        zip.start_file(name, FileOptions::default()).unwrap();
        zip.write_all(b"{}").unwrap();
    }
    zip.finish().unwrap()
}

#[test]
fn a_collection_is_told_by_its_first_entry_and_read_from_the_start() {
    let mut input = Cursor::new(zip(&[MANIFEST, &path(1)]));
    assert!(is_collection(&mut input).unwrap());
    // Still at the start: the manifest is the first entry read
    assert_eq!(0, input.position());
    let archive = ZipArchive::new(input).unwrap();
    assert_eq!(MANIFEST, archive.entries()[0].name);
    assert!(!is_collection(&mut Cursor::new(zip(&["index.json", "term_bank_1.json"]))).unwrap());
    assert!(!is_collection(&mut Cursor::new(zip(&[&path(1), MANIFEST]))).unwrap());
    assert!(!is_collection(&mut Cursor::new(b"not a zip at all, but long enough to have a header".to_vec())).unwrap());
    assert!(!is_collection(&mut Cursor::new(Vec::new())).unwrap());
}
