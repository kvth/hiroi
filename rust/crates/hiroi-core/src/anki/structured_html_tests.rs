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
