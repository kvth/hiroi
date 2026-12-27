use super::*;

#[test]
fn a_sections_address_is_the_pages_with_its_headings_id() {
    assert_eq!(
        "https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9",
        page_address::section("https://ja.wikipedia.org/wiki/江戸時代", Some("沿革"))
    );
    // In place of the fragment the page had
    assert_eq!(
        "https://ja.wikipedia.org/wiki/%E6%B1%9F%E6%88%B8#%E7%A4%BE%E4%BC%9A",
        page_address::section("https://ja.wikipedia.org/wiki/%E6%B1%9F%E6%88%B8#%E6%B2%BF%E9%9D%A9", Some("社会"))
    );
    assert_eq!(
        "https://www.aozora.gr.jp/x.html#midashi10",
        page_address::section("https://www.aozora.gr.jp/x.html", Some("midashi10"))
    );
    // What a fragment can't have is encoded, what it can stays
    assert_eq!("a%20b%23c%25d-_.~:/?@", page_address::fragment("a b#c%d-_.~:/?@"));
    // Without a heading, the page; without a page, nothing
    assert_eq!("https://example.com/a#b", page_address::section("https://example.com/a#b", None));
    assert_eq!("", page_address::section("", Some("沿革")));
}

#[test]
fn the_link_a_word_is_in() {
    let markup = PageMarkup {
        links: vec![PageLink::new(5, 9, "https://a"), PageLink::new(10, 12, "https://b")],
        ..Default::default()
    };
    assert_eq!(Some("https://a"), markup.link_at(5, 9));
    // Partly in it, or a word without a length
    assert_eq!(Some("https://a"), markup.link_at(8, 10));
    assert_eq!(Some("https://b"), markup.link_at(10, 10));
    assert_eq!(None, markup.link_at(0, 5));
    assert_eq!(None, markup.link_at(9, 10));
}
