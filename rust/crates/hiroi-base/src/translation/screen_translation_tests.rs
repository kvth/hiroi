use super::*;

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_boxs_lines_run_on() {
    // A paragraph wrapped by the app: Japanese runs on without a space
    assert_eq!(
        "今日はいい天気ですね。散歩に行きましょう。",
        source("今日はいい天\n気ですね。\n散歩に行きましょう。")
    );
    // A space where a side is Latin, and blank lines and runs of spaces go
    assert_eq!("Hiroi は screen reader です", source("  Hiroi は\n\n screen   reader\nです "));
    // Full-width forms run on too
    assert_eq!("「猫」！ＯＫ", source("「猫」！\nＯＫ"));
}

#[test]
fn a_translation_is_shared_out_by_words() {
    // Two bubbles, the first with a third of the text
    assert_eq!(
        strings(&["I went to the", "station and bought a ticket"]),
        split("I went to the station and bought a ticket", &[4, 8])
    );
    // As much each
    assert_eq!(strings(&["one two", "three four"]), split(" one two three four ", &[3, 3]));
    // One box: all of it
    assert_eq!(strings(&["all of it"]), split("all of it ", &[5]));
}

#[test]
fn no_piece_is_empty_while_there_are_words_enough() {
    // The first box's share would be no word at all
    assert_eq!(strings(&["Hello", "there", "friend"]), split("Hello there friend", &[0, 1, 30]));
    // Fewer words than boxes: the last get none
    assert_eq!(strings(&["Yes", ""]), split("Yes", &[1, 1]));
}

#[test]
fn a_language_without_spaces_is_cut_between_characters() {
    assert_eq!(strings(&["我去了", "车站"]), split("我去了车站", &[3, 2]));
}
