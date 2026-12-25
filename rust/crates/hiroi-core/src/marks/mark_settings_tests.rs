use super::*;
use crate::settings::memory_store::MemoryStore;

fn word() -> Vec<String> {
    vec!["Word".to_string()]
}

#[test]
fn sync_signature_changes_with_what_a_sync_reads() {
    let rules = default_rules();
    let base = sync_signature("deck:A", &rules, &word(), "", false);
    let recolored: Vec<MarkRule> = rules
        .iter()
        .map(|r| MarkRule {
            color: "#000000".into(),
            enabled: false,
            ..r.clone()
        })
        .collect();
    assert_eq!(base, sync_signature("deck:A ", &recolored, &word(), " ", false));
    assert!(base != sync_signature("deck:B", &rules, &word(), "", false));
    assert!(base != sync_signature("deck:A", &rules, &word(), "return [];", false));
    // Searching the notes' memory too; without it, as before
    assert!(base != sync_signature("deck:A", &rules, &word(), "", true));
    assert_eq!(base, sync_signature("deck:A", &rules, &word(), "", false));
}

#[test]
fn memory_levels_are_on_by_default() {
    let (store, anki) = (MemoryStore::new(), MemoryStore::new());
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    assert!(settings.memory_levels());
    settings.set_memory_levels(false);
    assert!(!settings.memory_levels());
}

#[test]
fn marks_on_screen_default_to_every_box_and_keep_the_choice() {
    let (store, anki) = (MemoryStore::new(), MemoryStore::new());
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    assert_eq!(ON_SCREEN_ALL, settings.on_screen());
    settings.set_on_screen(ON_SCREEN_NOT_OCR);
    assert_eq!(ON_SCREEN_NOT_OCR, settings.on_screen());
    settings.set_on_screen("somewhere");
    assert_eq!(ON_SCREEN_ALL, settings.on_screen());
}

#[test]
fn marks_can_be_only_in_a_boxs_text() {
    let (store, anki) = (MemoryStore::new(), MemoryStore::new());
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    assert!(settings.marks_on_screen(Some("app")));
    settings.set_on_screen(ON_SCREEN_NONE);
    assert!(!settings.marks_on_screen(Some("app")));
    assert!(!settings.is_off_for(Some("app")));
    // Switched on again: as they were, never none
    assert_eq!(ON_SCREEN_ALL, settings.on_screen_when_on());
    settings.set_on_screen_when_on(ON_SCREEN_NONE);
    assert_eq!(ON_SCREEN_ALL, settings.on_screen_when_on());
    settings.set_on_screen_when_on(ON_SCREEN_TAPPED);
    assert_eq!(ON_SCREEN_TAPPED, settings.on_screen_when_on());
    settings.set_on_screen(ON_SCREEN_ALL);
    settings.set_off_for("app", true);
    assert!(!settings.marks_on_screen(Some("app")));
}

#[test]
fn furigana_and_brackets_are_in_a_boxs_text_by_default_not_on_the_screen() {
    let (store, anki) = (MemoryStore::new(), MemoryStore::new());
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    assert_eq!(FURIGANA_UNKNOWN, settings.furigana());
    assert!(!settings.furigana_on_screen());
    assert!(settings.furigana_in_text());
    assert!(!settings.words_on_screen());
    assert!(settings.words_in_text());
}

#[test]
fn furigana_switched_off_before_stay_off_in_a_boxs_text() {
    let anki = MemoryStore::new();
    let store = MemoryStore::new();
    store
        .edit()
        .put_string("furigana", Some("off"))
        .put_string("furigana_when_on", Some(FURIGANA_ALL))
        .apply();
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki));
    assert!(!settings.furigana_in_text());
    assert_eq!(FURIGANA_ALL, settings.furigana());
    // On without a mode before: the words you don't know
    let off = MemoryStore::new();
    off.edit().put_string("furigana", Some("off")).apply();
    let on = MarkSettings::new(&off, AnkiSettings::new(&anki));
    assert_eq!(FURIGANA_UNKNOWN, on.furigana());
    // A mode chosen before: in the box's text, as it was
    let chosen = MemoryStore::new();
    chosen.edit().put_string("furigana", Some(FURIGANA_ALL)).apply();
    let all = MarkSettings::new(&chosen, AnkiSettings::new(&anki));
    assert!(all.furigana_in_text());
    assert_eq!(FURIGANA_ALL, all.furigana());
}

#[test]
fn rules_and_fields_are_kept_and_default_to_the_lookups() {
    let (store, anki_store) = (MemoryStore::new(), MemoryStore::new());
    let anki = AnkiSettings::new(&anki_store);
    anki.set_deck("Japanese");
    anki.set_field("Expression");
    let settings = MarkSettings::new(&store, AnkiSettings::new(&anki_store));
    assert_eq!("\"deck:Japanese\"", settings.base_query());
    assert_eq!(vec!["Expression".to_string()], settings.fields());
    assert_eq!(default_rules(), settings.rules());
    assert_eq!(FORMS_SCRIPT, settings.field_script());
    let rules = vec![
        MarkRule::new("a", "A", "is:new", "#123456"),
        MarkRule {
            enabled: false,
            ..MarkRule::new("b", "B", "", "nope")
        },
    ];
    settings.set_rules(&rules);
    assert_eq!(rules, settings.rules());
    assert_eq!(0xFF123456u32 as i32, rules[0].argb());
    assert_eq!(0xFF888888u32 as i32, rules[1].argb());
    let colors = settings.mark_colors();
    assert_eq!(
        vec![("a", 0xFF123456u32 as i32), (LOOKED_UP, 0xFFE93D82u32 as i32)],
        colors.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>()
    );
    // A broken list is the default one
    store.edit().put_string("rules", Some("[{\"name\":1}]")).apply();
    assert_eq!(default_rules(), settings.rules());
    settings.set_opacity(99);
    assert_eq!(80, settings.opacity());
    let id = MarkRule::new_id();
    assert_eq!(7, id.len());
    assert!(id.starts_with('r'));
}
