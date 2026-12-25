//! Port of the Kotlin core's `PageMarkup.kt`.

use crate::ruby::Ruby;

/// Characters `start` to `end` (exclusive) of a text that a web page made a link to `url`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PageLink {
    pub start: usize,
    pub end: usize,
    pub url: String,
}

impl PageLink {
    pub fn new(start: usize, end: usize, url: impl Into<String>) -> Self {
        PageLink {
            start,
            end,
            url: url.into(),
        }
    }
}

/// What a web page said about a text, besides the text: the furigana it wrote over it (`rubies`)
/// and its links (`links`), both over the text as looked up, and the HTML id of the heading the
/// text is under (`anchor`), for a link to its section.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageMarkup {
    pub rubies: Vec<Ruby>,
    pub links: Vec<PageLink>,
    pub anchor: Option<String>,
}

impl PageMarkup {
    /// The address of the link the characters `start` to `end` are in (the first, if they're in several); None if they're in none
    pub fn link_at(&self, start: usize, end: usize) -> Option<&str> {
        self.links
            .iter()
            .find(|l| l.start < end.max(start + 1) && l.end > start)
            .map(|l| l.url.as_str())
    }
}

pub mod page_address {
    /// What a fragment may have besides letters and digits (RFC 3986's unreserved, sub-delims, ":", "@", "/" and "?")
    const FRAGMENT_PUNCTUATION: &str = "-._~!$&'()*+,;=:@/?";

    /// `page_url` pointing at the element whose HTML id is `anchor` (a section's heading), in place of
    /// the fragment it had: https://ja.wikipedia.org/wiki/江戸時代#沿革. `page_url` as it is without
    /// an anchor; empty without a page.
    pub fn section(page_url: &str, anchor: Option<&str>) -> String {
        match anchor {
            Some(anchor) if !page_url.is_empty() && !anchor.is_empty() => {
                let page = page_url.split('#').next().unwrap_or("");
                format!("{page}#{}", fragment(anchor))
            }
            _ => page_url.to_string(),
        }
    }

    /// `id` as a URL's fragment: what a fragment can't have percent-encoded, as UTF-8 (沿革 as
    /// %E6%B2%BF%E9%9D%A9, a space as %20), as browsers do in the address they share.
    pub(crate) fn fragment(id: &str) -> String {
        let mut out = String::new();
        for byte in id.bytes() {
            let c = byte as char;
            if c.is_ascii_alphanumeric() || FRAGMENT_PUNCTUATION.contains(c) {
                out.push(c);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "page_markup_tests.rs"]
mod tests;
