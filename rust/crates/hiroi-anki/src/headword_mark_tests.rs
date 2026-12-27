//! headword_mark's tests (hiroi-dictionary), here as they show the marks as the structured content's HTML

use std::collections::HashSet;

use indexmap::IndexMap;
use serde_json::{Value as Json, json};

use crate::anki::structured_html;
use crate::dictionary::dictionary_settings::DictionarySettings;
use crate::dictionary::headword_mark::*;
use crate::settings::memory_store::MemoryStore;

/// `glossary` filled, as the results show it
fn html_with(mark: HeadwordMark, glossary: &str, word: &str, inflects: bool, existing: Option<Existing>) -> String {
    let filled: Json = serde_json::from_str(&mark.fill(glossary, word, inflects, existing)).unwrap();
    filled.as_array().unwrap().iter().map(structured_html::item).collect::<Vec<_>>().join(" | ")
}

fn html(mark: HeadwordMark, glossary: &str, word: &str) -> String {
    html_with(mark, glossary, word, false, None)
}

fn html_inflects(mark: HeadwordMark, glossary: &str, word: &str) -> String {
    html_with(mark, glossary, word, true, None)
}

/// A glossary of one structured-content item with `text` in a span, as 大辞泉's examples
fn example(text: &str) -> String {
    json!([{"type": "structured-content", "content": ["語釈。", {"tag": "span", "content": text}]}]).to_string()
}

fn bold(word: &str) -> String {
    format!("<span style=\"font-weight:bold\">{word}</span>")
}

fn array(items: &[&str]) -> String {
    Json::Array(items.iter().map(|s| Json::String(s.to_string())).collect()).to_string()
}

#[test]
fn wadokus_tilde_is_the_word_and_its_text_becomes_structured_content() {
    let glossary = array(&["ki·chō 記帳 n. die Eintragung.\n△ ～係 ~gakari der Buchhalter\n～義務 ~gimu die Buchführungspflicht\n▽ 複式～ fukushiki~ der Doppeleintrag."]);
    assert_eq!(
        format!(
            "ki·chō 記帳 n. die Eintragung.<br>△ {}係 ~gakari der Buchhalter<br>{}義務 ~gimu die Buchführungspflicht<br>▽ 複式{} fukushiki~ der Doppeleintrag.",
            bold("記帳"),
            bold("記帳"),
            bold("記帳")
        ),
        html(HeadwordMark::Word, &glossary, "記帳")
    );
    // The whole word, even where kana follow, as it doesn't write them: 温かい ～もの
    assert_eq!(format!("{}もの etw. Warmes", bold("温かい")), html_inflects(HeadwordMark::Word, &array(&["～もの etw. Warmes"]), "温かい"));
    // Written escaped in the dictionary's JSON
    assert_eq!(format!("{}義務", bold("記帳")), html(HeadwordMark::Word, "[\"\\uFF5E義務\"]", "記帳"));
    // 新和英's 〜
    assert_eq!(format!("{}な quiet", bold("静か")), html(HeadwordMark::Word, &array(&["〜な quiet"]), "静か"));
}

#[test]
fn ranges_dashes_and_other_dictionaries_stay_as_they_are() {
    let glossary = array(&["高さ二～三メートル。～～"]);
    assert_eq!(glossary, HeadwordMark::Word.fill(&glossary, "葦", false, None));
    let none = array(&["「～する義務がある」"]);
    assert_eq!(none, HeadwordMark::None.fill(&none, "ought to", false, None));
    // 新和英's English word in a note
    let english = array(&["a cyst 《pl. 〜s, -mata》"]);
    assert_eq!(english, HeadwordMark::Word.fill(&english, "嚢腫", false, None));
    // ― outside 「」 is a dash (a title in 大辞泉), and in 〔〕 part of a reading
    let dashes = example("白さと想像力―アメリカ文学の黒人像〔しづ―〕");
    assert_eq!(dashes, HeadwordMark::Stem.fill(&dashes, "静か", false, None));
    // ―― is a dash in an example too
    let doubled = example("「机に――ガラス板の下」");
    assert_eq!(doubled, HeadwordMark::Stem.fill(&doubled, "机", false, None));
}

#[test]
fn daijisens_dash_is_the_word_in_its_examples() {
    let stem = |text: &str, word: &str| html(HeadwordMark::Stem, &example(text), word);
    assert_eq!(format!("語釈。<span>「{}無援」</span>", bold("孤立")), stem("「―無援」", "孤立"));
    assert_eq!(format!("語釈。<span>「{}な宿」</span>", bold("静か")), stem("「―な宿」", "静か"));
    // The ・ says where the kana start; those after it are written
    assert_eq!(format!("語釈。<span>「ひと口{}べてみる」</span>", bold("食")), stem("「ひと口―・べてみる」", "食べる"));
    assert_eq!(format!("語釈。<span>「{}い鼻」</span>", bold("高")), stem("「―・い鼻」", "高い"));
    assert_eq!(format!("語釈。<span>「琴の音が{}く響く」</span>", bold("美し")), stem("「琴の音が―・く響く」", "美しい"));
    assert_eq!(format!("語釈。<span>「野山を{}く」 「{}いて帰る」</span>", bold("歩"), bold("歩")), stem("「野山を―・く」 「―・いて帰る」", "歩く"));
    assert_eq!(format!("語釈。<span>「殿ばら{}ひ給へり」</span>", bold("けがら")), stem("「殿ばら―・ひ給へり」", "けがらふ"));
    // Older Japanese in katakana
    assert_eq!(format!("語釈。<span>「{}シウ果テタ」</span>", bold("美")), stem("「―・シウ果テタ」", "美しい"));
}

#[test]
fn kankens_dash_is_the_part_before_the_kana_written_after_it() {
    let kanken = |text: &str| json!([{"type": "structured-content", "content": ["［高い］", {"tag": "div", "content": text}]}]).to_string();
    let stem = |text: &str, word: &str| html(HeadwordMark::Stem, &kanken(text), word);
    let stem_inflects = |text: &str, word: &str| html_inflects(HeadwordMark::Stem, &kanken(text), word);
    assert_eq!(format!("［高い］<div>①上にある。「地位が{}い」</div>", bold("高")), stem("①上にある。「地位が―い」", "高い"));
    assert_eq!(format!("［高い］<div>「東京に{}ぐ大都会」</div>", bold("亜")), stem("「東京に―ぐ大都会」", "亜ぐ"));
    assert_eq!(format!("［高い］<div>「{}びた温泉」</div>", bold("鄙")), stem("「―びた温泉」", "鄙びる"));
    assert_eq!(format!("［高い］<div>「{}い人」</div>", bold("懐かし")), stem("「―い人」", "懐かしい"));
    // Only its word class tells that 歩く's く changed
    assert_eq!(format!("［高い］<div>「道を{}いてきた」</div>", bold("歩")), stem_inflects("「道を―いてきた」", "歩く"));
    assert_eq!(format!("［高い］<div>「この仕事で{}ていく」</div>", bold("食べ")), stem_inflects("「この仕事で―ていく」", "食べる"));
    // A noun's particle isn't its kana
    assert_eq!(format!("［高い］<div>「{}がある」</div>", bold("違い")), stem("「―がある」", "違い"));
    assert_eq!(format!("［高い］<div>「{}に挟まれる」</div>", bold("かに")), stem("「―に挟まれる」", "かに"));
    // An example's 「 opened in a node before
    let split = json!([{"type": "structured-content", "content": ["「", {"tag": "span", "content": "川辺"}, "を―く」"]}]).to_string();
    assert_eq!(format!("「<span>川辺</span>を{}く」", bold("歩")), html(HeadwordMark::Stem, &split, "歩く"));
}

#[test]
fn words_with_an_entry_of_their_own_are_links() {
    let entries: HashSet<&str> = ["記帳", "記帳義務", "複式記帳", "義務", "複式", "歩く", "気", "気が付く", "お気に入り", "入り"].into_iter().collect();
    let existing = |forms: &[&str]| -> HashSet<String> { forms.iter().filter(|f| entries.contains(*f)).map(|f| f.to_string()).collect() };
    let link = |query: &str, html: &str| format!("<span class=\"link\" data-query=\"{query}\">{html}</span>");
    let linked = |mark: HeadwordMark, glossary: &str, word: &str| html_with(mark, glossary, word, false, Some(&existing));
    let wadoku = array(&["△ ～係 ~gakari der Buchhalter\n～義務 ~gimu die Buchführungspflicht\n▽ 複式～ fukushiki~"]);
    assert_eq!(
        format!(
            "△ {}係 ~gakari der Buchhalter<br>{} ~gimu die Buchführungspflicht<br>▽ {} fukushiki~",
            bold("記帳"),
            link("記帳義務", &format!("{}義務", bold("記帳"))),
            link("複式記帳", &format!("複式{}", bold("記帳")))
        ),
        linked(HeadwordMark::Word, &wadoku, "記帳")
    );
    // The word itself conjugated isn't another word
    assert_eq!(format!("語釈。<span>「{}いて帰る」</span>", bold("歩")), linked(HeadwordMark::Stem, &example("「―・いて帰る」"), "歩く"));
    // A word conjugated, a prefix in kana, and not kana before it otherwise
    assert_eq!(
        format!(
            "{} | {} | すぐ{}",
            link("気が付いた", &format!("{}が付いた", bold("気"))),
            link("お気に入り", &format!("お{}に入り", bold("気"))),
            bold("気")
        ),
        linked(HeadwordMark::Word, &array(&["～が付いた", "お～に入り", "すぐ～"]), "気")
    );
    // Cards don't look
    assert_eq!(format!("{}義務", bold("記帳")), html(HeadwordMark::Word, &array(&["～義務"]), "記帳"));
}

#[test]
fn word_classes_say_whether_a_word_conjugates() {
    assert!(HeadwordMark::inflects(["v5k"]));
    assert!(HeadwordMark::inflects(["v1", "vt"]));
    assert!(HeadwordMark::inflects(["adj-i"]));
    // A noun that takes する doesn't change its own last kana (お願い)
    assert!(!HeadwordMark::inflects(["vs", "n"]));
}

#[test]
fn detected_by_title_and_set_by_hand() {
    assert_eq!(HeadwordMark::Word, HeadwordMark::detect("和独大辞典"));
    assert_eq!(HeadwordMark::Word, HeadwordMark::detect("新和英"));
    assert_eq!(HeadwordMark::Stem, HeadwordMark::detect("大辞泉 第二版"));
    assert_eq!(HeadwordMark::Stem, HeadwordMark::detect("漢検漢字辞典　第二版"));
    assert_eq!(HeadwordMark::None, HeadwordMark::detect("実用日本語表現辞典"));
    assert_eq!(HeadwordMark::None, HeadwordMark::detect("和独辞典"));
    let store = MemoryStore::new();
    let settings = DictionarySettings::new(&store);
    let titles = ["和独大辞典", "JMdict", "大辞泉 第二版"];
    let marks = |pairs: &[(&str, HeadwordMark)]| pairs.iter().map(|(t, m)| (t.to_string(), *m)).collect::<IndexMap<_, _>>();
    assert_eq!(marks(&[("和独大辞典", HeadwordMark::Word), ("大辞泉 第二版", HeadwordMark::Stem)]), settings.headword_marks(titles));
    settings.set_headword_mark("和独大辞典", HeadwordMark::None);
    settings.set_headword_mark("JMdict", HeadwordMark::Word);
    assert_eq!(marks(&[("JMdict", HeadwordMark::Word), ("大辞泉 第二版", HeadwordMark::Stem)]), settings.headword_marks(titles));
    // Choosing the detected one goes back to detecting it; an update that changes the title keeps it
    settings.set_headword_mark("和独大辞典", HeadwordMark::Word);
    settings.rename("JMdict", "JMdict [2026-12-01]");
    let expected: IndexMap<String, String> = [("JMdict [2026-12-01]".to_string(), "word".to_string())].into_iter().collect();
    assert_eq!(expected, settings.headword_mark_overrides());
}
