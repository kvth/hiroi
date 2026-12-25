use super::*;
use crate::dictionary::translator::{DictionaryStore, Translator};
use crate::dictionary::yomitan::{KanjiEntry, TermEntry, TermMeta};

fn k(text: &str) -> Segment {
    Segment::kana(text)
}

fn r(text: &str, reading: &str) -> Segment {
    Segment::read(text, reading)
}

#[test]
fn distributes_readings_over_kanji_runs() {
    assert_eq!(vec![r("食", "た"), k("べる")], distribute("食べる", "たべる"));
    assert_eq!(vec![k("お"), r("茶", "ちゃ")], distribute("お茶", "おちゃ"));
    assert_eq!(vec![r("日本語", "にほんご")], distribute("日本語", "にほんご"));
    assert_eq!(vec![r("引", "ひ"), k("き"), r("出", "だ"), k("す")], distribute("引き出す", "ひきだす"));
    assert_eq!(vec![k("アプリ")], distribute("アプリ", "あぷり"));
}

#[test]
fn formats_like_yomitan() {
    let segments = distribute("勉強する", "べんきょうする");
    assert_eq!("<ruby>勉強<rt>べんきょう</rt></ruby>する", html(&segments));
    assert_eq!("勉強[べんきょう]する", plain(&segments));
    assert_eq!("引[ひ]き 出[だ]す", plain(&distribute("引き出す", "ひきだす")));
}

#[test]
fn reads_text_as_the_furigana_a_page_wrote_over_it_says() {
    // その後猫にも出会わした (Aozora's 吾輩は猫である): the page reads 後 as ご and 出会 as でく
    let words = vec![
        vec![k("その")],
        vec![r("後", "あと")],
        vec![r("猫", "ねこ")],
        vec![k("に")],
        vec![k("も")],
        vec![r("出会", "であ"), k("わした")],
    ];
    let read = with_rubies("その後猫にも出会わした", &words, &[Ruby::new(2, 3, "ご"), Ruby::new(6, 8, "でく")]);
    assert_eq!(
        vec![
            vec![k("その")],
            vec![r("後", "ご")],
            vec![r("猫", "ねこ")],
            vec![k("に")],
            vec![k("も")],
            vec![r("出会", "でく"), k("わした")],
        ],
        read
    );
    // A ruby over two words makes them one
    assert_eq!(
        vec![vec![r("今日", "きょう")], vec![k("は")]],
        with_rubies("今日は", &[vec![r("今", "いま")], vec![r("日", "ひ")], vec![k("は")]], &[Ruby::new(0, 2, "きょう")])
    );
    // Over part of a segment: the rest of it goes without a reading, the segments it isn't over keep theirs
    assert_eq!(
        vec![vec![k("東"), r("京", "きょう"), r("都", "と")]],
        with_rubies("東京都", &[vec![r("東京", "とうきょう"), r("都", "と")]], &[Ruby::new(1, 2, "きょう")])
    );
    // Words that aren't the text's, or rubies outside it, change nothing
    let other = vec![vec![r("猫", "ねこ")]];
    assert_eq!(other, with_rubies("犬", &other, &[Ruby::new(0, 1, "いぬ")]));
    assert_eq!(other, with_rubies("猫", &other, &[Ruby::new(0, 3, "ねこ"), Ruby::new(0, 1, " ")]));
}

#[test]
fn keeps_readings_for_inflected_forms() {
    let segments = for_source("食べさせられた", "食べる", "たべる");
    assert_eq!("食[た]べさせられた", plain(&segments));
    assert_eq!("たべさせられた", kana(&segments));
}

fn term(expression: &str, reading: &str, rules: &str) -> TermEntry {
    TermEntry {
        dictionary: "Test".to_string(),
        priority: 1,
        ..TermEntry::new(expression, reading, "", rules, 0, format!("[\"{expression}\"]"), 0, "")
    }
}

struct Store {
    terms: Vec<TermEntry>,
}

impl DictionaryStore for Store {
    fn find_terms(&self, forms: &[&str]) -> Vec<TermEntry> {
        self.terms
            .iter()
            .filter(|t| forms.contains(&t.expression.as_str()) || forms.contains(&t.reading.as_str()))
            .cloned()
            .collect()
    }
    fn find_term_meta(&self, _expressions: &[&str]) -> Vec<TermMeta> {
        Vec::new()
    }
    fn find_kanji(&self, _character: &str) -> Vec<KanjiEntry> {
        Vec::new()
    }
}

fn translator() -> Translator<Store> {
    Translator::new(Store {
        terms: vec![
            term("ご飯", "ごはん", ""),
            term("飯", "めし", ""),
            term("を", "を", "prt"),
            term("食べる", "たべる", "v1"),
            term("この", "この", ""),
            term("先生", "せんせい", ""),
            term("先", "さき", ""),
            term("きのこ", "きのこ", ""),
        ],
    })
}

fn parse(text: &str) -> Vec<Vec<Segment>> {
    let translator = translator();
    for_text(text, |t, i| {
        translator
            .look_up_with(t, i, false, usize::MAX)
            .and_then(|r| r.terms.into_iter().next())
            .map(|g| TermGroupLike::new(g.source, g.expression, g.reading))
    })
}

fn words(text: &str) -> Vec<String> {
    parse(text).iter().map(|w| w.iter().map(|s| s.text.as_str()).collect()).collect()
}

#[test]
fn parses_text_into_words_as_yomitans_scanning_parser() {
    // Looked up at kana too: ご飯 is one word, not ご and 飯 read めし
    assert_eq!(vec!["ご飯", "を", "食べた"], words("ご飯を食べた"));
    assert_eq!("ご 飯[はん]を 食[た]べた", plain(&parse("ご飯を食べた").concat()));
    // Longest match first, as Yomitan's parser: the greedy split MeCab would avoid
    assert_eq!(vec!["この", "先生", "きのこ", "る"], words("この先生きのこる"));
}

#[test]
fn groups_text_no_word_starts_in() {
    assert_eq!(vec!["「", "ご飯", "」！ A ", "を"], words("「ご飯」！ A を"));
    assert_eq!(vec![vec![k("xyz")]], parse("xyz"));
}
