//! Port of the Kotlin core's `audio/LocalAudio.kt`.
//!
//! Word audio from the database of the "Local Audio Server for Yomitan" Anki add-on
//! (local-audio-yomichan), as its Android version (android.db) has it: the entries table
//! (expression, reading, source, speaker, display, file) and the android table with each file's
//! bytes. Its recordings are found as the add-on's server finds them, without a server.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::japanese::japanese;

/// A recording in the local audio database: its `source` (nhk16, jpod, forvo…), `speaker`, what
/// the add-on shows with it (`display`: a Forvo speaker, an NHK accent…), its `file` in the
/// database and the `reading` it's for (None: any).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LocalRecording {
    pub source: String,
    pub speaker: Option<String>,
    pub display: Option<String>,
    pub file: String,
    pub reading: Option<String>,
}

impl LocalRecording {
    pub fn new(source: &str, speaker: Option<&str>, display: Option<&str>, file: &str, reading: Option<&str>) -> Self {
        LocalRecording {
            source: source.into(),
            speaker: speaker.map(str::to_string),
            display: display.map(str::to_string),
            file: file.into(),
            reading: reading.map(str::to_string),
        }
    }
}

/// The local audio database's contents (Android's SQLite reads it on the phone, a fake in tests).
/// It's a local file, so its reads are plain calls; one that fails gives nothing (where Kotlin's
/// callers catch what it throws).
pub trait LocalAudioStore: Send + Sync {
    /// The recordings of `term`, for one of `readings` or for any
    fn recordings(&self, term: &str, readings: &[String]) -> Vec<LocalRecording>;

    /// A recording's bytes, None if the database lacks them
    fn data(&self, source: &str, file: &str) -> Option<Vec<u8>>;

    /// How many recordings each source has
    fn counts(&self) -> IndexMap<String, usize>;
}

/// How an AudioInfo's URL says it's a recording in the database: local-audio:source/file
pub const SCHEME: &str = "local-audio:";

/// The add-on's sources in its default order
pub const DEFAULT_ORDER: [&str; 6] = ["nhk16", "shinmeikai8", "forvo", "jpod", "jpod_alternate", "ozk5"];

/// The default order as owned strings
pub fn default_order() -> Vec<String> {
    DEFAULT_ORDER.iter().map(|s| s.to_string()).collect()
}

/// How the add-on names each source's recordings (default_config.json); %s is a recording's display
fn names(source: &str) -> Option<&'static str> {
    Some(match source {
        "nhk16" => "NHK16 %s",
        "shinmeikai8" => "SMK8 %s",
        "forvo" => "Forvo (%s)",
        "jpod" => "JPod101",
        "jpod_alternate" => "JPod101 Alt",
        "ozk5" => "OZK5 %s",
        _ => return None,
    })
}

static DISPLAY_PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\n\x0B\x0C\r]*\(?%s\)?").unwrap());

/// A source's name without a recording's details: NHK16, Forvo
pub fn source_name(source: &str) -> String {
    DISPLAY_PLACEHOLDER.replace_all(names(source).unwrap_or(source), "").into_owned()
}

/// A recording's name, as the add-on shows it: "NHK16 …", "Forvo (akitomo)"
pub fn name(recording: &LocalRecording) -> String {
    let format = names(&recording.source).map_or_else(|| format!("{} %s", recording.source), str::to_string);
    match recording.display.as_deref().filter(|d| !crate::screen_text::is_blank(d)) {
        Some(display) => format.replace("%s", display),
        None => source_name(&recording.source),
    }
}

/// `recordings` in `order` of their sources (others after, by name), each source's by its order in the database
pub fn sorted(recordings: Vec<LocalRecording>, order: &[String]) -> Vec<LocalRecording> {
    let mut indexed: Vec<(usize, LocalRecording)> = recordings.into_iter().enumerate().collect();
    let place = |r: &LocalRecording| order.iter().position(|s| *s == r.source).unwrap_or(order.len());
    indexed.sort_by(|(i, a), (j, b)| place(a).cmp(&place(b)).then_with(|| a.source.cmp(&b.source)).then(i.cmp(j)));
    indexed.into_iter().map(|(_, r)| r).collect()
}

/// The readings to look a word up by: as given, and in the other kana (the database has some in katakana)
pub fn readings(reading: &str) -> Vec<String> {
    if reading.is_empty() {
        return Vec::new();
    }
    let mut list: Vec<String> = Vec::new();
    for r in [reading.to_string(), japanese::to_katakana(reading), japanese::to_hiragana(reading)] {
        if !list.contains(&r) {
            list.push(r);
        }
    }
    list
}

pub fn url(recording: &LocalRecording) -> String {
    format!("{SCHEME}{}/{}", recording.source, recording.file)
}

/// The source and file of a recording's `url`, None if it isn't one
pub fn parse(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix(SCHEME)?;
    let slash = rest.find('/').filter(|&i| i > 0)?;
    Some((rest[..slash].to_string(), rest[slash + 1..].to_string()))
}

#[cfg(test)]
#[path = "local_audio_tests.rs"]
mod tests;
