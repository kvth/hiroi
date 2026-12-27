//! Port of the Kotlin core's `Changelog.kt`.
//!
//! CHANGELOG.md, which the app shows under What's new. Each `## X.Y.Z` heading starts a version,
//! newest first; what comes before the first one (the title and how versions are numbered) is for
//! whoever reads the file, not the app. app/build.gradle.kts takes Hiroi's version from the first
//! heading in the same way.
//!
//! A version's text is a little Markdown: `### ` headings, paragraphs, `- ` items (with indented
//! lines going on with them), `**bold**`, `*italic*`, `` `code` `` and `[links](https://…)`.

use std::cmp::Ordering;
use std::fmt;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::translation::screen_translation::kotlin_lines;

/// A version number, major.minor.patch
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: i32,
    pub minor: i32,
    pub patch: i32,
}

impl Version {
    pub fn new(major: i32, minor: i32, patch: i32) -> Self {
        Version { major, minor, patch }
    }

    /// Android's version code, which has to grow from one version to the next: 1.2.3 is 1002003
    pub fn code(&self) -> i32 {
        self.major
            .wrapping_mul(1_000_000)
            .wrapping_add(self.minor.wrapping_mul(1_000))
            .wrapping_add(self.patch)
    }

    /// `text` as a version, None if it isn't one or doesn't fit a version code
    pub fn parse(text: &str) -> Option<Version> {
        static PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]+)\.([0-9]+)\.([0-9]+)$").unwrap());
        let m = PATTERN.captures(text.trim())?;
        let version = Version::new(m[1].parse().ok()?, m[2].parse().ok()?, m[3].parse().ok()?);
        (version.major <= 2_000 && version.minor < 1_000 && version.patch < 1_000).then_some(version)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.code().cmp(&other.code())
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A `version` and its Markdown `text`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub text: String,
}

/// A changelog that can't be read: a `## ` heading that isn't a version, or versions out of order
/// (Kotlin's IllegalArgumentException)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changelog {
    pub versions: Vec<Release>,
}

impl Changelog {
    pub fn new(versions: Vec<Release>) -> Self {
        Changelog { versions }
    }

    /// The versions after `seen`, up to and including `current`: what's new since the version used before
    pub fn since(&self, seen: Version, current: Version) -> Vec<&Release> {
        self.versions.iter().filter(|r| r.version > seen && r.version <= current).collect()
    }

    /// The versions in `markdown`. A `## ` heading that isn't a version, or versions out of
    /// order, fail: the build checks the same, so the app never sees that.
    pub fn parse(markdown: &str) -> Result<Changelog, Error> {
        let mut versions: Vec<Release> = Vec::new();
        let mut version: Option<Version> = None;
        let mut text = String::new();
        let end = |versions: &mut Vec<Release>, version: Option<Version>, text: &mut String| {
            if let Some(v) = version {
                versions.push(Release {
                    version: v,
                    text: text.trim_matches('\n').to_string(),
                });
            }
            text.clear();
        };
        for line in kotlin_lines(markdown) {
            if let Some(heading) = line.strip_prefix("## ") {
                end(&mut versions, version, &mut text);
                let v = Version::parse(heading).ok_or_else(|| Error(format!("Not a version: {line}")))?;
                if let Some(last) = versions.last()
                    && v >= last.version
                {
                    return Err(Error(format!("Versions not newest first at {line}")));
                }
                version = Some(v);
            } else if version.is_some() {
                text.push_str(line);
                text.push('\n');
            }
        }
        end(&mut versions, version, &mut text);
        Ok(Changelog { versions })
    }
}

/// `releases` as HTML for Android's Html.fromHtml: each version's number as a heading, then its text
pub fn html(releases: &[Release]) -> String {
    releases
        .iter()
        .map(|r| format!("<h2>{}</h2>{}", r.version, text_html(&r.text)))
        .collect()
}

/// A version's Markdown text as HTML
pub fn text_html(markdown: &str) -> String {
    let mut html = String::new();
    let mut list = false;
    let mut block = String::new();
    let mut item = false;
    fn end_block(html: &mut String, block: &mut String, item: bool) {
        if block.is_empty() {
            return;
        }
        let inline = inline_html(block);
        if item {
            html.push_str(&format!("<li>{inline}</li>"));
        } else {
            html.push_str(&format!("<p>{inline}</p>"));
        }
        block.clear();
    }
    fn end_list(html: &mut String, list: &mut bool) {
        if *list {
            html.push_str("</ul>");
        }
        *list = false;
    }
    for line in kotlin_lines(markdown) {
        if line.trim().is_empty() {
            end_block(&mut html, &mut block, item);
            end_list(&mut html, &mut list);
        } else if let Some(heading) = line.strip_prefix("### ") {
            end_block(&mut html, &mut block, item);
            end_list(&mut html, &mut list);
            html.push_str("<h3>");
            html.push_str(&inline_html(heading.trim()));
            html.push_str("</h3>");
        } else if let Some(rest) = line.strip_prefix("- ") {
            end_block(&mut html, &mut block, item);
            if !list {
                html.push_str("<ul>");
            }
            list = true;
            item = true;
            block.push_str(rest.trim());
        } else {
            // An indented line goes on with the item above; any other starts a paragraph
            if block.is_empty() || (item && !line.starts_with(' ')) {
                end_block(&mut html, &mut block, item);
                end_list(&mut html, &mut list);
                item = false;
            }
            if !block.is_empty() {
                block.push(' ');
            }
            block.push_str(line.trim());
        }
    }
    end_block(&mut html, &mut block, item);
    end_list(&mut html, &mut list);
    html
}

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)]\(([^)\s]+)\)").unwrap());
// Java's `.`: any character but a line terminator
static BOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\*([^\n\r\x{85}\x{2028}\x{2029}]+?)\*\*").unwrap());
static ITALIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*([^\n\r\x{85}\x{2028}\x{2029}]+?)\*").unwrap());

/// Markdown's inline marks in `text` as HTML; code spans are kept as they are
fn inline_html(text: &str) -> String {
    text.split('`')
        .enumerate()
        .map(|(i, part)| {
            let escaped = escape(part);
            if i % 2 == 1 {
                format!("<tt>{escaped}</tt>")
            } else {
                let linked = LINK.replace_all(&escaped, |c: &Captures| format!("<a href=\"{}\">{}</a>", &c[2], &c[1]));
                let bold = BOLD.replace_all(&linked, "<b>${1}</b>");
                ITALIC.replace_all(&bold, "<i>${1}</i>").into_owned()
            }
        })
        .collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
#[path = "changelog_tests.rs"]
mod tests;
