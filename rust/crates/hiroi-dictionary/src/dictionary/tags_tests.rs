use super::*;

fn banks() -> IndexMap<&'static str, Vec<TagInfo>> {
    let mut banks = IndexMap::new();
    banks.insert(
        "Jitendex",
        vec![
            TagInfo::new("★", "popular", -10, "high priority entry", 2),
            TagInfo::new("name", "name", 0, "a name", 0),
            TagInfo::new("v1", "partOfSpeech", 0, "Ichidan verb", 0),
        ],
    );
    banks.insert("JMdict", vec![TagInfo::new("★", "popular", 0, "common word", 5)]);
    banks
}

fn find(dictionary: &str, names: &[String]) -> Vec<TagInfo> {
    banks()
        .get(dictionary)
        .map(|b| b.iter().filter(|t| names.contains(&t.name)).cloned().collect())
        .unwrap_or_default()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn looks_tags_up_in_their_dictionarys_bank_as_yomitan_does() {
    assert_eq!(
        vec![
            Tag::new("★", "popular", -10, 2, strings(&["high priority entry"]), strings(&["Jitendex"])),
            // By the name before a colon, but shown with all of it
            Tag::new("name:place", "name", 0, 0, strings(&["a name"]), strings(&["Jitendex"])),
            // Not in the bank: in default, without notes
            Tag::new("rare", "default", 0, 0, vec![], strings(&["Jitendex"])),
            Tag::new("v1", "partOfSpeech", 0, 0, strings(&["Ichidan verb"]), strings(&["Jitendex"])),
        ],
        expand(find, "Jitendex", &"v1 rare name:place ★ v1".split(' ').collect::<Vec<_>>()),
    );
}

#[test]
fn merges_the_same_tag_of_several_dictionaries() {
    let mut names = IndexMap::new();
    names.insert("Jitendex".to_string(), strings(&["★"]));
    names.insert("JMdict".to_string(), strings(&["★"]));
    assert_eq!(
        vec![Tag::new(
            "★",
            "popular",
            -10,
            5,
            strings(&["high priority entry", "common word"]),
            strings(&["Jitendex", "JMdict"])
        )],
        expand_all(find, &names),
    );
}

#[test]
fn marks_part_of_speech_tags_that_repeat_the_previous_definitions_of_their_dictionary() {
    let tags = |dictionary: &str, names: &str| {
        (
            dictionary.to_string(),
            expand(find, dictionary, &names.split(' ').collect::<Vec<_>>()),
        )
    };
    let flagged = flag_redundant(&[
        tags("Jitendex", "v1 ★"),
        tags("Jitendex", "v1"),
        tags("Jitendex", "★"),
        tags("Jitendex", ""),
        tags("JMdict", "★"),
    ]);
    assert_eq!(
        vec![vec![], vec!["v1"], vec![], vec![], vec![]],
        flagged
            .iter()
            .map(|list| list.iter().filter(|t| t.redundant).map(|t| t.name.as_str()).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    );
    // Another dictionary's begins anew: its first definition's are never repeats
    let other = flag_redundant(&[
        tags("Jitendex", "v1"),
        (
            "Other".to_string(),
            vec![Tag::new("v1", "partOfSpeech", 0, 0, vec![], strings(&["Other"]))],
        ),
    ]);
    assert_eq!(vec![false, false], other.iter().map(|t| t[0].redundant).collect::<Vec<_>>());
}
