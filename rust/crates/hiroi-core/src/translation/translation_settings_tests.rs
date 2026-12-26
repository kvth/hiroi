use super::*;
use crate::settings::memory_store::MemoryStore;

#[test]
fn into_english_and_german_unless_chosen_otherwise() {
    let store = MemoryStore::new();
    let settings = TranslationSettings::new(&store);
    assert_eq!(vec!["en", "de"], settings.targets());
    settings.set_target("de");
    // Never twice
    assert_eq!(vec!["de"], settings.targets());
    settings.set_target("fr");
    settings.set_more_targets(&["it", "en", "de"]);
    // The target first, the others in the list's order
    assert_eq!(vec!["en", "de", "it"], settings.more_targets());
    assert_eq!(vec!["fr", "en", "de", "it"], settings.targets());
    settings.set_more_targets(&[]);
    assert_eq!(vec!["fr"], settings.targets());
}
