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

// From dictionary_images_tests (hiroi-dictionary, which hasn't the structured content's HTML)
#[test]
fn shows_images_in_the_results() {
    use crate::anki::structured_html;
    use crate::dictionary::dictionary_images::DictionaryMedia;
    let media = |path: &str| (path == "img/cat.png").then(|| DictionaryMedia::new(path, "image/png", 320, 240, || Ok(vec![1, 2, 3])));
    let json = |s: &str| serde_json::from_str::<Value>(s).unwrap();
    let html = structured_html::item_with(
        &json(r#"{"type":"image","path":"img/cat.png","width":320,"height":240,"preferredWidth":160,"title":"Cat","description":"A cat"}"#),
        &media,
    );
    assert!(html.contains("width:160px"), "{html}");
    assert!(html.contains("src=\"data:image/png;base64,AQID\""), "{html}");
    assert!(html.contains("aspect-ratio:1.3333"), "{html}");
    assert!(html.contains("title=\"Cat\""), "{html}");
    assert!(html.contains("<div class=\"gloss-image-description\">A cat</div>"), "{html}");
    // em sizes, collapsed images, and missing ones
    let em = structured_html::item_with(
        &json(
            r#"{"type":"structured-content","content":{"tag":"img","path":"img/cat.png","width":320,"height":240,"preferredHeight":3,"sizeUnits":"em","collapsed":true}}"#,
        ),
        &media,
    );
    assert!(em.contains("width:4em"), "{em}");
    assert!(em.starts_with("<details class=\"gloss-image\"><summary>Image</summary>"), "{em}");
    let missing = structured_html::item_with(&json(r#"{"type":"image","path":"gone.png","alt":"猫"}"#), &media);
    assert!(missing.contains("[猫]"), "{missing}");
}
