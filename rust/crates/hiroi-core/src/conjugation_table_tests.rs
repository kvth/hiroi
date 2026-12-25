//! No Kotlin tests of its own (ResultsHtml's and CardCreator's cover it); these are mine.

use super::*;

#[test]
fn card_rows_name_every_row_a_card_can_have() {
    let keys: Vec<&str> = CARD_ROWS.iter().map(|(k, _)| k.as_str()).collect();
    assert!(keys.contains(&"verb:Past") && keys.contains(&PAIR) && keys.contains(&"verb:Honorific (guessed)"), "{keys:?}");
    assert!(CARD_DEFAULT.iter().all(|k| keys.contains(&k.as_str())));
}

#[test]
fn draws_a_verbs_table_with_the_form_looked_up_in_bold() {
    let none: [&str; 0] = [];
    let tables = conjugator::conjugate("書く", "かく", &["v5"], &none, false);
    let bold = vec!["書いた".to_string()];
    assert_eq!(Some("Past".to_string()), form_name(&tables, &bold));
    let page = html(&tables, &bold, false);
    assert!(page.contains("<b class=\"looked-up\">書いた</b>") && page.contains("<details class=\"conjugation-more\""), "{page}");
    let card = html(&tables, &bold, true);
    assert!(card.contains("style=\"border-collapse: collapse;\"") && !card.contains("<details"), "{card}");
}
