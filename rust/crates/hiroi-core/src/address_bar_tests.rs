use super::*;

fn s(text: &str) -> Option<String> {
    Some(text.to_string())
}

fn links(urls: &[&str]) -> Vec<String> {
    urls.iter().map(|u| u.to_string()).collect()
}

#[test]
fn puts_back_the_scheme_browsers_leave_out() {
    assert_eq!(
        s("https://kvth.github.io/mokuro-reader/#/reader/x"),
        url("kvth.github.io/mokuro-reader/#/reader/x")
    );
    assert_eq!(s("https://example.com"), url(" example.com "));
    assert_eq!(s("https://localhost:5173/?page=3"), url("localhost:5173/?page=3"));
    assert_eq!(s("https://192.168.0.20:8080/a"), url("192.168.0.20:8080/a"));
    assert_eq!(s("https://ja.wikipedia.org/wiki/日本語"), url("ja.wikipedia.org/wiki/日本語"));
}

#[test]
fn keeps_addresses_that_have_their_scheme() {
    assert_eq!(s("http://example.com/a"), url("http://example.com/a"));
    assert_eq!(s("https://example.com/a"), url("https://example.com/a"));
    assert_eq!(s("file:///sdcard/a.html"), url("file:///sdcard/a.html"));
}

#[test]
fn takes_what_the_bar_leaves_out_from_the_pages_own_addresses() {
    // Chrome shows www.aozora.gr.jp as aozora.gr.jp; the page's links and images say which it is
    let page = links(&[
        "https://www.aozora.gr.jp/gaiji/1-87/1-87-40.png",
        "https://www.aozora.gr.jp/index.html",
        "https://example.com/aozora.gr.jp",
    ]);
    assert_eq!(
        s("https://www.aozora.gr.jp/cards/000148/files/789_14547.html"),
        url_with_links("aozora.gr.jp/cards/000148/files/789_14547.html", &page)
    );
    // A host as shown that the page has addresses on is that one, even if it has www. ones too
    assert_eq!(
        s("https://example.com/a"),
        url_with_links("example.com/a", &links(&["https://www.example.com/", "https://example.com/b"]))
    );
    // A page that isn't https: its own addresses are http
    assert_eq!(
        s("http://www.abehiroshi.la.coocan.jp/"),
        url_with_links("abehiroshi.la.coocan.jp/", &links(&["http://www.abehiroshi.la.coocan.jp/top.htm"]))
    );
    assert_eq!(
        s("https://example.com:8080/a"),
        url_with_links("example.com:8080/a", &links(&["https://EXAMPLE.com/"]))
    );
    // Without any, as shown, with https
    assert_eq!(
        s("https://aozora.gr.jp/x"),
        url_with_links("aozora.gr.jp/x", &links(&["https://cdn.example.com/a.png"]))
    );
    // A bar that says it all says it
    assert_eq!(s("http://aozora.gr.jp/x"), url_with_links("http://aozora.gr.jp/x", &page));
    assert_eq!(None, url_with_links("Search or type web address", &page));
}

#[test]
fn is_null_for_what_is_no_web_page() {
    assert_eq!(None, url(""));
    assert_eq!(None, url("Search or type web address"));
    assert_eq!(None, url("日本語"));
    assert_eq!(None, url("about:blank"));
    assert_eq!(None, url("chrome://settings"));
    assert_eq!(None, url("view-source:example.com"));
    assert_eq!(None, url("word"));
}
