use super::*;

#[test]
fn links_to_other_words_keep_the_word() {
    let link: Value = serde_json::from_str(
        r#"{"type":"structured-content","content":{"tag":"a","href":"?query=%E9%A3%9F%E3%81%86&wildcards=off","content":"食う"}}"#,
    )
    .unwrap();
    assert_eq!("<span class=\"link\" data-query=\"食う\">食う</span>", item(&link));
    // Plain text in the query too, and links elsewhere stay plain
    assert_eq!(Some("食べる".to_string()), link_query("?query=食べる&wildcards=off"));
    assert_eq!(None, link_query("https://example.com/"));
    assert_eq!(None, link_query("?wildcards=off"));
}

#[test]
fn links_out_stay_links() {
    let link: Value = serde_json::from_str(
        r#"{"type":"structured-content","content":{"tag":"a","href":"https://ja.wikipedia.org/wiki/%E6%9D%B1%E4%BA%AC?a=1&b=\"2\"","content":"Wikipedia"}}"#,
    )
    .unwrap();
    assert_eq!(
        "<a class=\"link external\" href=\"https://ja.wikipedia.org/wiki/%E6%9D%B1%E4%BA%AC?a=1&amp;b=&quot;2&quot;\">Wikipedia</a>",
        item(&link)
    );
    // With the node's own data, and http too
    let link: Value = serde_json::from_str(
        r#"{"type":"structured-content","content":{"tag":"a","href":" http://example.com/x ","data":{"content":"wiki"},"content":["東京"]}}"#,
    )
    .unwrap();
    assert_eq!(
        "<a data-sc-content=\"wiki\" class=\"link external\" href=\"http://example.com/x\">東京</a>",
        item(&link)
    );
}

#[test]
fn only_web_pages_are_links_out() {
    assert!(is_web_link("https://en.wikipedia.org/wiki/Tokyo"));
    assert!(is_web_link("HTTP://example.com"));
    for href in ["javascript:alert(1)", "file:///etc/passwd", "intent://x#Intent;end", "mailto:a@b.c", "https:", "https://", "https:x", "?query=x", "", "https://a\nb"] {
        assert!(!is_web_link(href), "{href}");
    }
    // Anything else stays text, as it was
    let link: Value =
        serde_json::from_str(r#"{"type":"structured-content","content":{"tag":"a","href":"javascript:alert(1)","content":"x"}}"#).unwrap();
    assert_eq!("<span>x</span>", item(&link));
}
