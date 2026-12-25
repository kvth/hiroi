use super::*;

#[test]
fn between_japanese_and_english_itself_other_languages_with_firefox() {
    assert_eq!(Some(vec![Step::new(true, "ja", "en")]), steps("ja", "en"));
    assert_eq!(Some(vec![Step::new(true, "en", "ja")]), steps("en", "ja"));
    assert_eq!(
        Some(vec![Step::new(true, "ja", "en"), Step::new(false, "en", "de")]),
        steps("ja", "de")
    );
    // The Translate page, into Japanese
    assert_eq!(
        Some(vec![Step::new(false, "fr", "en"), Step::new(true, "en", "ja")]),
        steps("fr", "ja")
    );
    assert_eq!(None, steps("fr", "de"));
    assert_eq!(None, steps("ja", "ja"));
}

#[test]
fn told_which_way_and_answered_without_subtitle_dashes() {
    assert_eq!("Translate to English.", system_prompt("en"));
    assert_eq!("Translate to Japanese.", system_prompt("ja"));
    assert_eq!("You got a big chest.", clean("- You got a big chest.\n"));
    assert_eq!("I'm fine - really.", clean("I'm fine - really."));
}
