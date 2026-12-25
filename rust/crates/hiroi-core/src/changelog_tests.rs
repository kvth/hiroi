use super::*;

const MARKDOWN: &str = "# Changelog

How versions are numbered, for whoever reads the file.

## 1.2.0

### Added
- A new thing, with **bold** and *italic*
  on two lines.
- `{marker}` & <b>

## 1.1.3

Only a fix: see [the README](https://example.org/a?b=1&c=2).

## 1.0.0

- First";

#[test]
fn versions_newest_first_without_what_comes_before() {
    let changelog = Changelog::parse(MARKDOWN).unwrap();
    assert_eq!(
        vec![Version::new(1, 2, 0), Version::new(1, 1, 3), Version::new(1, 0, 0)],
        changelog.versions.iter().map(|r| r.version).collect::<Vec<_>>()
    );
    assert_eq!("- First", changelog.versions.last().unwrap().text);
}

#[test]
fn version_codes_grow() {
    assert_eq!(1_002_003, Version::new(1, 2, 3).code());
    assert!(Version::new(1, 10, 0) > Version::new(1, 9, 99));
    assert!(Version::new(2, 0, 0) > Version::new(1, 999, 999));
    assert_eq!(None, Version::parse("1.1000.0"));
    assert_eq!(None, Version::parse("1.0"));
    assert_eq!(None, Version::parse("Unreleased"));
}

#[test]
fn wrong_headings_fail() {
    assert!(Changelog::parse("## Unreleased\n\n## 1.0.0\n").is_err());
    assert!(Changelog::parse("## 1.0.0\n\n## 1.1.0\n").is_err());
}

#[test]
fn since_the_version_used_before() {
    let changelog = Changelog::parse(MARKDOWN).unwrap();
    let versions = |releases: Vec<&Release>| releases.iter().map(|r| r.version).collect::<Vec<_>>();
    assert_eq!(
        vec![Version::new(1, 2, 0), Version::new(1, 1, 3)],
        versions(changelog.since(Version::new(1, 0, 0), Version::new(1, 2, 0)))
    );
    // A build of an older version than the changelog's newest shows nothing past its own
    assert_eq!(
        vec![Version::new(1, 1, 3)],
        versions(changelog.since(Version::new(1, 0, 0), Version::new(1, 1, 3)))
    );
    assert!(changelog.since(Version::new(1, 2, 0), Version::new(1, 2, 0)).is_empty());
}

#[test]
fn html() {
    let versions = Changelog::parse(MARKDOWN).unwrap().versions;
    assert_eq!(
        "<h3>Added</h3><ul><li>A new thing, with <b>bold</b> and <i>italic</i> on two lines.</li><li><tt>{marker}</tt> &amp; &lt;b&gt;</li></ul>",
        text_html(&versions[0].text)
    );
    assert_eq!(
        "<h2>1.1.3</h2><p>Only a fix: see <a href=\"https://example.org/a?b=1&amp;c=2\">the README</a>.</p>",
        super::html(&versions[1..2])
    );
    assert_eq!("<ul><li>a</li></ul><p>b c</p>", text_html("- a\nb\nc"));
}

/// The repository's CHANGELOG.md, which the build takes the version from and the app shows
#[test]
fn the_repositorys_changelog() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../CHANGELOG.md")).unwrap();
    let changelog = Changelog::parse(&text).unwrap();
    assert!(!changelog.versions.is_empty());
    assert!(changelog.versions.iter().all(|r| !r.text.trim().is_empty()));
}
