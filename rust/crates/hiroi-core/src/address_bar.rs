//! Port of the Kotlin core's `AddressBar.kt`.
//!
//! A browser's address bar, read off the screen for a card's {url} when the browser didn't tell
//! the assistant its page's address itself.

use std::sync::LazyLock;

use regex::Regex;

/// The address bar's view ID in the browsers' layouts, without the package (forks keep their
/// browser's): Chrome and Chromium browsers (Brave, Edge, Kiwi, Vivaldi, …), Firefox and its
/// forks, Samsung Internet, Opera, DuckDuckGo.
pub const VIEW_IDS: [&str; 5] = [
    "url_bar",
    "mozac_browser_toolbar_url_view",
    "location_bar_edit_text",
    "url_field",
    "omnibarTextInput",
];

static WEB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(https?|file)://").unwrap());
static HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(localhost|[\p{L}\p{N}-]+(\.[\p{L}\p{N}-]+)+)(:[0-9]+)?([/?#].*)?$").unwrap());
/// A web address's scheme and host
static SITE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(https?)://([^/?#:@]+)").unwrap());

/// The address in an address bar's `text`, with the https:// that browsers leave out put back;
/// None for anything else there (search words, "Search or type web address").
pub fn url(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.chars().any(char::is_whitespace) {
        return None;
    }
    if WEB.is_match(t) {
        return Some(t.to_string());
    }
    // Not a page from the web (about:blank, chrome://…, view-source:…) or not an address at all
    HOST.is_match(t).then(|| format!("https://{t}"))
}

/// Kotlin's `url(text, links)`: the address in an address bar's `text`, with what browsers leave
/// out put back as the addresses on the page itself (`links`: its links', its images') say:
/// Chrome shows neither the scheme nor a host's www. (aozora.gr.jp for www.aozora.gr.jp), so
/// where the bar doesn't say, addresses on the host as shown, or on it with www. in front, tell
/// which it is and whether it's http or https (that of most of them; https if as many have
/// each). Without any, https and the host as shown ([url]).
pub fn url_with_links(text: &str, links: &[String]) -> Option<String> {
    let shown = url(text)?;
    let t = text.trim();
    if WEB.is_match(t) {
        return Some(shown);
    }
    let host_end = t.find(['/', '?', '#']).unwrap_or(t.len());
    let host_and_port = &t[..host_end];
    let host = host_and_port.split(':').next().unwrap_or("").to_lowercase();
    let sites: Vec<(String, String)> = links
        .iter()
        .filter_map(|link| SITE.captures(link).map(|c| (c[1].to_lowercase(), c[2].to_lowercase())))
        .collect();
    let www_host = format!("www.{host}");
    let same: Vec<&(String, String)> = sites.iter().filter(|s| s.1 == host).collect();
    let www: Vec<&(String, String)> = sites.iter().filter(|s| s.1 == www_host).collect();
    let (found, real_host) = if !same.is_empty() {
        (same, host_and_port.to_string())
    } else if !www.is_empty() {
        (www, format!("www.{host_and_port}"))
    } else {
        return Some(shown);
    };
    let scheme = if found.iter().filter(|s| s.0 == "http").count() * 2 > found.len() {
        "http"
    } else {
        "https"
    };
    Some(format!("{scheme}://{real_host}{}", &t[host_end..]))
}

#[cfg(test)]
#[path = "address_bar_tests.rs"]
mod tests;
