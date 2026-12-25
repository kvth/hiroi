use super::*;
use crate::stats::lookup_history::tests::TempDir;

#[test]
fn keeps_a_words_comment_in_the_file_by_its_reading() {
    let temp = TempDir::new("comments");
    let file = temp.0.join("comments.json");
    let comments = WordComments::new(&file);
    assert_eq!(None, comments.get("生", "なま"));
    comments.set("生", "なま", "  raw, as in 生ビール\nnot せい  ");
    comments.set("生", "せい", "life");
    let again = WordComments::new(&file);
    assert_eq!(Some("raw, as in 生ビール\nnot せい".to_string()), again.get("生", "なま"));
    assert_eq!(Some("life".to_string()), again.get("生", "せい"));
    assert_eq!(None, again.get("生", "いき"));
    assert!(!temp.0.join("comments.json.new").exists());
}

#[test]
fn a_blank_comment_takes_it_away() {
    let temp = TempDir::new("comments");
    let file = temp.0.join("comments.json");
    let comments = WordComments::new(&file);
    comments.set("猫", "ねこ", "cat");
    comments.set("猫", "ねこ", " \n ");
    assert_eq!(None, comments.get("猫", "ねこ"));
    assert_eq!(None, WordComments::new(&file).get("猫", "ねこ"));
}

#[test]
fn an_unreadable_file_is_no_comments() {
    let temp = TempDir::new("comments");
    let file = temp.0.join("comments.json");
    fs::write(&file, "not json").unwrap();
    let comments = WordComments::new(&file);
    assert_eq!(None, comments.get("猫", "ねこ"));
    comments.set("猫", "ねこ", "cat");
    assert_eq!(Some("cat".to_string()), WordComments::new(&file).get("猫", "ねこ"));
}

#[test]
fn comments_from_another_phone_are_added_theirs_winning() {
    let temp = TempDir::new("comments");
    let file = temp.0.join("comments.json");
    let here = WordComments::new(&file);
    here.set("猫", "ねこ", "cat");
    here.set("犬", "いぬ", "dog");
    let there = WordComments::new(temp.0.join("there.json"));
    there.set("犬", "いぬ", "a dog");
    there.set("鳥", "とり", "bird");
    assert_eq!(2, here.merge(&parse(&there.json()).unwrap()));
    let again = WordComments::new(&file);
    assert_eq!(Some("cat".to_string()), again.get("猫", "ねこ"));
    assert_eq!(Some("a dog".to_string()), again.get("犬", "いぬ"));
    assert_eq!(Some("bird".to_string()), again.get("鳥", "とり"));
    // The same again changes nothing
    assert_eq!(0, again.merge(&parse(&there.json()).unwrap()));
}
