//! Port of the Kotlin core's `dictionary/DictionaryUpdates.kt`.
//!
//! Dictionary updates as Yomitan does them (dictionary-controller.js, checkForUpdate): a dictionary
//! whose index.json has `"isUpdatable": true` with an `indexUrl` and a `downloadUrl` can be
//! updated. Its index at `indexUrl` says the latest revision; if that's newer, the dictionary is
//! downloaded again from the latest index's `downloadUrl` (else its own) and replaces the old one.
//!
//! The network is the platform's [Http] (translation's, which the tests replace): Kotlin's `fetch`
//! (its own HttpURLConnection GET, following redirects across hosts, with "User-Agent: Hiroi") is
//! `fetch` over it. Kotlin's `download` (a GET streamed into a file, progress every 512 KB) is left
//! to the app: [Http] gives whole bodies, and a dictionary is hundreds of MB.

use std::io;
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;
use serde_json::Value as Json;

use crate::org_json;
use crate::translation::online_translation::Http;

/// Where a dictionary's updates come from, and its revision
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    pub index_url: String,
    pub download_url: String,
    pub revision: String,
}

impl Source {
    pub fn new(index_url: impl Into<String>, download_url: impl Into<String>, revision: impl Into<String>) -> Self {
        Source {
            index_url: index_url.into(),
            download_url: download_url.into(),
            revision: revision.into(),
        }
    }
}

/// A newer `revision` of a dictionary, at `download_url`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Update {
    pub revision: String,
    pub download_url: String,
}

impl Update {
    pub fn new(revision: impl Into<String>, download_url: impl Into<String>) -> Self {
        Update {
            revision: revision.into(),
            download_url: download_url.into(),
        }
    }
}

/// The text at `url` (a dictionary's index): a GET with Hiroi's User-Agent; an answer other than
/// 2xx is an error, as Kotlin's. Redirects, also to another host (GitHub's downloads), are the
/// [Http]'s to follow, as Kotlin's own connection does.
async fn fetch(http: &impl Http, url: &str) -> io::Result<String> {
    let response = http.request(url, &[("User-Agent", "Hiroi")], None).await?;
    if !(200..300).contains(&response.code) {
        return Err(io::Error::other(format!("HTTP {}: {url}", response.code)));
    }
    Ok(String::from_utf8_lossy(&response.body).into_owned())
}

/// The update source in a dictionary's stored index.json (its summary); None if it has none.
pub fn source(summary: Option<&str>) -> Option<Source> {
    let Ok(Json::Object(index)) = serde_json::from_str::<Json>(summary?) else { return None };
    let updatable = org_json::coerce_bool(index.get("isUpdatable"), false);
    if !updatable {
        return None;
    }
    let index_url = Some(org_json::text(index.get("indexUrl"))).filter(|u| u.starts_with("http"))?;
    let download_url = Some(org_json::text(index.get("downloadUrl"))).filter(|u| u.starts_with("http"))?;
    Some(Source {
        index_url,
        download_url,
        revision: org_json::text(index.get("revision")),
    })
}

fn not_an_index(url: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("Not a dictionary index: {url}"))
}

/// The update `source` offers, if its latest revision is newer; `http` gets the index.
pub async fn check(source: &Source, http: &impl Http) -> io::Result<Option<Update>> {
    let text = fetch(http, &source.index_url).await?;
    let Ok(Json::Object(index)) = serde_json::from_str::<Json>(&text) else { return Err(not_an_index(&source.index_url)) };
    if !index.contains_key("title") || !index.contains_key("revision") {
        return Err(not_an_index(&source.index_url));
    }
    let latest = org_json::text(index.get("revision"));
    if !newer(&source.revision, &latest) {
        return Ok(None);
    }
    let download_url = Some(org_json::text(index.get("downloadUrl"))).filter(|u| u.starts_with("http")).unwrap_or_else(|| source.download_url.clone());
    Ok(Some(Update {
        revision: latest,
        download_url,
    }))
}

/// What a check of several dictionaries found: the newer revisions, the ones up to date, and the ones it couldn't check
#[derive(Debug)]
pub struct Checked<T> {
    pub found: IndexMap<T, Update>,
    pub current: Vec<T>,
    pub failed: IndexMap<T, io::Error>,
}

/// Checks each of `sources` ([check]), one after the other; one failing doesn't stop the rest.
pub async fn check_all<T: std::hash::Hash + Eq>(sources: Vec<(T, Source)>, http: &impl Http) -> Checked<T> {
    let mut found = IndexMap::new();
    let mut current = Vec::new();
    let mut failed = IndexMap::new();
    for (dictionary, source) in sources {
        match check(&source, http).await {
            Ok(Some(update)) => {
                found.insert(dictionary, update);
            }
            Ok(None) => current.push(dictionary),
            Err(e) => {
                failed.insert(dictionary, e);
            }
        }
    }
    Checked { found, current, failed }
}

/// Java's `^(\d+\.)*\d+$` (its \d is ASCII digits only)
static NUMBERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]+\.)*[0-9]+$").unwrap());

/// A whole number of any length (Kotlin's BigInteger) compared with another
fn compare_numbers(a: &str, b: &str) -> std::cmp::Ordering {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// Kotlin's `String.compareTo` (by UTF-16 units)
fn less(a: &str, b: &str) -> bool {
    a.encode_utf16().cmp(b.encode_utf16()) == std::cmp::Ordering::Less
}

/// Whether `latest` is a newer revision than `current`, as Yomitan compares them
/// (compareRevisions): dot-separated numbers part by part, anything else as text.
pub fn newer(current: &str, latest: &str) -> bool {
    if !NUMBERS.is_match(current) || !NUMBERS.is_match(latest) {
        return less(current, latest);
    }
    let a: Vec<&str> = current.split('.').collect();
    let b: Vec<&str> = latest.split('.').collect();
    if a.len() != b.len() {
        return less(current, latest);
    }
    for (x, y) in a.iter().zip(&b) {
        let order = compare_numbers(x, y);
        if order != std::cmp::Ordering::Equal {
            return order == std::cmp::Ordering::Less;
        }
    }
    false
}

#[cfg(test)]
#[path = "dictionary_updates_tests.rs"]
mod tests;
