use super::*;

#[test]
fn edits_are_one_letter_left_out_put_in_changed_or_swapped() {
    let edits = edits("hosue");
    assert!(edits.contains("house")); // swapped
    assert!(edits.contains("hose")); // left out
    assert!(edits.contains("hosuen")); // put in
    assert!(!edits.contains("hosta")); // two changed
    assert!(edits.contains("hosve")); // changed
    assert!(super::edits("wter").contains("water"));
    assert!(super::edits("beatiful").contains("beautiful"));
    assert!(!edits.contains("hosue"));
}
