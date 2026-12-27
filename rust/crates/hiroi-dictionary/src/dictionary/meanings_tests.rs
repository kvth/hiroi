use super::*;

const NONE: [&str; 0] = [];

#[test]
fn words_are_lowercase_without_accents() {
    assert_eq!(vec!["madchen", "fur", "strasse", "cafe"], words("Mädchen für Straße, café"));
    assert_eq!(vec!["to", "eat", "e", "g", "a", "meal"], words("to eat (e.g. a meal)"));
    assert_eq!(vec!["don", "t", "2nd"], words("don't 2nd"));
    // Japanese separates words, and isn't one
    assert_eq!(
        vec!["bachirusu", "a", "bacillus"],
        words("バチルス [ローマ字](bachirusu) 〔桿菌〕 a bacillus")
    );
    assert_eq!(Vec::<String>::new(), words("食べる"));
}

#[test]
fn glosses_of_text_are_its_lines() {
    assert_eq!(vec!["schmeicheln", "lobhudeln"], glosses(r#"["schmeicheln\nlobhudeln\n"]"#));
    assert_eq!(
        vec!["to eat", "to have a meal"],
        glosses(r#"["to eat", {"type": "text", "text": "to have a meal"}]"#)
    );
    // An inflection of another term
    assert_eq!(Vec::<String>::new(), glosses(r#"[["食べる", ["past"]]]"#));
}

#[test]
fn glosses_of_structured_content_are_its_gloss_lists_without_examples() {
    // As Jitendex and JMdict: a list marked "glossary" beside examples and notes
    let jitendex = r#"[{"type": "structured-content", "content": [{"tag": "span", "data": {"content": "part-of-speech-info"}, "content": "noun"},
        {"tag": "ul", "data": {"content": "glossary"}, "content": [{"tag": "li", "content": "meal"}, {"tag": "li", "content": ["food ", {"tag": "ruby", "content": ["食", {"tag": "rt", "content": "しょく"}]}]}]},
        {"tag": "div", "data": {"content": "example-sentence"}, "content": "A meal at home is the best."}]}]"#;
    assert_eq!(vec!["meal", "food 食"], glosses(jitendex));
    // As Wiktionary's: "glosses", examples inside an item
    let wiktionary = r#"[{"type": "structured-content", "content": [{"tag": "ol", "data": {"content": "glosses"}, "content": [
        {"tag": "li", "content": [{"tag": "div", "content": "technische Oberschule"}, {"tag": "details", "data": {"content": "details-entry-examples"}, "content": "Beispiel"}]}]},
        {"tag": "div", "data": {"content": "backlink"}, "content": "Wiktionary"}]}]"#;
    assert_eq!(vec!["technische Oberschule"], glosses(wiktionary));
    // Without gloss lists: each line of its text
    assert_eq!(
        vec!["to be", "to exist"],
        glosses(
            r#"[{"type": "structured-content", "content": [{"tag": "div", "content": "to be"}, {"tag": "div", "content": "to exist"}]}]"#
        )
    );
}

#[test]
fn latin_letters_as_the_index_says_or_as_the_glosses_are() {
    assert!(in_latin_letters(Some("en"), &NONE));
    assert!(in_latin_letters(Some("de"), &NONE));
    assert!(!in_latin_letters(Some("ja"), &[r#"["to eat"]"#]));
    assert!(in_latin_letters(None, &[r#"["essen, speisen"]"#, r#"["食べる"]"#]));
    assert!(!in_latin_letters(None, &[r#"["食べ物を口に入れて、かんで飲み込む。eat"]"#]));
    assert!(!in_latin_letters(None, &NONE));
}
