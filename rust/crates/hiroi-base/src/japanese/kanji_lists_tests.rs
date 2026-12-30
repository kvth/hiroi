use std::collections::HashMap;

use indexmap::IndexSet;

use super::kanji_levels::{self, DECK, JINMEIYO, JOYO};
use super::radicals;

fn set(items: &[&str]) -> IndexSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn sections_are_the_jlpt_levels_then_the_rest() {
    let sections = kanji_levels::sections::<&str>(&[]);
    assert_eq!(
        vec!["N5", "N4", "N3", "N2", "N1", JOYO, JINMEIYO],
        sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()
    );
    // Waller's lists: 79 + 166 + 367 + 367 + 1232
    assert_eq!(
        vec![79, 166, 367, 367, 1232],
        sections[..5].iter().map(|s| s.kanji.len()).collect::<Vec<_>>()
    );
    let n5 = &sections[0].kanji;
    let has = |k: &str| n5.iter().any(|x| x == k);
    assert!(has("一") && has("日") && has("人"));
    // The commonest first: 日 (rank 1) before 一 (rank 2)
    let index = |k: &str| n5.iter().position(|x| x == k).unwrap();
    assert!(index("日") < index("一"));
    // Name kanji the lists don't have: 佃, 云…; no kanji twice
    assert!(
        sections
            .iter()
            .find(|s| s.name == JINMEIYO)
            .unwrap()
            .kanji
            .iter()
            .any(|k| k == "佃")
    );
    let all: Vec<&String> = sections.iter().flat_map(|s| &s.kanji).collect();
    assert_eq!(all.len(), all.iter().collect::<IndexSet<_>>().len());
}

#[test]
fn a_kanjis_section_is_the_one_its_in() {
    for section in kanji_levels::sections(&["龘"]) {
        for kanji in &section.kanji {
            assert_eq!(
                Some(section.name.clone()),
                kanji_levels::section_of(kanji, kanji == "龘"),
                "{kanji}"
            );
        }
    }
    assert_eq!(None, kanji_levels::section_of("龘", false));
    assert_eq!(None, kanji_levels::section_of("ひ", true));
}

#[test]
fn sections_are_the_kanken_levels_then_the_decks_others() {
    let sections = kanji_levels::kanken_sections(&["鬱", "龘", "頰", "ひ"]);
    let counts: Vec<(&str, usize)> = sections.iter().map(|s| (s.name.as_str(), s.kanji.len())).collect();
    // The 2136 Jōyō kanji down to 2, the rest of JIS X 0208's 6355 in pre-1 and 1
    assert_eq!(
        vec![
            ("Kanken 10", 80),
            ("Kanken 9", 160),
            ("Kanken 8", 200),
            ("Kanken 7", 202),
            ("Kanken 6", 193),
            ("Kanken 5", 191),
            ("Kanken 4", 313),
            ("Kanken 3", 284),
            ("Kanken pre-2", 328),
            ("Kanken 2", 185),
            ("Kanken pre-1", 1159),
            ("Kanken 1", 3060),
            (DECK, 2),
        ],
        counts
    );
    // The commonest first; the prefectures' kanji are 7's (岡, once 2's); 頬 is 2's as it's typed
    assert_eq!("日", sections[0].kanji[0]);
    assert_eq!(Some("Kanken 7".to_string()), kanji_levels::kanken_section_of("岡"));
    assert_eq!(Some("Kanken 2".to_string()), kanji_levels::kanken_section_of("頬"));
    assert_eq!(None, kanji_levels::kanken_section_of("龘"));
    let all: Vec<&String> = sections.iter().flat_map(|s| &s.kanji).collect();
    assert_eq!(all.len(), all.iter().collect::<IndexSet<_>>().len());
}

#[test]
fn the_decks_other_kanji_come_last() {
    // 鬱 is N1; 龘 is no list's; ひ isn't a kanji
    let sections = kanji_levels::sections(&["鬱", "龘", "ひ"]);
    assert_eq!(DECK, sections.last().unwrap().name);
    assert_eq!(vec!["龘"], sections.last().unwrap().kanji);
}

#[test]
fn finds_kanji_by_all_their_radicals() {
    let mouth = radicals::search(&set(&["口"]));
    assert!(mouth.kanji.len() > 500);
    // 口 and 木: 杏, 呆… (困 is 囗's, the enclosure), the fewest strokes first
    let both = radicals::search(&set(&["口", "木"]));
    assert!(["杏", "呆"].iter().all(|k| both.kanji.iter().any(|x| x == k)));
    assert!(!both.kanji.iter().any(|k| k == "困"));
    assert!(both.kanji.iter().all(|k| mouth.kanji.contains(k)));
    // Radicals none of them have can't be chosen next; those chosen and some they have can
    assert!(both.possible.contains("口") && both.possible.contains("木"));
    assert!(!both.possible.contains("川"));
    // RADKFILE's stand-ins are the radicals: 亻 (its 化), 氵 (its 汁)
    assert!(radicals::search(&set(&["亻", "木"])).kanji.iter().any(|k| k == "休"));
    assert!(radicals::search(&set(&["氵"])).kanji.iter().any(|k| k == "海"));
    // Nothing chosen: every radical
    assert_eq!(radicals::all().len(), radicals::search(&IndexSet::new()).possible.len());
}

#[test]
fn finds_radicals_by_name_and_nickname() {
    let none = HashMap::new();
    assert!(radicals::named("mouth", &none).contains("口"));
    assert!(radicals::named("さんずい", &none).contains("氵"));
    // In katakana, or any case
    assert!(radicals::named("サンズイ", &none).contains("氵"));
    assert!(radicals::named("MOU", &none).contains("口"));
    assert!(!radicals::named("box", &none).contains("口"));
    let nicknames = HashMap::from([("口".to_string(), vec!["box".to_string()])]);
    assert!(radicals::named("box", &nicknames).contains("口"));
    // The radical itself
    assert_eq!(
        set(&["木"]),
        radicals::named("木", &none)
            .intersection(&set(&["木"]))
            .cloned()
            .collect::<IndexSet<_>>()
    );
}
