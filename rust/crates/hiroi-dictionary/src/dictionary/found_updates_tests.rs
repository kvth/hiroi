use indexmap::IndexMap;

use super::*;
use crate::settings::memory_store::MemoryStore;

fn jitendex() -> DictionaryInfo {
    DictionaryInfo::new(1, "Jitendex.org [2026-10-03]", "2026.10.03.0", 1, 0, 0)
}

fn jmdict() -> DictionaryInfo {
    DictionaryInfo::new(2, "JMdict", "JMdict.2026-11-15", 1, 0, 0)
}

fn jitendex_update() -> Update {
    Update::new("2026.11.05.0", "https://example.com/jitendex.zip")
}

fn jmdict_update() -> Update {
    Update::new("JMdict.2026-11-22", "https://example.com/jmdict.zip")
}

fn both() -> Vec<(DictionaryInfo, Update)> {
    vec![(jitendex(), jitendex_update()), (jmdict(), jmdict_update())]
}

#[test]
fn keeps_updates_until_theyre_installed() {
    let store = MemoryStore::new();
    FoundUpdates::new(&store).record(&[jitendex(), jmdict()], &both(), true, 1000);
    // Read again, as after a restart
    let found = FoundUpdates::new(&store);
    let expected: IndexMap<i64, Update> = [(1, jitendex_update()), (2, jmdict_update())].into_iter().collect();
    assert_eq!(expected, found.pending(&[jitendex(), jmdict()]));
    found.remove(1);
    let expected: IndexMap<i64, Update> = [(2, jmdict_update())].into_iter().collect();
    assert_eq!(expected, found.pending(&[jitendex(), jmdict()]));
    assert_eq!(1000, found.checked());
}

#[test]
fn drops_updates_of_dictionaries_that_changed_or_are_gone() {
    let store = MemoryStore::new();
    let found = FoundUpdates::new(&store);
    found.record(&[jitendex(), jmdict()], &both(), true, 1000);
    // Jitendex imported again in its new version, JMdict deleted
    let updated = DictionaryInfo {
        revision: "2026.11.05.0".to_string(),
        ..jitendex()
    };
    assert_eq!(IndexMap::<i64, Update>::new(), found.pending(&[updated]));
}

#[test]
fn a_check_of_one_dictionary_replaces_only_its_update() {
    let store = MemoryStore::new();
    let found = FoundUpdates::new(&store);
    found.record(&[jitendex(), jmdict()], &both(), true, 1000);
    found.record(&[jmdict()], &[], false, 5000);
    let expected: IndexMap<i64, Update> = [(1, jitendex_update())].into_iter().collect();
    assert_eq!(expected, found.pending(&[jitendex(), jmdict()]));
    // Not a check of all of them, so not the weekly one
    assert_eq!(1000, found.checked());
}

#[test]
fn the_weekly_check_is_due_a_week_after_the_last() {
    let store = MemoryStore::new();
    let found = FoundUpdates::new(&store);
    assert!(found.due(0));
    let now = 1_800_000_000_000i64;
    found.record(&[jitendex()], &[], true, now);
    assert!(!found.due(now + WEEK - 1));
    assert!(found.due(now + WEEK));
    // The clock set back before the last check
    assert!(found.due(now - 1));
}
