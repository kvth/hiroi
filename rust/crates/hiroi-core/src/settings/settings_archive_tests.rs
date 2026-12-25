use std::io::Cursor;

use super::*;
use crate::dictionary::hiroi_collection::MANIFEST;

fn written(contents: &Contents) -> Vec<u8> {
    let mut out = Vec::new();
    write(&mut out, contents).unwrap();
    out
}

fn names(bytes: &[u8]) -> Vec<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().unwrap().to_string())
        .collect()
}

#[test]
fn the_settings_come_first_then_the_comments_and_lookups() {
    let bytes = written(&Contents {
        settings: r#"{"format":"hiroi-settings"}"#.into(),
        comments: Some(r#"{"猫\tねこ":"cat"}"#.into()),
        lookups: Some("1\tL\t猫\tねこ\n".into()),
    });
    assert_eq!(vec![SETTINGS, COMMENTS, LOOKUPS], names(&bytes));
    let read = read(Cursor::new(&bytes)).unwrap();
    assert_eq!(r#"{"format":"hiroi-settings"}"#, read.settings);
    assert_eq!(Some(r#"{"猫\tねこ":"cat"}"#.to_string()), read.comments);
    assert_eq!(Some("1\tL\t猫\tねこ\n".to_string()), read.lookups);
    assert_eq!("hiroi-settings-2026-01-31.zip", file_name("2026-01-31"));
}

#[test]
fn without_comments_or_lookups_theyre_null() {
    let read = read(Cursor::new(written(&Contents {
        settings: "{}".into(),
        comments: None,
        lookups: None,
    })))
    .unwrap();
    assert_eq!(None, read.comments);
    assert_eq!(None, read.lookups);
}

fn zip(names: &[&str]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in names {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"{}").unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn its_told_by_its_first_entry_and_other_files_are_refused() {
    let mut settings = Cursor::new(written(&Contents {
        settings: "{}".into(),
        comments: Some("{}".into()),
        lookups: Some(String::new()),
    }));
    assert!(is_settings(&mut settings).unwrap());
    // Still at the start
    assert_eq!(0, settings.position());
    assert_eq!(SETTINGS, names(settings.get_ref())[0]);
    assert!(!is_settings(&mut Cursor::new(zip(&[MANIFEST]))).unwrap());
    assert!(!is_settings(&mut Cursor::new(zip(&["index.json", SETTINGS]))).unwrap());
    assert!(matches!(read(Cursor::new(zip(&["index.json", SETTINGS]))), Err(Error::NotSettings)));
    assert!(matches!(
        read(Cursor::new(br#"{"format":"hiroi-settings"}"#.to_vec())),
        Err(Error::NotSettings)
    ));
}
