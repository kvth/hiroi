use serde_json::{Value, json};

use super::*;

fn sizes(path: &str) -> Option<(i32, i32)> {
    match path {
        "img/cat.png" => Some((320, 240)),
        "stroke.svg" => Some((109, 109)),
        _ => None,
    }
}

#[test]
fn knows_yomitans_image_types() {
    assert_eq!(Some("image/png"), media_type("a/b.PNG"));
    assert_eq!(Some("image/jpeg"), media_type("x.jfif"));
    assert_eq!(Some("image/svg+xml"), media_type("x.svg"));
    assert_eq!(None, media_type("term_bank_1.json"));
}

#[test]
fn reads_svg_sizes() {
    assert_eq!(
        Some((109, 109)),
        svg_size(r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="109" height="109.5">"#)
    );
    assert_eq!(Some((200, 100)), svg_size(r#"<svg viewBox="0 0 200 100">"#));
    assert_eq!(None, svg_size("<svg>"));
}

#[test]
fn stores_images_as_yomitan_does() {
    // A glossary image and one inside structured content, each with the size the dictionary wants
    let glossary = r#"["a cat",{"type":"image","path":"img/cat.png","width":10,"title":"Cat","pixelated":true,"other":1},
        {"type":"structured-content","content":[{"tag":"div","content":{"tag":"img","path":"stroke.svg","height":2,"sizeUnits":"em","verticalAlign":"middle"}}]},
        {"type":"image","path":"missing.png"}]"#;
    let prepared: Value = serde_json::from_str(&prepare(glossary, sizes)).unwrap();
    assert_eq!(
        json!({"type": "image", "path": "img/cat.png", "width": 320, "height": 240, "preferredWidth": 10, "title": "Cat", "pixelated": true}),
        prepared[1]
    );
    let img = &prepared[2]["content"][0]["content"];
    assert_eq!(
        json!({"tag": "img", "path": "stroke.svg", "width": 109, "height": 109, "preferredHeight": 2, "sizeUnits": "em", "verticalAlign": "middle"}),
        *img
    );
    // Images the dictionary doesn't have stay as they are
    assert_eq!(json!({"type": "image", "path": "missing.png"}), prepared[3]);
    // Glossaries without images are returned as they were
    let plain = r#"["to eat"]"#;
    assert!(matches!(prepare(plain, sizes), Cow::Borrowed(p) if std::ptr::eq(p, plain)));
}
