//! The cases of anki-yomitan-css-dedup's tests that are about one field.

use super::*;

const SHEET_A: &str = r#".yomitan-glossary [data-dictionary="A"] b { color: red; }"#;
const SHEET_B: &str = r#".yomitan-glossary [data-dictionary="B"] i { margin: 0; }"#;
const COMPACT: &str = r#".yomitan-glossary ul[data-sc-content="glossary"] { display: inline; }"#;
const ENTRY_A: &str =
    r#"<div class="yomitan-glossary"><ol><li data-dictionary="A"><ul data-sc-content="glossary"><li>x</li></ul></li></ol></div>"#;

fn entry_b() -> String {
    ENTRY_A.replace("\"A\"", "\"B\"")
}

fn map(pairs: &[(&str, &str)]) -> IndexMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn dictionary_styles_leave_the_field() {
    let field = field(&format!("<style>{SHEET_A}</style><div>text</div>"));
    assert_eq!("<div>text</div>", field.text);
    assert_eq!(vec![SHEET_A.to_string()], field.moved);
    assert_eq!(1, field.moved.len());
    assert_eq!("A", sheet_key(&field.moved[0]));
}

#[test]
fn rules_not_limited_to_a_dictionary_stay_once_per_field() {
    let entry_b = entry_b();
    let field = field(&format!("<style>{SHEET_A}\n{COMPACT}</style><style>{SHEET_B}\n{COMPACT}</style>{ENTRY_A}{entry_b}"));
    assert_eq!(format!("<style>{COMPACT}</style>{ENTRY_A}{entry_b}"), field.text);
    assert_eq!(vec![SHEET_A.to_string(), SHEET_B.to_string()], field.moved);
}

#[test]
fn blocks_without_dictionary_rules_stay_as_they_are() {
    let plain = "<style>b { color: red; }</style><b>x</b>";
    assert_eq!(plain, field(plain).text);
    assert!(field(plain).moved.is_empty());
    // Inline styles and attributes aren't touched
    let html = r#"<div data-sc-content="x" class="a" style="color:red" lang="ja">t</div>"#;
    assert_eq!(html, field(&format!("<style>{SHEET_A}</style>{html}")).text);
}

#[test]
fn at_rules_move_only_if_everything_inside_is_scoped() {
    let scoped = r#"@media (max-width: 600px) { .yomitan-glossary [data-dictionary="A"] b { color: red; } }"#;
    let mixed = r#"@media print { .yomitan-glossary [data-dictionary="A"] b { color: red; } ul { margin: 0; } }"#;
    assert_eq!((scoped.to_string(), vec![mixed.to_string()]), split_sheet(&format!("{scoped}\n{mixed}")));
}

#[test]
fn selector_lists_and_broken_selectors() {
    // Every part of a selector list must be limited to the dictionary
    let both = r#"[data-dictionary="A"] b, [data-dictionary="A"] i { color: red; }"#;
    let one_only = r#"[data-dictionary="A"] b, i { color: red; }"#;
    let negated = r#"li:not([data-dictionary="A"]) { color: red; }"#;
    // Yomitan's stray <br> breaks a selector, which browsers then drop: it stays where it was
    let broken = r#"<br>[data-dictionary="A"] b { color: red; }"#;
    assert_eq!(
        (both.to_string(), vec![one_only.to_string(), negated.to_string(), broken.to_string()]),
        split_sheet(&format!("{both}\n{one_only}\n{negated}\n{broken}"))
    );
}

#[test]
fn the_section_is_the_add_ons_format() {
    let section = section(&map(&[("A", SHEET_A), ("B", SHEET_B)]));
    assert_eq!(
        format!(
            "/* BEGIN yomitan-dictionary-styles (generated, do not edit) */\n/* yomitan-sheet: A */\n{SHEET_A}\n/* yomitan-sheet: B */\n{SHEET_B}\n/* END yomitan-dictionary-styles */"
        ),
        section
    );
}

#[test]
fn sheets_go_into_the_note_types_styling() {
    // No section yet: one at the end, the Styling before it as it was
    let card = ".card { font-size: 20px; }";
    let first = with_sheets(card, &map(&[("A", SHEET_A)]));
    assert_eq!(format!("{card}\n\n{}", section(&map(&[("A", SHEET_A)]))), first);
    assert_eq!(section(&map(&[("A", SHEET_A)])), with_sheets("", &map(&[("A", SHEET_A)])));
    // With a section: sheets added to it, a dictionary's replaced, what follows it kept
    let new_a = SHEET_A.replace("red", "blue");
    let updated = with_sheets(&format!("{first}\n.after {{ }}"), &map(&[("B", SHEET_B), ("A", &new_a)]));
    assert_eq!(format!("{card}\n\n{}\n.after {{ }}", section(&map(&[("A", &new_a), ("B", SHEET_B)]))), updated);
    // Nothing changes when it has them all, or without sheets
    assert_eq!(updated, with_sheets(&updated, &map(&[("B", SHEET_B)])));
    assert_eq!(card, with_sheets(card, &IndexMap::new()));
}

#[test]
fn what_the_section_has_before_its_sheets_stays() {
    let css = format!("{SHEETS_BEGIN}\n.extra {{ }}\n/* yomitan-sheet: A */\n{SHEET_A}\n{SHEETS_END}");
    assert_eq!(
        format!("{SHEETS_BEGIN}\n.extra {{ }}\n/* yomitan-sheet: A */\n{SHEET_A}\n/* yomitan-sheet: B */\n{SHEET_B}\n{SHEETS_END}"),
        with_sheets(&css, &map(&[("B", SHEET_B)]))
    );
}

#[test]
fn a_sheet_without_a_dictionary_is_kept_by_its_hash() {
    // Not in the Kotlin tests: SHA-1 of "x" begins 11f6ad8ec52a, as `sha1sum` gives it
    let key = sheet_key("x");
    assert_eq!("sha1:11f6ad8ec52a", key);
}
