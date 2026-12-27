use super::*;

fn detect(title: &str) -> DictionaryKind {
    DictionaryKind::detect(title, "", 0.0)
}

#[test]
fn titles_tell_the_kind() {
    assert_eq!(DictionaryKind::Names, detect("JMnedict [2026-08-10]"));
    assert_eq!(DictionaryKind::Encyclopedia, detect("JA Wikipedia [2022-12-01] (v1.6.1)"));
    assert_eq!(DictionaryKind::Encyclopedia, detect("Pixiv Light [2026-09-11]"));
    assert_eq!(DictionaryKind::Grammar, detect("Bunpro Dictionary"));
    assert_eq!(DictionaryKind::Grammar, detect("日本語文法辞典(全集)"));
    assert_eq!(DictionaryKind::Grammar, detect("どんなときどう使う 日本語表現文型辞典"));
    assert_eq!(
        DictionaryKind::Words,
        DictionaryKind::detect(
            "Jitendex.org [2026-08-11]",
            "Jitendex is updated with new content at least once a month.",
            0.0
        )
    );
    assert_eq!(DictionaryKind::Words, detect("大辞泉 第二版"));
}

#[test]
fn descriptions_and_name_tags_tell_the_rest() {
    assert_eq!(
        DictionaryKind::Grammar,
        DictionaryKind::detect("毎日のんびり日本語教師", "日本語の文法を解説しています", 0.0)
    );
    assert_eq!(DictionaryKind::Names, DictionaryKind::detect("Hiragana list", "", 0.9));
    assert_eq!(DictionaryKind::Words, DictionaryKind::detect("JMdict", "", 0.01));
    // The title goes first: an encyclopedia whose description mentions grammar stays one
    assert_eq!(
        DictionaryKind::Encyclopedia,
        DictionaryKind::detect("JA Wikipedia", "abstracts, also of grammar articles", 0.0)
    );
}

#[test]
fn ids_read_back() {
    for kind in DictionaryKind::ENTRIES {
        assert_eq!(Some(kind), DictionaryKind::of(Some(kind.id())));
    }
    assert_eq!(None, DictionaryKind::of(Some("other")));
}
