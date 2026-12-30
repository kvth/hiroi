use indexmap::{IndexMap, IndexSet};

use super::*;
use crate::japanese::kanji_lists::radicals;
use crate::marks::mark_sync::{Dict, RuleNote};

fn page() -> KanjiPage {
    KanjiPage::new(Colors::with_background("#000000", "#666666", "#0055AA", "#FFFFFF"))
}

fn deck() -> DeckKanji {
    let mut words: Dict = IndexMap::new();
    words.insert("日本".into(), vec![RuleNote::new("mature", 1)]);
    words.insert("一日".into(), vec![RuleNote::new("new", 2)]);
    DeckKanji::new(&words, &["mature".to_string(), "new".to_string()])
}

fn rules() -> Rules {
    Rules {
        names: [("mature", "Mature"), ("new", "New")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        colors: [("mature", 0xFF28C85Au32 as i32), ("new", 0xFF408CFFu32 as i32)].into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        opacity: 40,
    }
}

fn section(name: &str, kanji: Vec<String>) -> kanji_levels::Section {
    kanji_levels::Section { name: name.into(), kanji }
}

fn sections() -> Vec<kanji_levels::Section> {
    vec![section("N5", vec!["日".into(), "一".into(), "人".into()])]
}

#[test]
fn a_grid_of_kanji_coloured_by_your_words() {
    let deck = deck();
    let html = page().grid(&sections(), Some(&deck), &rules(), false, false);
    // 日: two words, the best mature; 人: none
    assert!(html.contains("<button class=\"k\" data-k=\"日\" style=\"background: #28C85A66\">日<small>2</small></button>"), "{html}");
    assert!(html.contains("<button class=\"k\" data-k=\"人\">人</button>"), "{html}");
    // How many are yours, by rule, and what share of the section's kanji
    assert!(
        html.contains(concat!(
            "<div class=\"summary\">2 in your deck <span class=\"share\">(67%)</span>: ",
            "<span class=\"rule\"><span class=\"dot\" style=\"color: #28C85A\">●</span> 1 Mature <span class=\"share\">(33%)</span></span> ",
            "<span class=\"rule\"><span class=\"dot\" style=\"color: #408CFF\">●</span> 1 New <span class=\"share\">(33%)</span></span></div>"
        )),
        "{html}"
    );
    // Some of many is never 0%, nor all but one 100%
    let many = section("N1", std::iter::once("日".to_string()).chain((1..=999).map(|i| format!("x{i}"))).collect());
    let few = page().grid(&[many], Some(&deck), &rules(), false, false);
    assert!(few.contains("1 in your deck <span class=\"share\">(&lt;1%)</span>:"), "{few}");
    assert!(html.contains("<a href=\"#s0\">N5</a>"), "{html}");
}

#[test]
fn switches_between_the_jlpts_and_the_kankens_levels() {
    let button = |kanken: bool, on: bool, label: &str| format!("<button class=\"mode{}\" onclick=\"hiroi({{type: 'levels', kanken: {kanken}}})\">{label}</button>", if on { " on" } else { "" });
    let jlpt = page().grid(&sections(), None, &rules(), false, false);
    assert!(jlpt.contains(&button(false, true, "JLPT")) && jlpt.contains(&button(true, false, "Kanken")), "{jlpt}");
    let kanken = page().grid(&[section("Kanken pre-2", vec!["亜".into()])], None, &rules(), false, true);
    assert!(kanken.contains(&button(false, false, "JLPT")) && kanken.contains(&button(true, true, "Kanken")), "{kanken}");
    // The bar's links have only the level
    assert!(kanken.contains("<a href=\"#s0\">pre-2</a>") && kanken.contains("<h2 id=\"s0\">Kanken pre-2 "), "{kanken}");
}

#[test]
fn a_list_with_your_words_then_common_ones() {
    let deck = deck();
    let html = page().grid(&sections(), Some(&deck), &rules(), true, false);
    assert!(html.contains("<span class=\"word\" data-word=\"日本\" style=\"border-bottom-color: #28C85A\">日本</span>"), "{html}");
    assert!(html.contains("<span class=\"common\" data-common=\"日\"></span>"), "{html}");
    // How many of yours, a tap showing them all; ⋯ for a row without any
    assert!(html.contains("<button class=\"total\" aria-expanded=\"false\">2</button>"), "{html}");
    assert!(html.contains("<button class=\"total none\" aria-expanded=\"false\">⋯</button>"), "{html}");
    // Common words, but yours
    let words = [("日本", "にほん"), ("毎日", "まいにち")].map(|(e, r)| (e.to_string(), r.to_string()));
    let script = page().common_words("日", &words, Some(&deck));
    assert!(script.contains("毎日") && !script.contains("data-word=\\\"日本\\\""), "{script}");
}

#[test]
fn radicals_by_strokes_and_what_they_find() {
    let deck = deck();
    let nicknames = [("口".to_string(), vec!["box".to_string()])].into_iter().collect();
    let html = page().radicals(radicals::all(), &nicknames);
    assert!(html.contains("<span class=\"strokes\">3</span>"), "{html}");
    assert!(html.contains("data-r=\"口\" title=\"mouth, くち, くちへん, box\""), "{html}");
    let chosen: IndexSet<String> = ["口", "木"].into_iter().map(str::to_string).collect();
    let search = radicals::search(&chosen);
    let script = page().update(&chosen, &search.possible, None, &search.kanji, Some(&deck), &rules());
    assert!(script.contains("data-k=\\\"杏\\\"") && script.contains("kanji\");"), "{script}");
    assert!(!script.contains("Choose radicals"), "{script}");
}
