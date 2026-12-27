use super::*;

fn preset(name: &str) -> &'static ShareTarget {
    PRESETS.iter().find(|t| t.name == name).unwrap()
}

#[test]
fn links_have_the_text_encoded() {
    let deepl = preset("DeepL");
    assert_eq!(
        "https://www.deepl.com/translator#ja/de/%E7%8C%AB%E3%81%A8%2F%20%E7%8A%AC",
        deepl.link("猫と/ 犬", "de", "Deutsch")
    );
    let google = preset("Google Translate");
    assert_eq!(
        "https://translate.google.com/?sl=ja&tl=en&text=%E7%8C%AB&op=translate",
        google.link("猫", "en", "English")
    );
}

#[test]
fn prompts_go_around_the_text() {
    let chat_gpt = preset("ChatGPT");
    let message = chat_gpt.message("猫が好き", "English");
    assert_eq!(
        "Explain this Japanese text in English: its meaning, vocabulary and grammar.\n\n猫が好き",
        message
    );
    assert_eq!(
        format!("https://chatgpt.com/?q={}", encode(&message)),
        chat_gpt.link("猫が好き", "en", "English")
    );
    // An empty template sends the text as it is
    assert_eq!(
        "猫",
        ShareTarget::new("app", "Notes")
            .with_url("a/b")
            .with_template("")
            .message("猫", "English")
    );
}

#[test]
fn kept_as_json() {
    let target = ShareTarget::new("app", "Notes")
        .with_url("com.example/.Share")
        .with_template("Q: {text}")
        .with_action("android.intent.action.SEND");
    let text = target.to_json().to_string();
    assert_eq!(Some(target), ShareTarget::from_json(&serde_json::from_str(&text).unwrap()));
    // Older or hand-made entries without a template send the text
    let old: Value = serde_json::from_str(r#"{"type":"url","name":"X","url":"https://x/{text}"}"#).unwrap();
    assert_eq!("{text}", ShareTarget::from_json(&old).unwrap().template);
}
