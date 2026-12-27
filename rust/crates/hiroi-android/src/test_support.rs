//! What the tests share: a folder of their own and dictionaries in it

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hiroi_core::dictionary::dictionary_db::DictionaryDb;
use hiroi_core::dictionary::zip_archive::{FileOptions, ZipWriter};

/// A folder of its own for a test, removed after it
pub(crate) struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "hiroi-android-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    /// A DictionaryDb over the dictionaries in it, as the app's (profile `profile`)
    pub fn db_of(&self, profile: i32) -> DictionaryDb {
        DictionaryDb::new(
            self.0.join("dictionaries"),
            self.0.join("dictionaries.json"),
            move || profile,
            |_| None,
        )
    }

    /// A dictionary zip in it: `title` with `terms` (word and its one definition)
    pub fn zip(&self, title: &str, terms: &[(&str, &str)]) -> PathBuf {
        let bank: Vec<String> = terms
            .iter()
            .map(|(e, d)| format!("[\"{e}\",\"\",\"\",\"\",0,[\"{d}\"],0,\"\"]"))
            .collect();
        let path = self.0.join(format!("{title}.zip"));
        let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, text) in [
            ("index.json", format!(r#"{{"title":"{title}","revision":"1","format":3}}"#)),
            ("term_bank_1.json", format!("[{}]", bank.join(","))),
        ] {
            zip.start_file(name, FileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The example dictionary imported into `temp`
pub(crate) fn example_db(temp: &TempDir) -> Arc<DictionaryDb> {
    let db = temp.db_of(0);
    let zip = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/example-dictionary.zip");
    db.import(&zip, &mut |_| {}).unwrap();
    Arc::new(db)
}
