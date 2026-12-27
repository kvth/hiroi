//! Port of the Kotlin core's `settings/SettingsArchive.kt`.
//!
//! The settings export: a zip of [SETTINGS] first (the settings, SettingsBackup), then
//! [COMMENTS], the comments written on words (WordComments.json), and [LOOKUPS], the lookups and
//! cards added (LookupHistory.text), which all profiles share. Its first entry says what it is.

use std::collections::HashMap;
use std::io::{self, Cursor, Read, Seek, Write};

use crate::dictionary::zip_archive::{FileOptions, ZipArchive, ZipWriter};
use crate::share::zip_start;

pub const SETTINGS: &str = "hiroi-settings.json";
pub const COMMENTS: &str = "comments.json";
pub const LOOKUPS: &str = "lookups.tsv";

const NOT_SETTINGS: &str = "Not a Hiroi settings file";

/// The files' texts; a file read without comments or lookups has None for them
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    pub settings: String,
    pub comments: Option<String>,
    pub lookups: Option<String>,
}

/// Not a settings export (Kotlin's IllegalArgumentException), or the export couldn't be read
#[derive(Debug)]
pub enum Error {
    NotSettings,
    Io(io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotSettings => f.write_str(NOT_SETTINGS),
            Error::Io(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::NotSettings => None,
            Error::Io(e) => std::error::Error::source(e),
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// The name an export made on `date` (as 2026-01-31) is offered under
pub fn file_name(date: &str) -> String {
    format!("hiroi-settings-{date}.zip")
}

/// Writes the export to `out`, which needn't seek
pub fn write(out: impl Write, contents: &Contents) -> io::Result<()> {
    let mut zip = ZipWriter::new(out);
    let entries = [
        (SETTINGS, Some(&contents.settings)),
        (COMMENTS, contents.comments.as_ref()),
        (LOOKUPS, contents.lookups.as_ref()),
    ];
    for (name, text) in entries {
        let Some(text) = text else { continue };
        zip.start_file(name, FileOptions::default())?;
        zip.write_all(text.as_bytes())?;
    }
    zip.finish()?;
    Ok(())
}

/// Reads a settings export; [Error::NotSettings] for anything else.
pub fn read(mut input: impl Read) -> Result<Contents, Error> {
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    let mut texts: HashMap<String, String> = HashMap::new();
    // Not a zip: no entries, as Java's ZipInputStream finds none
    if let Ok(mut archive) = ZipArchive::new(Cursor::new(bytes)) {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.entry().name.clone();
            if i == 0 && name != SETTINGS {
                return Err(Error::NotSettings);
            }
            if [SETTINGS, COMMENTS, LOOKUPS].contains(&name.as_str()) {
                let mut data = Vec::new();
                entry.read_to_end(&mut data)?;
                texts.insert(name, String::from_utf8_lossy(&data).into_owned());
            }
        }
    }
    Ok(Contents {
        settings: texts.remove(SETTINGS).ok_or(Error::NotSettings)?,
        comments: texts.remove(COMMENTS),
        lookups: texts.remove(LOOKUPS),
    })
}

/// Whether the zip `input` gives is a settings export; `input` is put back where it was
pub fn is_settings(input: &mut (impl Read + Seek)) -> io::Result<bool> {
    Ok(zip_start::first_entry(input)?.as_deref() == Some(SETTINGS))
}

#[cfg(test)]
#[path = "settings_archive_tests.rs"]
mod tests;
