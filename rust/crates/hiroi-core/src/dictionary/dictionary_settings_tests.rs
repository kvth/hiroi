use indexmap::IndexMap;

use super::*;
use crate::settings::memory_store::MemoryStore;

#[test]
fn lookup_options_are_yomitans_until_chosen() {
    let store = MemoryStore::new();
    let settings = DictionarySettings::new(&store);
    assert_eq!(
        DictionaryOptions {
            scan_length: 16,
            max_results: 32,
            ..Default::default()
        },
        settings.options()
    );
    settings.set_scan_length(500);
    settings.set_max_results(0);
    assert_eq!(
        DictionaryOptions {
            scan_length: 100,
            max_results: 1,
            ..Default::default()
        },
        settings.options()
    );
}

#[test]
fn collapsible_definitions_follow_their_dictionary() {
    let store = MemoryStore::new();
    let settings = DictionarySettings::new(&store);
    settings.set_collapsible("Jitendex [2026-11-01]", "collapsed");
    settings.set_collapsible("JMdict", "expanded");
    settings.set_collapsible("JMdict", NOT_COLLAPSIBLE);
    settings.set_collapsible("Wadoku", "folded");
    let map = |title: &str| -> IndexMap<String, String> { [(title.to_string(), "collapsed".to_string())].into_iter().collect() };
    assert_eq!(map("Jitendex [2026-11-01]"), settings.definitions_collapsible());
    // An update that changes the title keeps it
    settings.rename("Jitendex [2026-11-01]", "Jitendex [2026-12-01]");
    assert_eq!(map("Jitendex [2026-12-01]"), settings.definitions_collapsible());
}

#[test]
fn sentence_parsing_is_only_kept_if_its_not_yomitans_default() {
    use crate::sentence_parsing::SentenceParsing;
    use crate::settings::key_value_store::KeyValueStore;
    let store = MemoryStore::new();
    let settings = DictionarySettings::new(&store);
    settings.set_sentence_parsing(&SentenceParsing::default());
    assert_eq!(None, store.get_string("sentence_parsing", None));
    let mine = SentenceParsing {
        scan_extent: 50,
        mode: "newlines".to_string(),
        ..Default::default()
    };
    settings.set_sentence_parsing(&mine);
    assert_eq!(mine, settings.sentence_parsing());
}
