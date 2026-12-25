use super::*;

#[test]
fn names_tabs_short_by_language() {
    assert_eq!("国語", for_language(Some("ja"), false, ""));
    assert_eq!("EN", for_language(Some("en"), true, ""));
    assert_eq!("DE", for_language(Some("de-DE"), true, ""));
    // Without a language: Latin letters count as English, others as Japanese
    assert_eq!("EN", for_language(None, true, ""));
    assert_eq!("国語", for_language(Some(""), false, ""));
    // Or the one the title names: Wadoku's, JMdict's in other languages
    assert_eq!("DE", for_language(None, true, "和独大辞典"));
    assert_eq!("DE", for_language(None, true, "JMdict (German) [2026-09-11]"));
    assert_eq!("RU", for_language(None, false, "JMdict (Russian)"));
    assert_eq!("EN", for_language(None, true, "Jitendex.org [2026-08-11]"));
    // What index.json says goes first
    assert_eq!("EN", for_language(Some("en"), true, "German loanwords"));
}

#[test]
fn shows_languages_as_flags() {
    assert_eq!(Some(Flag::new("🇺🇸", "English")), flag("EN"));
    assert_eq!(Some(Flag::new("🇩🇪", "German")), flag("DE"));
    assert_eq!(Some(Flag::new("🇯🇵", "Japanese")), flag("国語"));
    // Names given, and languages without a flag here, show as they are
    assert_eq!(None, flag("名前"));
    assert_eq!(None, flag("JJ"));
    assert_eq!(None, flag("En"));
}

#[test]
fn cleans_names_given() {
    assert_eq!(Some("JJ".to_string()), clean(Some(" J J ")));
    assert_eq!(None, clean(Some("  ")));
    // 漢字 is the kanji's
    assert_eq!(None, clean(Some("漢字")));
}
