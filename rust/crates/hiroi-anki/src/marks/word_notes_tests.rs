use super::*;

fn dict(entries: &[(&str, &[(&str, i64)])]) -> Dict {
    entries
        .iter()
        .map(|(word, notes)| (word.to_string(), notes.iter().map(|(r, n)| RuleNote::new(r, *n)).collect()))
        .collect()
}

fn plus(a: &Dict, b: &Dict) -> Dict {
    let mut out = a.clone();
    out.extend(b.clone());
    out
}

// 解す's note lists ほぐす among its forms (the field script's); ゴミ and 虜 are notes of their own
fn field_dict() -> Dict {
    dict(&[("解す", &[("learning", 1)]), ("ゴミ", &[("new", 2)]), ("虜", &[("mature", 3)])])
}

fn all_dict() -> Dict {
    plus(
        &field_dict(),
        &dict(&[
            ("ほぐす", &[("learning", 1)]),
            ("擒", &[("mature", 3)]),
            ("とりこ", &[("mature", 3)]),
        ]),
    )
}

fn rules() -> Vec<String> {
    ["mature", "learning", "new"].map(String::from).to_vec()
}

fn sp(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

fn found(rule: &str, note: i64, spelling: &str, form_of: Option<&str>) -> Option<Found> {
    Some(Found {
        rule: rule.into(),
        note,
        spelling: spelling.into(),
        form_of: form_of.map(String::from),
    })
}

#[test]
fn a_word_only_in_a_notes_forms_says_whose_note_it_is() {
    let notes = WordNotes::new(all_dict(), field_dict());
    let rules = rules();
    assert_eq!(found("learning", 1, "ほぐす", Some("解す")), notes.find(&sp(&["ほぐす"]), &rules));
    assert_eq!(found("mature", 3, "擒", Some("虜")), notes.find(&sp(&["擒"]), &rules));
    // The note's own word, and one in the other kana
    assert_eq!(found("learning", 1, "解す", None), notes.find(&sp(&["解す"]), &rules));
    assert_eq!(found("new", 2, "ゴミ", None), notes.find(&sp(&["ごみ", "ゴミ"]), &rules));
    // A rule that's off, a word with no note
    assert_eq!(None, notes.find(&sp(&["ほぐす"]), &sp(&["mature", "new"])));
    assert_eq!(None, notes.find(&sp(&["猫"]), &rules));
}

#[test]
fn a_note_of_the_word_comes_before_one_with_it_as_a_form() {
    let rules = rules();
    // とりこ is a form of 虜 (Mature) and a note of its own (New): its own note
    let own = WordNotes::new(
        plus(&all_dict(), &dict(&[("とりこ", &[("mature", 3), ("new", 4)])])),
        plus(&field_dict(), &dict(&[("とりこ", &[("new", 4)])])),
    );
    assert_eq!(found("new", 4, "とりこ", None), own.find(&sp(&["とりこ", "トリコ"]), &rules));
    // In the other kana, before a form as written
    let kana = WordNotes::new(
        plus(&all_dict(), &dict(&[("トリコ", &[("new", 5)])])),
        plus(&field_dict(), &dict(&[("トリコ", &[("new", 5)])])),
    );
    assert_eq!(found("new", 5, "トリコ", None), kana.find(&sp(&["とりこ", "トリコ"]), &rules));
}

#[test]
fn without_the_fields_words_a_form_is_as_good_as_the_notes_word() {
    let rules = rules();
    // Synced before they were kept apart: fieldDict is all of them
    assert_eq!(
        found("learning", 1, "ほぐす", None),
        WordNotes::new(all_dict(), all_dict()).find(&sp(&["ほぐす"]), &rules)
    );
    // A note whose fields have no word left (all cleaned away): nothing to name
    assert_eq!(
        found("mature", 9, "鬱", None),
        WordNotes::new(dict(&[("鬱", &[("mature", 9)])]), Dict::new()).find(&sp(&["鬱"]), &rules)
    );
}
