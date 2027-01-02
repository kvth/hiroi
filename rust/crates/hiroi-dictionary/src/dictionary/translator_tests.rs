use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use super::*;
use crate::dictionary::dictionary_kind::DictionaryKind;
use crate::dictionary::dictionary_settings::DictionaryOptions;
use crate::dictionary::meanings;
use crate::dictionary::yomitan::{self, Frequency, KanjiEntry, TermEntry, TermMeta};

// ---- Helpers: Kotlin's constructors and the tests' stores ------------------------------------

#[allow(clippy::too_many_arguments)]
fn entry(expression: &str, reading: &str, definition_tags: &str, rules: &str, score: i32, glossary: &str, sequence: i64, term_tags: &str, dictionary: &str, priority: i32) -> TermEntry {
    TermEntry {
        dictionary: dictionary.to_string(),
        priority,
        ..TermEntry::new(expression, reading, definition_tags, rules, score, glossary, sequence, term_tags)
    }
}

fn with_id(e: TermEntry, id: i64) -> TermEntry {
    TermEntry { id, ..e }
}

fn term(expression: &str, reading: &str, rules: &str) -> TermEntry {
    scored(expression, reading, rules, 0)
}

fn scored(expression: &str, reading: &str, rules: &str, score: i32) -> TermEntry {
    entry(expression, reading, "", rules, score, &format!("[\"{expression}\"]"), 0, "", "Test", 1)
}

fn meta(expression: &str, data: &str, dictionary: &str, priority: i32) -> TermMeta {
    TermMeta {
        dictionary: dictionary.to_string(),
        priority,
        ..TermMeta::new(expression, "freq", data)
    }
}

fn kanji(character: &str, onyomi: &str, kunyomi: &str, meaning: &str, dictionary: &str) -> KanjiEntry {
    KanjiEntry {
        dictionary: dictionary.to_string(),
        ..KanjiEntry::new(character, onyomi, kunyomi, "", vec![meaning.to_string()])
    }
}

type Glossaries = Box<dyn Fn(&Fake, Vec<TermEntry>) -> Vec<TermEntry>>;

/// A store as the Kotlin tests' objects: its terms found by expression or reading, the searches
/// they override turned on
#[derive(Default)]
struct Fake {
    terms: Vec<TermEntry>,
    meta: Vec<TermMeta>,
    kanji: Vec<KanjiEntry>,
    kanji_meta: Vec<TermMeta>,
    /// findTerms by expression only
    expression_only: bool,
    /// findTerms leaves the glossaries out
    strip_glossaries: bool,
    glossaries: Option<Glossaries>,
    with_forms: HashSet<String>,
    unnumbered: HashSet<String>,
    titles: Vec<String>,
    by_sequence: bool,
    /// Kotlin's base store's findTermsByAffix and findTermsMatching
    affix: bool,
    /// The completions' store: terms starting with the affix, by expression only, unsorted
    affix_expression_only: bool,
    keys: bool,
    meanings: Option<Box<dyn Fn(&str, usize) -> Vec<(TermEntry, i32)>>>,
    counts: Option<Box<dyn Fn(&[&str]) -> IndexMap<String, i32>>>,
    existing: bool,
    asked: RefCell<Vec<i64>>,
}

impl DictionaryStore for Fake {
    fn find_terms(&self, forms: &[&str]) -> Vec<TermEntry> {
        self.terms
            .iter()
            .filter(|t| forms.contains(&t.expression.as_str()) || !self.expression_only && forms.contains(&t.reading.as_str()))
            .map(|t| if self.strip_glossaries { TermEntry { glossary: String::new(), ..t.clone() } } else { t.clone() })
            .collect()
    }

    fn with_glossaries(&self, entries: Vec<TermEntry>) -> Vec<TermEntry> {
        match &self.glossaries {
            Some(f) => f(self, entries),
            None => entries,
        }
    }

    fn find_term_meta(&self, expressions: &[&str]) -> Vec<TermMeta> {
        self.meta.iter().filter(|m| expressions.contains(&m.expression.as_str())).cloned().collect()
    }

    fn dictionaries_with_forms(&self) -> HashSet<String> {
        self.with_forms.clone()
    }

    fn unnumbered_dictionaries(&self) -> HashSet<String> {
        self.unnumbered.clone()
    }

    fn term_dictionary_titles(&self) -> Vec<String> {
        self.titles.clone()
    }

    fn find_kanji(&self, character: &str) -> Vec<KanjiEntry> {
        self.kanji.iter().filter(|k| k.character == character).cloned().collect()
    }

    fn find_kanji_meta(&self, _character: &str) -> Vec<TermMeta> {
        self.kanji_meta.clone()
    }

    fn find_terms_by_sequence(&self, dictionary: &str, sequences: &[i64]) -> Vec<TermEntry> {
        if !self.by_sequence {
            return Vec::new();
        }
        self.terms.iter().filter(|t| t.dictionary == dictionary && sequences.contains(&t.sequence)).cloned().collect()
    }

    fn find_terms_by_affix(&self, affix: &str, suffix: bool, limit: usize) -> Vec<TermEntry> {
        if self.affix_expression_only {
            return self.terms.iter().filter(|t| t.expression.starts_with(affix)).cloned().collect();
        }
        if !self.affix {
            return Vec::new();
        }
        let mut found: Vec<TermEntry> = self
            .terms
            .iter()
            .filter(|t| [&t.expression, &t.reading].iter().any(|s| if suffix { s.ends_with(affix) } else { s.starts_with(affix) }))
            .cloned()
            .collect();
        found.sort_by_key(|t| t.expression.chars().count());
        found.truncate(limit);
        found
    }

    fn find_keys(&self, affix: &str, suffix: bool, limit: usize, accepts: &dyn Fn(&str) -> bool) -> Vec<String> {
        if !self.keys {
            return Vec::new();
        }
        let mut keys: Vec<String> = Vec::new();
        for t in &self.terms {
            for k in [&t.expression, &t.reading] {
                if !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
        // Kotlin's sorted(): by UTF-16 units
        keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        keys.into_iter()
            .filter(|k| (if suffix { k.ends_with(affix) } else { k.starts_with(affix) }) && accepts(k))
            .take(limit)
            .collect()
    }

    fn find_keys_with(&self, text: &str, searched: &dyn Fn(&str) -> bool) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for t in self.terms.iter().filter(|t| searched(&t.dictionary)) {
            for k in [&t.expression, &t.reading] {
                if k.contains(text) && !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
        keys
    }

    fn find_terms_matching(&self, wildcard: &Wildcard, limit: usize) -> Vec<TermEntry> {
        if !self.affix {
            return Vec::new();
        }
        let mut found: Vec<TermEntry> = self.terms.iter().filter(|t| wildcard.matches(&t.expression) || wildcard.matches(&t.reading)).cloned().collect();
        found.sort_by_key(|t| t.expression.chars().count());
        found.truncate(limit);
        found
    }

    fn find_terms_by_meaning(&self, query: &str, limit: usize) -> Vec<(TermEntry, i32)> {
        self.meanings.as_ref().map(|f| f(query, limit)).unwrap_or_default()
    }

    fn meaning_word_counts(&self, words: &[&str]) -> IndexMap<String, i32> {
        self.counts.as_ref().map(|f| f(words)).unwrap_or_default()
    }

    fn existing_forms(&self, forms: &[&str]) -> HashSet<String> {
        if !self.existing {
            return HashSet::new();
        }
        forms.iter().filter(|f| self.terms.iter().any(|t| t.expression == **f || t.reading == **f)).map(|f| f.to_string()).collect()
    }
}

fn base_terms() -> Vec<TermEntry> {
    vec![
        term("食べる", "たべる", "v1"),
        term("食べ物", "たべもの", ""),
        term("書く", "かく", "v5"),
        term("書", "しょ", ""),
        term("勉強", "べんきょう", "vs"),
        term("猫", "ねこ", ""),
        term("ネコ", "ねこ", ""),
    ]
}

/// Kotlin's `store`: and the stores made `by store` take its meta and kanji
fn store() -> Fake {
    Fake {
        terms: base_terms(),
        meta: vec![meta("食べる", "[300]", "Freq", 2)],
        kanji: vec![kanji("書", "ショ", "か.く", "write", "Kanji")],
        affix: true,
        ..Default::default()
    }
}

/// A store as `object : DictionaryStore by store` with its own terms
fn by_store(terms: Vec<TermEntry>) -> Fake {
    Fake { terms, ..store() }
}

fn sort(dictionary: &str, ascending: bool) -> impl Fn() -> Option<FrequencySort> + Send + Sync + 'static {
    let sort = FrequencySort::new(dictionary, ascending);
    move || Some(sort.clone())
}

fn kinds(pairs: &[(&str, DictionaryKind)]) -> impl Fn() -> HashMap<String, DictionaryKind> + Send + Sync + 'static {
    let map: HashMap<String, DictionaryKind> = pairs.iter().map(|(t, k)| (t.to_string(), *k)).collect();
    move || map.clone()
}

fn options(options: DictionaryOptions) -> impl Fn() -> DictionaryOptions + Send + Sync + 'static {
    move || options.clone()
}

fn grouping(g: Grouping) -> impl Fn() -> Grouping + Send + Sync + 'static {
    move || g.clone()
}

fn expressions(terms: &[TermGroup]) -> Vec<&str> {
    terms.iter().map(|t| t.expression.as_str()).collect()
}

fn expression_set(terms: &[TermGroup]) -> HashSet<&str> {
    terms.iter().map(|t| t.expression.as_str()).collect()
}

fn set<'a>(items: &[&'a str]) -> HashSet<&'a str> {
    items.iter().copied().collect()
}

fn owned_set(items: &[&str]) -> HashSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// A store that can be searched by meaning: "eat", "water"
fn latin() -> Fake {
    let meanings_of = |query: &str| -> Vec<&'static str> {
        match meanings::words(query).join(" ").as_str() {
            "eat" => vec!["食べる"],
            "water" => vec!["勉強"],
            "taberu" | "neko" => vec!["書く"],
            _ => vec![],
        }
    };
    Fake {
        meanings: Some(Box::new(move |query, _| {
            meanings_of(query).into_iter().flat_map(|e| base_terms().into_iter().filter(move |t| t.expression == e)).map(|t| (t, 32)).collect()
        })),
        counts: Some(Box::new(|words| {
            words.iter().filter(|w| ["eat", "water", "taberu", "neko"].contains(w)).map(|w| (w.to_string(), 1)).collect()
        })),
        existing: true,
        ..store()
    }
}

fn titles() -> SectionTitles {
    SectionTitles {
        japanese: Box::new(|kana| format!("Japanese: {kana}")),
        meaning: "Meaning".to_string(),
        did_you_mean: Box::new(|spelling| format!("Did you mean {spelling}?")),
    }
}

fn sections(result: &LookupResult) -> Vec<(String, Vec<String>)> {
    result
        .sections
        .iter()
        .map(|s| {
            let end = result.sections.iter().find(|o| o.first > s.first).map_or(result.terms.len(), |o| o.first);
            (s.title.clone(), result.terms[s.first..end].iter().map(|t| t.expression.clone()).collect())
        })
        .collect()
}

fn section(title: &str, words: &[&str]) -> (String, Vec<String>) {
    (title.to_string(), strings(words))
}

/// A store with words written other ways in texts
fn variants() -> Fake {
    Fake {
        keys: true,
        ..by_store(vec![
            term("清掃", "せいそう", "vs"),
            term("株式会社", "かぶしきがいしゃ", ""),
            term("学校", "がっこう", ""),
            term("人々", "ひとびと", ""),
            term("こころ", "こころ", ""),
            term("ゴミ", "ゴミ", ""),
            term("凄い", "すごい", "adj-i"),
            term("Ｔシャツ", "ティーシャツ", ""),
            term("ＣＤ", "シーディー", ""),
            term("改竄", "かいざん", "vs"),
            term("改正", "かいせい", "vs"),
            term("膨大", "ぼうだい", ""),
            term("棒", "ぼう", ""),
            term("覚醒剤", "かくせいざい", ""),
            term("覚", "かく", ""),
            term("クソガキ", "くそがき", ""),
            term("死ぬ", "しぬ", "v5"),
            term("本", "ほん", ""),
            term("本屋", "ほんや", ""),
        ])
    }
}

fn first_term(translator: &Translator<&Fake>, text: &str) -> Option<TermGroup> {
    translator.look_up(text, 0).and_then(|r| r.terms.into_iter().next())
}

fn first_expression(translator: &Translator<&Fake>, text: &str) -> Option<String> {
    first_term(translator, text).map(|t| t.expression)
}

// ---- The tests --------------------------------------------------------------------------------

#[test]
fn text_written_other_ways_finds_its_word() {
    let store = variants();
    let translator = Translator::new(&store);
    let first = |text: &str| first_term(&translator, text).unwrap();
    assert_eq!("清掃", first("セーソーした").expression);
    assert_eq!("セーソーした", first("セーソーした").source);
    assert_eq!("せいそうした", first("セーソーした").transformed);
    assert_eq!("清掃", first("セ〜ソ〜").expression);
    assert_eq!("株式会社", first("㍿です").expression);
    assert_eq!("㍿", first("㍿です").source);
    assert_eq!("学校", first("ｶﾞｯｺｳ").expression);
    assert_eq!("ｶﾞｯｺｳ", first("ｶﾞｯｺｳ").source);
    assert_eq!("人々", first("人〻").expression);
    assert_eq!("人々", first("人人").expression);
    assert_eq!("こころ", first("こゝろ").expression);
    // As written, nothing transformed
    assert_eq!("学校", first("学校").transformed);
}

#[test]
fn a_lookup_until_a_selections_end_finds_no_longer_word() {
    let store = store();
    let translator = Translator::new(&store);
    // 食べ物 is the longest from 食; a selection of 食べ finds 食べる, not past it
    assert_eq!("食べ物", translator.look_up("食べ物を食べる", 0).unwrap().terms[0].expression);
    let selected = translator.look_up_with("食べ物を食べる", 0, true, 2).unwrap();
    assert_eq!("食べる", selected.terms[0].expression);
    assert_eq!(2, selected.end);
    assert!(selected.terms.iter().all(|t| t.expression != "食べ物"));
    // Past the text, as without
    assert_eq!("食べ物", translator.look_up_with("食べ物", 0, true, 10).unwrap().terms[0].expression);
}

#[test]
fn kana_in_the_other_script_and_emphasis() {
    let store = variants();
    let translator = Translator::new(&store);
    assert_eq!(Some("ゴミ".to_string()), first_expression(&translator, "ごみを"));
    let emphatic = translator.look_up("すっごーーい！", 0).unwrap();
    assert_eq!("凄い", emphatic.terms[0].expression);
    assert_eq!(6, emphatic.end);
}

#[test]
fn mixed_spellings_find_their_word() {
    let store = variants();
    let translator = Translator::new(&store);
    let tampered = translator.look_up("改ざんされた。", 0).unwrap();
    assert_eq!("改竄", tampered.terms[0].expression);
    assert_eq!(6, tampered.end);
    let found = translator.look_up("改ざん", 0).unwrap();
    let others: Vec<&str> = expressions(&found.terms).into_iter().filter(|e| *e != "改正" && *e != "改").collect();
    assert_eq!(vec!["改竄"], others);
    assert_eq!(Some("膨大".to_string()), first_expression(&translator, "ぼう大な"));
    assert_eq!(Some("覚醒剤".to_string()), first_expression(&translator, "覚せい剤を"));
    // Kana that aren't another kanji's
    assert_eq!(vec!["本"], expressions(&translator.look_up("本を読む", 0).unwrap().terms));
}

#[test]
fn censored_characters_find_their_word() {
    let store = variants();
    let translator = Translator::new(&store);
    let brat = translator.look_up("ク○ガキが", 0).unwrap();
    assert_eq!("クソガキ", brat.terms[0].expression);
    assert_eq!(4, brat.end);
    // Starting with one, and conjugated
    assert_eq!(Some("死ぬ".to_string()), first_expression(&translator, "○ねよ"));
}

#[test]
fn lookups_start_on_latin_letters_with_japanese_near() {
    let store = variants();
    let translator = Translator::new(&store);
    let shirt = translator.look_up("Tシャツを買った", 0).unwrap();
    assert_eq!("Ｔシャツ", shirt.terms[0].expression);
    assert_eq!(4, shirt.end);
    assert_eq!(Some("ＣＤ".to_string()), first_expression(&translator, "CDを"));
    // English text: nothing Japanese near, or no word there
    assert!(translator.look_up("Hello world", 0).is_none());
    assert!(translator.look_up("Helloです", 0).is_none());
}

#[test]
fn latin_text_is_searched_in_sections() {
    let store = latin();
    let translator = Translator::new(&store);
    let titles = titles();
    // By meaning
    assert_eq!(vec![section("Meaning", &["食べる"])], sections(&translator.look_up_latin("eat", None, true, &titles)));
    // Romaji read as kana, all of it a word; then what has it in its definitions
    assert_eq!(
        vec![section("Japanese: たべる", &["食べる"]), section("Meaning", &["書く"])],
        sections(&translator.look_up_latin("taberu", Some("たべる"), true, &titles))
    );
    // Nothing as typed: a spelling one letter away, by meaning and as romaji
    assert_eq!(vec![section("Did you mean water?", &["勉強"])], sections(&translator.look_up_latin("wter", None, true, &titles)));
    // tbaeru doesn't read as kana: a spelling by meaning first ("taberu" is in definitions here, as in Wadoku's)
    assert_eq!(
        vec![section("Did you mean taberu?", &["書く"]), section("Did you mean たべる?", &["食べる"])],
        sections(&translator.look_up_latin("tbaeru", None, true, &titles))
    );
    assert_eq!(vec![section("Did you mean taberu?", &["書く"])], sections(&translator.look_up_latin("tbaeru", None, false, &titles)));
    // Romaji that reads as kana but isn't a word: romaji one edit away first
    assert_eq!(
        vec![section("Did you mean たべもの?", &["食べ物"])],
        sections(&translator.look_up_latin("tabemonoo", Some("たべものお"), true, &titles))
    );
}

#[test]
fn a_common_japanese_word_comes_before_the_meaning_a_rare_one_after() {
    let store = latin();
    let translator = Translator::new(&store).with_frequency_sort(sort("Freq", true));
    let titles = titles();
    let headings = |r: LookupResult| r.sections.into_iter().map(|s| s.title).collect::<Vec<_>>();
    // 食べる is ranked 300
    assert_eq!(strings(&["Japanese: たべる", "Meaning"]), headings(translator.look_up_latin("taberu", Some("たべる"), true, &titles)));
    // 猫 has no rank
    assert_eq!(strings(&["Meaning", "Japanese: ねこ"]), headings(translator.look_up_latin("neko", Some("ねこ"), true, &titles)));
}

#[test]
fn a_word_no_definition_has_is_spelled_as_the_most_common_one_edit_away() {
    let counts = Fake {
        counts: Some(Box::new(|words| {
            [("water", 50), ("wader", 2), ("eat", 9)].into_iter().filter(|(w, _)| words.contains(w)).map(|(w, c)| (w.to_string(), c)).collect()
        })),
        ..store()
    };
    let translator = Translator::new(&counts);
    assert_eq!(Some("water".to_string()), translator.correct_meaning("wter"));
    assert_eq!(Some("eat water".to_string()), translator.correct_meaning("eat watr"));
    assert_eq!(None, translator.correct_meaning("eat"));
    // Too short to tell
    assert_eq!(None, translator.correct_meaning("wa"));
}

#[test]
fn a_word_several_dictionaries_agree_on_comes_before_one_that_fits_better_in_one() {
    let in_dictionary = |d: &str| TermEntry {
        dictionary: d.to_string(),
        ..term("食べる", "たべる", "v1")
    };
    let found = vec![
        (term("食う", "くう", "v5"), 32),
        (in_dictionary("A"), 48),
        (in_dictionary("B"), 48),
        (in_dictionary("C"), 64),
        // Too far off to agree
        (in_dictionary("D"), 200),
    ];
    let agreeing = Fake {
        meanings: Some(Box::new(move |_, _| found.clone())),
        ..store()
    };
    // 食べる: 48, and two more dictionaries about as good: as good as 16
    assert_eq!(vec!["食べる", "食う"], expressions(&Translator::new(&agreeing).look_up_meaning("eat").terms));
}

#[test]
fn a_result_has_the_kanji_of_its_word() {
    let store = store();
    let translator = Translator::new(&store);
    let result = translator.look_up("書いた", 0).unwrap();
    let write = result.terms.iter().find(|t| t.expression == "書く").unwrap();
    assert_eq!(vec!["書"], write.kanji.iter().map(|k| k.character.as_str()).collect::<Vec<_>>());
    let cat = translator.look_up("ねこ", 0).unwrap();
    assert!(cat.terms.iter().find(|t| t.expression == "ネコ").unwrap().kanji.is_empty());
}

#[test]
fn search_by_meaning_puts_the_best_fitting_first_then_the_more_common() {
    let meanings = Fake {
        meanings: Some(Box::new(|_, _| vec![(term("食事", "しょくじ", ""), 65), (term("食う", "くう", "v5"), 32), (term("食べる", "たべる", "v1"), 32)])),
        ..store()
    };
    let result = Translator::new(&meanings).with_frequency_sort(sort("Freq", true)).look_up_meaning("eat");
    // 食べる and 食う fit as well; 食べる is the more common
    assert_eq!(vec!["食べる", "食う", "食事"], expressions(&result.terms));
    assert_eq!((0, 3), (result.start, result.end));
}

#[test]
fn a_word_found_by_meaning_has_its_other_entries_folded() {
    let roof_entry = |dictionary: &str, glossary: &str, reading: &str, priority: i32| entry("屋根", reading, "", "", 0, &format!("[\"{glossary}\"]"), 0, "", dictionary, priority);
    let german = roof_entry("JMdict German", "Dach", "やね", 2);
    let found = german.clone();
    let roof = Fake {
        meanings: Some(Box::new(move |_, _| vec![(found.clone(), 32)])),
        ..by_store(vec![
            roof_entry("Jitendex", "roof", "やね", 1),
            german,
            roof_entry("JMdict German", "Bedachung", "やね", 2),
            // Another word written the same
            roof_entry("Jitendex", "roofer", "やねや", 1),
            roof_entry("JMnedict", "Yane (surname)", "やね", 1),
        ])
    };
    let names = [("JMnedict", DictionaryKind::Names)];
    let terms = Translator::new(&roof).with_kinds(kinds(&names)).look_up_meaning("dach").terms;
    assert_eq!(1, terms.len());
    let term = &terms[0];
    let glossaries = |entries: &[TermEntry]| entries.iter().map(|e| e.glossary.clone()).collect::<Vec<_>>();
    // What the meaning was found in, then the rest of the word's entry, by dictionary priority
    assert_eq!(strings(&["[\"Dach\"]"]), glossaries(&term.entries));
    assert_eq!(strings(&["[\"roof\"]", "[\"Bedachung\"]"]), glossaries(&term.more));
    assert_eq!(strings(&["[\"Dach\"]", "[\"roof\"]", "[\"Bedachung\"]"]), glossaries(&term.full().entries));
    // Not for a lookup of the word itself, which has them all anyway
    assert!(Translator::new(&roof).with_kinds(kinds(&names)).look_up("屋根", 0).unwrap().terms.iter().all(|t| t.more.is_empty()));
}

#[test]
fn wildcard_search_finds_words_starting_with_the_text() {
    let store = store();
    let translator = Translator::new(&store);
    let result = translator.look_up_wildcard("食べ", false);
    assert_eq!(set(&["食べる", "食べ物"]), expression_set(&result.terms));
    assert!(result.terms.iter().all(|t| t.source == "食べ" && t.inflections.is_empty()));
    assert_eq!((0, 2), (result.start, result.end));
    // By reading too
    assert_eq!(set(&["猫", "ネコ"]), expression_set(&translator.look_up_wildcard("ね", false).terms));
}

#[test]
fn wildcard_search_finds_words_ending_with_the_text_as_written() {
    let store = store();
    let translator = Translator::new(&store);
    assert_eq!(vec!["書く"], expressions(&translator.look_up_wildcard("く", true).terms));
    // Not deinflected: 食べた doesn't end in る
    assert!(translator.look_up_wildcard("べた", true).terms.is_empty());
}

#[test]
fn a_search_shows_the_words_its_text_is_the_start_of_first() {
    let store = store();
    let translator = Translator::new(&store);
    // 食べ: 食べる (its stem, the result) and, starting with it, 食べ物
    let result = translator.look_up_completing("食べ", 0, |typed, itself| format!("Starting with {typed} {itself}")).unwrap();
    assert_eq!(vec!["食べる", "食べ物"], expressions(&result.terms));
    let tiles = |first: usize, title: &str, count: i32, results: Vec<usize>| ResultSection {
        count,
        results,
        ..ResultSection::new(first, title)
    };
    let shown = |count: i32| ResultSection {
        count,
        tiles: false,
        ..ResultSection::new(0, "")
    };
    assert_eq!(vec![tiles(1, "Starting with 食べ true", 1, vec![0]), shown(1)], result.sections);
    let typed = |typed: &str, _: bool| typed.to_string();
    // A word with nothing more found: no sections
    assert!(translator.look_up_completing("食べ物", 0, typed).unwrap().sections.is_empty());
    // One kanji is enough, one kana isn't; a sentence is no word's start
    let kanji = translator.look_up_completing("書", 0, typed).unwrap();
    assert_eq!(vec!["書", "書く"], expressions(&kanji.terms));
    assert_eq!(2, kanji.sections.len());
    // 書 is a word too, a tile of its own among them
    assert_eq!(vec![0], kanji.sections[0].results);
    assert!(translator.look_up_completing("ね", 0, typed).is_none_or(|r| r.sections.is_empty()));
    assert!(translator.look_up_completing("猫は食べ物を食べるか", 0, typed).unwrap().sections.is_empty());
    // The start of a word that isn't one yet: what it finds, and the word
    let start = translator.look_up_completing("たべも", 0, typed).unwrap();
    assert_eq!(vec!["食べる", "食べ物"], expressions(&start.terms));
    assert_eq!(vec![tiles(1, "たべも", 1, vec![]), shown(1)], start.sections);
}

#[test]
fn finds_the_words_a_word_starts_ends_or_is_inside() {
    let store = by_store(vec![
        term("勉強", "べんきょう", "vs"),
        term("勉強会", "べんきょうかい", ""),
        scored("勉強家", "べんきょうか", "", 5),
        term("不勉強", "ふべんきょう", ""),
        term("猛勉強", "もうべんきょう", ""),
        term("不勉強者", "ふべんきょうしゃ", ""),
        term("勉強勉強", "べんきょうべんきょう", ""),
        term("試験勉強会", "しけんべんきょうかい", ""),
        term("勉", "べん", ""),
    ]);
    let words = Translator::new(&store).words_with("勉強", 2);
    let names = |h: &[Headword]| h.iter().map(|h| h.expression.clone()).collect::<Vec<_>>();
    let name_set = |h: &[Headword]| h.iter().map(|h| h.expression.clone()).collect::<HashSet<_>>();
    // The commonest first (★, then the one with the most to say), one more than asked for when there are more; not the word itself
    assert_eq!(strings(&["勉強家", "勉強勉強", "勉強会"]), names(&words.starting));
    assert_eq!("べんきょうか", words.starting[0].reading);
    // A word once, where it's first: 勉強勉強 starts with it and ends with it
    assert_eq!(owned_set(&["不勉強", "猛勉強"]), name_set(&words.ending));
    // Neither at the start nor the end
    assert_eq!(owned_set(&["不勉強者", "試験勉強会"]), name_set(&words.inside));
    // As written, not by reading
    assert!(Translator::new(&store).words_with("ふべん", 5).starting.is_empty());
    // Nothing for one kana, which too many words have
    assert!(Translator::new(&store).words_with("べ", 5).starting.is_empty());
    assert_eq!(2, Translator::new(&store).words_with("勉", 1).starting.len());
}

#[test]
fn a_kanjis_words_are_read_as_most_lists_have_them() {
    // "All" ranks every reading of 今日 as one; "Read" only has the one it's read by, whose average is worse for it
    let store = Fake {
        expression_only: true,
        meta: vec![
            meta("今日", r#"[{"reading":"こんにち","frequency":94}]"#, "All", 2),
            meta("今日", r#"[{"reading":"きょう","frequency":94}]"#, "All", 2),
            meta("今日", r#"[{"reading":"きょう","frequency":122}]"#, "Read", 3),
            meta("今日", r#"[{"reading":"こんにち","frequency":{"value":22054,"displayValue":"22054㋕"}}]"#, "Read", 3),
        ],
        ..by_store(vec![scored("今日", "こんにち", "", 2), scored("今日", "きょう", "", 1)])
    };
    let average = FrequencySort { average: true, ..FrequencySort::of(strings(&["All", "Read"]), true) };
    let words = Translator::new(&store).with_frequency_sort(move || Some(average.clone())).common_words_with("日", 5);
    assert_eq!(vec![("今日", "きょう")], words.iter().map(|h| (h.expression.as_str(), h.reading.as_str())).collect::<Vec<_>>());
}

#[test]
fn a_words_readings_sort_by_how_common_the_lists_have_them_together() {
    let store = || Fake {
        expression_only: true,
        meta: vec![
            // "All" ranks every reading of 今日 as one; "Read" only has the one it's read by
            meta("今日", r#"[{"reading":"こんにち","frequency":94}]"#, "All", 2),
            meta("今日", r#"[{"reading":"きょう","frequency":94}]"#, "All", 2),
            meta("今日", r#"[{"reading":"きょう","frequency":122}]"#, "Read", 3),
            meta("今日", r#"[{"reading":"こんにち","frequency":{"value":22054,"displayValue":"22054㋕"}}]"#, "Read", 3),
            // More lists have げに, but as a rare one
            meta("実に", r#"[{"reading":"じつに","frequency":1772}]"#, "Read", 3),
            meta("実に", r#"[{"reading":"げに","frequency":95724}]"#, "All", 2),
            meta("実に", r#"[{"reading":"げに","frequency":67621}]"#, "Third", 4),
        ],
        ..by_store(vec![
            scored("今日", "こんにち", "", 2),
            scored("今日", "きょう", "", 1),
            scored("実に", "げに", "", 2),
            scored("実に", "じつに", "", 1),
        ])
    };
    let readings = |word: &str, sort: FrequencySort| -> Vec<String> {
        let found = Translator::new(store()).with_frequency_sort(move || Some(sort.clone())).look_up(word, 0).unwrap();
        found.terms.into_iter().map(|t| t.reading).collect()
    };
    let average = FrequencySort { average: true, ..FrequencySort::of(strings(&["All", "Read", "Third"]), true) };
    assert_eq!(strings(&["きょう", "こんにち"]), readings("今日", average.clone()));
    assert_eq!(strings(&["じつに", "げに"]), readings("実に", average));
    // By one list, as that list has them
    assert_eq!(strings(&["こんにち", "きょう"]), readings("今日", FrequencySort::new("All", true)));
}

#[test]
fn finds_a_kanjis_commonest_words() {
    let store = Fake {
        expression_only: true,
        meta: vec![
            meta("損害", r#"[{"reading":"そんがい","frequency":800}]"#, "Freq", 2),
            meta("欠損", "[3000]", "Freq", 2),
            meta("損得勘定", "[20000]", "Freq", 2),
            meta("損傷", "[9000]", "Freq", 2),
            meta("損傷", "[2000]", "Other", 3),
        ],
        ..by_store(vec![
            term("損", "そん", ""),
            term("損傷", "そんしょう", ""),
            term("損害", "そんがい", ""),
            term("損害", "そこない", ""),
            term("大損", "おおぞん", ""),
            term("欠損", "けっそん", ""),
            term("損得勘定", "そんとくかんじょう", ""),
        ])
    };
    let translator = Translator::new(&store).with_frequency_sort(sort("Freq", true));
    let names = |h: Vec<Headword>| h.into_iter().map(|h| h.expression).collect::<Vec<_>>();
    // Those it starts and those it ends as one list, the commonest first by the frequency list, each once; not the kanji itself
    assert_eq!(strings(&["損害", "欠損", "損傷", "損得勘定", "大損"]), names(translator.common_words_with("損", 10)));
    assert_eq!("そんがい", translator.common_words_with("損", 10)[0].reading);
    assert_eq!(strings(&["損害", "欠損"]), names(translator.common_words_with("損", 2)));

    // A few at a time, from where the last ones ended
    let words = translator.all_words_with("損");
    let next = |from: usize| {
        let (terms, next) = translator.next_of_words(&words, from, 2);
        (terms.into_iter().map(|t| t.expression).collect::<Vec<_>>(), next)
    };
    assert_eq!((strings(&["損害", "欠損"]), 2), next(0));
    assert_eq!((strings(&["大損"]), 5), next(4));
    assert_eq!((Vec::new(), 5), next(5));

    // Words alone: by the best rank of any reading, the unranked after them as they were; as they were without a frequency list
    assert_eq!(strings(&["損害", "欠損", "損傷", "大損", "損"]), translator.commonest_first(&strings(&["大損", "損傷", "損", "欠損", "損害"])));
    assert_eq!(strings(&["大損", "損傷", "欠損"]), Translator::new(&store).commonest_first(&strings(&["大損", "損傷", "欠損"])));
    // Occurrence counts: the highest first
    assert_eq!(
        strings(&["損得勘定", "損傷", "欠損"]),
        Translator::new(&store).with_frequency_sort(sort("Freq", false)).commonest_first(&strings(&["欠損", "損傷", "損得勘定"]))
    );
}

#[test]
fn finds_all_of_a_kanjis_words_wherever_they_have_it() {
    let in_dictionary = |mut t: TermEntry, dictionary: &str| {
        t.dictionary = dictionary.to_string();
        t
    };
    let store = Fake {
        titles: strings(&["Test", "Names"]),
        meta: vec![meta("無人島", "[900]", "Freq", 2), meta("人間", "[100]", "Freq", 2)],
        ..by_store(vec![
            term("人", "ひと", ""),
            term("外国人登録", "がいこくじんとうろく", ""),
            term("無人島", "むじんとう", ""),
            term("大人", "おとな", ""),
            term("人間", "にんげん", ""),
            term("犬", "いぬ", ""),
            in_dictionary(term("人見", "ひとみ", ""), "Names"),
        ])
    };
    let kinds_of = [("Names", DictionaryKind::Names)];
    let translator = Translator::new(&store).with_frequency_sort(sort("Freq", true)).with_kinds(kinds(&kinds_of));
    // The ranked first, then the shortest; neither the kanji itself nor names
    assert_eq!(strings(&["人間", "無人島", "大人", "外国人登録"]), translator.all_words_with("人"));
    assert!(translator.all_words_with("猫").is_empty());
    // Names where there's nothing else
    let names = Fake { titles: strings(&["Names"]), ..by_store(vec![in_dictionary(term("人見", "ひとみ", ""), "Names")]) };
    assert_eq!(strings(&["人見"]), Translator::new(&names).with_kinds(kinds(&kinds_of)).all_words_with("人"));
}

#[test]
fn the_lists_average_is_the_harmonic_mean_of_their_ranks() {
    let store = Fake {
        meta: vec![
            // 大事: 100 and 10000, 198 on average; 大切: 300 in both; 大分: only B's 150; 大工: in neither
            meta("大事", "[100]", "A", 2),
            meta("大事", "[10000]", "B", 3),
            meta("大切", "[300]", "A", 2),
            meta("大切", "[300]", "B", 3),
            meta("大分", "[150]", "B", 3),
            // Each list's lowest value counts, whatever the reading, for words alone
            meta("大切", r#"[{"reading":"たいせつ","frequency":{"value":5000,"displayValue":"5000㋕"}}]"#, "A", 2),
        ],
        ..store()
    };
    let words = strings(&["大工", "大切", "大分", "大事"]);
    // By A alone, 大分 and 大工 unranked, as they were
    assert_eq!(strings(&["大事", "大切", "大工", "大分"]), Translator::new(&store).with_frequency_sort(sort("A", true)).commonest_first(&words));
    let average = FrequencySort {
        average: true,
        ..FrequencySort::of(strings(&["A", "B"]), true)
    };
    let a = average.clone();
    assert_eq!(strings(&["大分", "大事", "大切", "大工"]), Translator::new(&store).with_frequency_sort(move || Some(a.clone())).commonest_first(&words));
    assert_eq!(Some(198), average.rank(&store.find_term_meta(&["大事"]), None, false));
    assert_eq!(None, average.rank(&store.find_term_meta(&["大工"]), None, false));
}

#[test]
fn word_lists_go_by_their_spellings_ranks_not_those_in_kana() {
    let store = Fake {
        meta: vec![
            // 上手い: 3055 as written, 740㋕ as うまい; 上がる: 900
            meta("上手い", r#"[{"reading":"うまい","frequency":3055}]"#, "A", 2),
            meta("上手い", r#"[{"reading":"うまい","frequency":{"value":740,"displayValue":"740㋕"}}]"#, "A", 2),
            meta("上がる", "[900]", "A", 2),
        ],
        ..store()
    };
    let words = strings(&["上手い", "上がる"]);
    assert_eq!(strings(&["上がる", "上手い"]), Translator::new(&store).with_frequency_sort(sort("A", true)).commonest_first(&words));
    // Counting those in kana too, as you can choose
    let kana = FrequencySort {
        kana_in_word_lists: true,
        ..FrequencySort::of(strings(&["A"]), true)
    };
    assert_eq!(strings(&["上手い", "上がる"]), Translator::new(&store).with_frequency_sort(move || Some(kana.clone())).commonest_first(&words));
    let meta = store.find_term_meta(&["上手い"]);
    assert_eq!(Some(3055), FrequencySort::new("A", true).rank(&meta, Some("うまい"), true));
    assert_eq!(Some(740), FrequencySort::new("A", true).rank(&meta, Some("うまい"), false));
    // Text with kanji is that spelling; text in kana the word in kana too
    assert!(FrequencySort::written("上手い"));
    assert!(!FrequencySort::written("うまい"));
}

#[test]
fn results_sort_by_the_lists_average() {
    let average = |lists: &[&str]| FrequencySort {
        average: true,
        ..FrequencySort::of(strings(lists), true)
    };
    // にち: Ranks 100; ひ: Ranks 900 and Counts 7000 (a list of counts, not averaged here, so 900); か: Counts only
    assert_eq!(strings(&["にち", "ひ", "か"]), readings(Some(average(&["Ranks"]))));
    // Both averaged as ranks: か 50, にち 100, ひ 2/(1/900 + 1/7000) = 1594
    assert_eq!(strings(&["か", "にち", "ひ"]), readings(Some(average(&["Ranks", "Counts"]))));
}

#[test]
fn the_commonest_completions_come_first() {
    // Without a frequency list, by score (★), then by how much a word's definitions say, then the shortest; with one, by its ranks
    let store = Fake {
        expression_only: true,
        affix_expression_only: true,
        meta: vec![meta("十年", "[50]", "Freq", 2), meta("十字架", "[9000]", "Freq", 2)],
        ..by_store(vec![
            term("十", "じゅう", ""),
            scored("十字架", "じゅうじか", "", 200),
            scored("十年", "じゅうねん", "", 0),
            scored("十一", "じゅういち", "", 200),
            TermEntry {
                glossary: r#"["enough", "sufficient", "plenty"]"#.to_string(),
                ..scored("十分", "じゅうぶん", "", 200)
            },
        ])
    };
    let completions = |translator: Translator<&Fake>| {
        let r = translator.look_up_completing("十", 0, |typed, _| typed.to_string()).unwrap();
        let skip = r.sections.last().unwrap().count as usize;
        r.terms.into_iter().skip(skip).map(|t| t.expression).collect::<Vec<_>>()
    };
    // 十分 says more than 十一, both ★
    assert_eq!(strings(&["十分", "十字架", "十一", "十年"]), completions(Translator::new(&store)));
    assert_eq!(strings(&["十年", "十字架", "十分", "十一"]), completions(Translator::new(&store).with_frequency_sort(sort("Freq", true))));
}

#[test]
fn a_link_to_a_word_finds_just_that_word() {
    let store = store();
    let translator = Translator::new(&store);
    assert_eq!(vec!["猫"], expressions(&translator.look_up_word("猫", Some("ねこ")).unwrap().terms));
    assert_eq!(vec!["食べる"], expressions(&translator.look_up_word("食べる", None).unwrap().terms));
    // A word no dictionary has any more: what a lookup of it finds
    assert_eq!(vec!["書く", "書"], expressions(&translator.look_up_word("書く", Some("しょく")).unwrap().terms));
}

#[test]
fn wildcards_stand_for_any_characters_or_one() {
    let matches = |query: &str, texts: &[&str]| texts.iter().map(|t| Wildcard::parse(query).unwrap().matches(t)).collect::<Vec<_>>();
    // * any number, ? exactly one, in either width
    assert_eq!(vec![true, true, false], matches("食べ*", &["食べ", "食べ物", "食う"]));
    assert_eq!(vec![true, false], matches("＊べる", &["食べる", "食べた"]));
    assert_eq!(vec![true, true, false], matches("*感謝*", &["感謝", "大感謝祭", "感激"]));
    assert_eq!(vec![true, true, false, false], matches("食?る", &["食べる", "食える", "食る", "食べさせる"]));
    assert_eq!(vec![false, true], matches("食？", &["食", "食う"]));
    // ** one or more, *** two or more
    assert_eq!(vec![false, true, true], matches("食**", &["食", "食う", "食べる"]));
    assert_eq!(vec![false, true], matches("食***", &["食う", "食べる"]));
    // A character beyond 16 bits is one
    assert_eq!(vec![true], matches("?る", &["𠮟る"]));
    assert!(Wildcard::parse("食べる").is_none());
}

#[test]
fn a_wildcard_search_spans_its_longest_text() {
    let wildcard = Wildcard::parse("?べ*物").unwrap();
    assert_eq!("", wildcard.prefix());
    assert_eq!("物", wildcard.suffix());
    assert_eq!("べ", wildcard.literal());
    assert_eq!(1, wildcard.start());
    assert!(Wildcard::parse("食べ*").unwrap().prefix_only());
    assert!(Wildcard::parse("*べる").unwrap().suffix_only());
    assert!(!Wildcard::parse("*べ*").unwrap().suffix_only());
    assert_eq!("", Wildcard::parse("*").unwrap().literal());
}

#[test]
fn question_marks_are_no_wildcards_in_text_from_another_app() {
    assert!(Wildcard::parse_with("本当？", false).is_none());
    assert_eq!(Some("本当*".to_string()), Wildcard::parse_with("本当*", false).map(|w| w.query));
    assert!(!Wildcard::parse_with("本当*？", false).unwrap().matches("本当です"));
}

#[test]
fn wildcard_search_finds_words_with_the_text_anywhere() {
    let store = store();
    let translator = Translator::new(&store);
    // 勉強 by its reading, べんきょう
    let result = translator.look_up_wildcard_pattern(&Wildcard::parse("*べ*").unwrap());
    assert_eq!(set(&["食べる", "食べ物", "勉強"]), expression_set(&result.terms));
    // The shortest match first: べんきょう is longer than 食べる and 食べ物
    assert_eq!("勉強", result.terms.last().unwrap().expression);
    assert!(result.terms.iter().all(|t| t.source == "べ"));
    assert_eq!((0, 1), (result.start, result.end));
    // One character for each ?, by reading too
    assert_eq!(set(&["猫", "ネコ"]), expression_set(&translator.look_up_wildcard_pattern(&Wildcard::parse("ね?").unwrap()).terms));
    assert_eq!(vec!["書く"], expressions(&translator.look_up_wildcard_pattern(&Wildcard::parse("?く").unwrap()).terms));
    // At either end only, as before
    assert_eq!(set(&["食べる", "食べ物"]), expression_set(&translator.look_up_wildcard_pattern(&Wildcard::parse("食べ＊").unwrap()).terms));
}

#[test]
fn finds_the_dictionary_form_of_a_conjugated_verb() {
    let store = store();
    let result = Translator::new(&store).look_up("ケーキを食べさせられた。", 4).unwrap();
    let first = &result.terms[0];
    assert_eq!("食べる", first.expression);
    assert_eq!("食べさせられた", first.source);
    assert_eq!(strings(&["causative", "potential or passive", "-た"]), first.inflections);
    assert_eq!((4, 11), (result.start, result.end));
    assert_eq!(1, first.meta.len());
    assert_eq!(Some("300".to_string()), yomitan::frequency(&first.meta[0], Some(&first.reading)).map(|f| f.display));
}

/// Two readings of 日 and a kanji frequency, with a rank list (Ranks) and a count list (Counts).
fn sort_store() -> Fake {
    Fake {
        terms: vec![scored("日", "ひ", "", 5), term("日", "にち", ""), term("日", "か", "")],
        meta: vec![
            meta("日", r#"[{"reading":"にち","frequency":100}]"#, "Ranks", 2),
            meta("日", r#"[{"reading":"ひ","frequency":900}]"#, "Ranks", 2),
            meta("日", r#"[{"reading":"か","frequency":50}]"#, "Counts", 3),
            meta("日", r#"[{"reading":"ひ","frequency":7000}]"#, "Counts", 3),
        ],
        kanji: vec![kanji("日", "ニチ", "ひ", "day", "Kanji")],
        kanji_meta: vec![meta("日", "[12]", "Ranks", 2)],
        ..Default::default()
    }
}

fn readings(sort: Option<FrequencySort>) -> Vec<String> {
    let store = sort_store();
    Translator::new(&store).with_frequency_sort(move || sort.clone()).look_up("日", 0).unwrap().terms.into_iter().map(|t| t.reading).collect()
}

#[test]
fn sorts_by_the_chosen_frequency_dictionary_like_yomitan() {
    // Lowest rank first; without a value, last.
    assert_eq!(strings(&["にち", "ひ", "か"]), readings(Some(FrequencySort::new("Ranks", true))));
    // Highest count first; without a value, after those with one.
    assert_eq!(strings(&["ひ", "か", "にち"]), readings(Some(FrequencySort::new("Counts", false))));
    // Without a frequency dictionary: score, then as found.
    assert_eq!("ひ", readings(None)[0]);
}

#[test]
fn gives_kanji_their_frequencies() {
    let store = sort_store();
    let kanji = Translator::new(&store).look_up("日", 0).unwrap().kanji;
    assert_eq!(1, kanji.len());
    assert_eq!(vec![("Ranks".to_string(), Frequency::new(Some(12), "12"))], kanji[0].frequencies);
}

#[test]
fn prefers_the_longest_match() {
    let store = store();
    assert_eq!("食べ物", Translator::new(&store).look_up("食べ物が好き", 0).unwrap().terms[0].expression);
}

#[test]
fn only_deinflects_to_words_of_the_right_type() {
    let store = store();
    // 書かれた can be 書く (godan) but must not end up at the noun 書.
    let result = Translator::new(&store).look_up("書かれた", 0).unwrap();
    assert_eq!("書く", result.terms[0].expression);
    assert!(result.terms.iter().all(|t| !(t.expression == "書" && !t.inflections.is_empty())));
    assert_eq!(1, result.kanji.len());
    assert_eq!(strings(&["write"]), result.kanji[0].meanings);
}

#[test]
fn matches_readings_and_katakana() {
    let store = store();
    let translator = Translator::new(&store);
    assert_eq!("食べる", translator.look_up("たべた", 0).unwrap().terms[0].expression);
    let cat = translator.look_up("ネコ", 0).unwrap();
    assert_eq!(set(&["ネコ", "猫"]), expression_set(&cat.terms));
    assert_eq!("ネコ", cat.terms[0].expression); // as written first
}

#[test]
fn suru_nouns_match_their_suru_forms() {
    let store = store();
    let result = Translator::new(&store).look_up("勉強しました。", 0).unwrap();
    assert_eq!("勉強", result.terms[0].expression);
    assert_eq!("勉強しました", result.terms[0].source);
}

#[test]
fn ignores_non_japanese_text() {
    let store = store();
    let translator = Translator::new(&store);
    assert!(translator.look_up("Hello 猫", 0).is_none());
    assert!(translator.look_up("「猫」", 0).is_none());
    assert_eq!("猫", translator.look_up("「猫」", 1).unwrap().terms[0].expression);
}

/// A JMdict-like main dictionary (JM) whose entries share a sequence number per word, and
/// another one (Other) without sequences.
fn grouping_store() -> Fake {
    let e = |expression: &str, reading: &str, gloss: &str, dictionary: &str, priority: i32, sequence: i64| {
        entry(expression, reading, "", "v1", 0, &format!("[\"{gloss}\"]"), sequence, "", dictionary, priority)
    };
    Fake {
        terms: vec![
            e("見る", "みる", "to see", "JM", 1, 100),
            e("観る", "みる", "to see", "JM", 1, 100),
            e("診る", "みる", "to examine", "JM", 1, 101),
            e("見る", "みる", "to look", "Other", 2, -1),
            e("観る", "みる", "to watch", "Other", 2, -1),
            TermEntry {
                rules: String::new(),
                ..e("日", "ひ", "sun", "JM", 1, 200)
            },
            TermEntry {
                rules: String::new(),
                ..e("日", "にち", "day", "JM", 1, 201)
            },
        ],
        by_sequence: true,
        titles: strings(&["JM", "Other"]),
        ..Default::default()
    }
}

fn look_up_grouped(store: &Fake, text: &str, g: Grouping) -> Vec<TermGroup> {
    Translator::new(store).with_grouping(grouping(g)).look_up(text, 0).unwrap().terms
}

fn glosses(term: &TermGroup) -> Vec<(String, Vec<usize>)> {
    term.definitions()
        .into_iter()
        .map(|d| {
            let g = d.entry.glossary.strip_prefix("[\"").and_then(|g| g.strip_suffix("\"]")).unwrap_or(&d.entry.glossary).to_string();
            (g, d.headword_indices)
        })
        .collect()
}

fn gloss(text: &str, indices: &[usize]) -> (String, Vec<usize>) {
    (text.to_string(), indices.to_vec())
}

fn spelled(terms: &[TermGroup]) -> Vec<(String, Option<String>)> {
    terms.iter().map(|t| (t.expression.clone(), t.spelling_of.as_ref().map(|h| h.expression.clone()))).collect()
}

fn word(expression: &str, of: Option<&str>) -> (String, Option<String>) {
    (expression.to_string(), of.map(str::to_string))
}

fn reading_list(term: &TermGroup) -> Vec<String> {
    term.headwords.iter().map(|h| h.reading.clone()).collect()
}

#[test]
fn groups_as_yomitans_result_grouping_modes() {
    let store = grouping_store();
    // Term-reading pairs (the default): both dictionaries' 見る together, then its spelling 観る's
    let grouped = look_up_grouped(&store, "見る", Grouping::new("group"));
    assert_eq!(vec![word("見る", None), word("観る", Some("見る"))], spelled(&grouped));
    assert_eq!(vec![gloss("to see", &[0]), gloss("to look", &[0])], glosses(&grouped[0]));
    // No grouping: each definition its own entry
    assert_eq!(2, look_up_grouped(&store, "見る", Grouping::new("split")).iter().filter(|t| t.spelling_of.is_none()).count());
    // By term: 日's readings together, as two headwords
    let day = look_up_grouped(&store, "日", Grouping::new("term"));
    assert_eq!(1, day.len());
    assert_eq!(strings(&["ひ", "にち"]), reading_list(&day[0]));
    assert_eq!(vec![gloss("sun", &[0]), gloss("day", &[1])], glosses(&day[0]));
    assert_eq!(2, look_up_grouped(&store, "日", Grouping::new("group")).len());
}

#[test]
fn groups_related_terms_by_the_main_dictionarys_sequences() {
    let store = grouping_store();
    // 観る shares 見る's sequence: a related headword; its identical definition comes once, for both.
    // Other's 見る joins by headword; its 観る only comes from a secondary search.
    let related = look_up_grouped(&store, "見る", Grouping::full("merge", "JM", &["Other"]));
    assert_eq!(1, related.len());
    assert_eq!(
        vec![("見る".to_string(), true), ("観る".to_string(), false)],
        related[0].headwords.iter().map(|h| (h.expression.clone(), h.primary)).collect::<Vec<_>>()
    );
    assert_eq!(vec![gloss("to see", &[0, 1]), gloss("to look", &[0]), gloss("to watch", &[1])], glosses(&related[0]));
    let no_secondary = look_up_grouped(&store, "見る", Grouping::with_main("merge", "JM"));
    assert_eq!(1, no_secondary.len());
    assert_eq!(vec![gloss("to see", &[0, 1]), gloss("to look", &[0])], glosses(&no_secondary[0]));
    // Without a main dictionary, it groups term-reading pairs
    let pairs = look_up_grouped(&store, "見る", Grouping::new("merge"));
    assert_eq!(1, pairs.len());
    assert_eq!(strings(&["見る"]), pairs[0].headwords.iter().map(|h| h.expression.clone()).collect::<Vec<_>>());
}

#[test]
fn an_entry_without_a_reading_joins_its_word() {
    // Bunpro gives ざるを得ない its term as its reading, and 余り none; 生's two readings are two words in JM, 以下's one
    let e = |expression: &str, reading: &str, gloss: &str, dictionary: &str, sequence: i64, score: i32| {
        entry(expression, reading, "", "", score, &format!("[\"{gloss}\"]"), sequence, "", dictionary, if dictionary == "JM" { 1 } else { 2 })
    };
    let store = Fake {
        terms: vec![
            e("ざるを得ない", "ざるをえない", "cannot help but", "JM", 300, 0),
            e("ざるを得ない", "ざるを得ない", "have no choice but", "Bunpro", -1, 0),
            e("余り", "あまり", "remainder", "JM", 301, 0),
            e("余り", "余り", "not very", "Bunpro", -1, 0),
            e("生", "なま", "raw", "JM", 302, 0),
            e("生", "せい", "life", "JM", 303, 0),
            e("生", "生", "a grammar point", "Bunpro", -1, 0),
            e("以下", "いげ", "below (rare)", "JM", 304, 0),
            e("以下", "いか", "below", "JM", 304, 1),
            e("以下", "以下", "below or less", "Bunpro", -1, 0),
        ],
        by_sequence: true,
        ..Default::default()
    };
    let reading_set = |terms: &[TermGroup]| terms.iter().map(|t| t.reading.clone()).collect::<HashSet<_>>();
    for g in [Grouping::new("group"), Grouping::with_main("merge", "JM")] {
        let words = look_up_grouped(&store, "ざるを得ない", g.clone());
        assert_eq!(1, words.len());
        assert_eq!(vec![Headword::new("ざるを得ない", "ざるをえない")], words[0].headwords);
        assert_eq!(vec![gloss("cannot help but", &[0]), gloss("have no choice but", &[0])], glosses(&words[0]));
        let rest = look_up_grouped(&store, "余り", g.clone());
        assert_eq!(1, rest.len());
        assert_eq!(strings(&["remainder", "not very"]), glosses(&rest[0]).into_iter().map(|g| g.0).collect::<Vec<_>>());
        // Which of 生's words Bunpro's is can't be told: a result of its own
        assert_eq!(owned_set(&["なま", "せい", "生"]), reading_set(&look_up_grouped(&store, "生", g.clone())));
        // Readings of one word: the one scored highest (related terms, both are the result's headwords)
        let below: Vec<TermGroup> = look_up_grouped(&store, "以下", g.clone())
            .into_iter()
            .filter(|t| glosses(t).iter().any(|g| g.0 == "below or less"))
            .collect();
        assert_eq!(1, below.len());
        let expected = if g.mode == "merge" { owned_set(&["いか", "いげ"]) } else { owned_set(&["いか"]) };
        assert_eq!(expected, below[0].headwords.iter().map(|h| h.reading.clone()).collect::<HashSet<_>>());
    }
    // By term, 生's Bunpro entry stays a headword of its own, ざるを得ない's doesn't
    let raw = look_up_grouped(&store, "生", Grouping::new("term"));
    assert_eq!(1, raw.len());
    assert_eq!(strings(&["なま", "せい", "生"]), reading_list(&raw[0]));
    let must = look_up_grouped(&store, "ざるを得ない", Grouping::new("term"));
    assert_eq!(1, must.len());
    assert_eq!(strings(&["ざるをえない"]), reading_list(&must[0]));
}

#[test]
fn other_spellings_follow_their_word() {
    // いつ finds 五 (another word) and 何時 (いつ's rare spelling, same sequence): 何時 moves up after いつ
    let e = |expression: &str, gloss: &str, score: i32, sequence: i64| entry(expression, "いつ", "", "", score, &format!("[\"{gloss}\"]"), sequence, "", "JM", 1);
    let store = Fake {
        terms: vec![e("いつ", "when", 2, 300), e("五", "five", 1, 301), e("何時", "when", 0, 300)],
        titles: strings(&["JM"]),
        ..Default::default()
    };
    let terms = Translator::new(&store).look_up("いつ", 0).unwrap().terms;
    assert_eq!(vec![word("いつ", None), word("何時", Some("いつ")), word("五", None)], spelled(&terms));
}

#[test]
fn spellings_the_text_does_not_match_follow_their_word() {
    // Jitendex lists 足が付く as a form of 足がつく, with its sequence: 足がついた finds it after
    // 足がつく, as found the same way, with Other's 足が付く too; not 足 (another reading)
    let e = |expression: &str, reading: &str, sequence: i64, dictionary: &str| {
        entry(expression, reading, "", "v5", 0, &format!("[\"{expression} {dictionary}\"]"), sequence, "", dictionary, if dictionary == "JM" { 1 } else { 2 })
    };
    let store = Fake {
        terms: vec![
            e("足がつく", "あしがつく", 7, "JM"),
            e("足が付く", "あしがつく", 7, "JM"),
            e("足", "あし", 7, "JM"),
            e("足が付く", "あしがつく", 1, "Other"),
            e("足", "あし", 8, "JM"),
        ],
        by_sequence: true,
        titles: strings(&["JM", "Other"]),
        ..Default::default()
    };
    let terms = Translator::new(&store).look_up("足がついた", 0).unwrap().terms;
    assert_eq!(vec![word("足がつく", None), word("足が付く", Some("足がつく")), word("足", None)], spelled(&terms));
    let spelling = &terms[1];
    assert_eq!("足がついた", spelling.source);
    assert_eq!(terms[0].inflections, spelling.inflections);
    assert_eq!(strings(&["JM", "Other"]), spelling.entries.iter().map(|e| e.dictionary.clone()).collect::<Vec<_>>());
    // Grouping related terms makes it a headword instead
    let related = look_up_grouped(&store, "足がついた", Grouping::with_main("merge", "JM"));
    assert!(related[0].headwords.iter().any(|h| h.expression == "足が付く"));
    assert!(related.iter().all(|t| t.spelling_of.is_none()));
}

#[test]
fn only_the_spellings_dictionarys_entries_are_spellings() {
    // Jitendex has 撒く alone and 蒔く, 播く as one word; 漢検 gives its まく entry of 撒く, 蒔く, 播く one
    // sequence, as homophones, which aren't spellings of 撒く. Babylon's entries have no readings.
    let order = ["Kanken", "Jitendex", "Babylon"];
    let e = |expression: &str, reading: &str, sequence: i64, dictionary: &str| {
        let priority = order.iter().position(|d| *d == dictionary).unwrap() as i32;
        entry(expression, reading, "", "v5", 0, &format!("[\"{expression} {dictionary}\"]"), sequence, "", dictionary, priority)
    };
    let terms = vec![
        e("撒く", "まく", 582300000, "Kanken"),
        e("蒔く", "まく", 582300000, "Kanken"),
        e("播く", "まく", 582300000, "Kanken"),
        e("撒く", "まく", 1303400, "Jitendex"),
        e("蒔く", "まく", 2611890, "Jitendex"),
        e("播く", "まく", 2611890, "Jitendex"),
        TermEntry {
            rules: String::new(),
            ..e("撒く", "撒く", 164766, "Babylon")
        },
        TermEntry {
            rules: String::new(),
            ..e("蒔く", "蒔く", 195082, "Babylon")
        },
    ];
    let store = Fake {
        terms: terms.clone(),
        by_sequence: true,
        // 漢検 comes first, but it isn't a word dictionary: Jitendex tells spellings
        titles: strings(&order),
        ..Default::default()
    };
    let kinds_of = [("Kanken", DictionaryKind::Grammar)];
    let look_up = |text: &str, g: Grouping| Translator::new(&store).with_grouping(grouping(g)).with_kinds(kinds(&kinds_of)).look_up(text, 0).unwrap();
    let dictionaries = |t: &TermGroup| t.entries.iter().map(|e| e.dictionary.clone()).collect::<Vec<_>>();
    // 撒く: one result, every dictionary's 撒く in it, Babylon's once; no other forms
    let scatter = look_up("撒く", Grouping::default());
    assert_eq!(vec!["撒く"], expressions(&scatter.terms));
    assert_eq!(strings(&["Kanken", "Jitendex", "Babylon"]), dictionaries(&scatter.terms[0]));
    assert!(scatter.other_forms(0).is_empty());
    // 蒔く: 播く follows it, Jitendex's spelling of it, with its 漢検 entry
    let sow = look_up("蒔く", Grouping::default());
    assert_eq!(vec![word("蒔く", None), word("播く", Some("蒔く"))], spelled(&sow.terms));
    assert_eq!(strings(&["播く"]), sow.other_forms(0));
    assert_eq!(strings(&["Kanken", "Jitendex"]), dictionaries(&sow.terms[1]));
    // The main dictionary tells them if one is set: 漢検 makes 撒く's homophones its spellings then
    assert_eq!(strings(&["蒔く", "播く"]), look_up("撒く", Grouping::with_main("group", "Kanken")).other_forms(0));
    // None if no dictionary says what its terms are
    let untitled = Fake {
        terms,
        by_sequence: true,
        ..Default::default()
    };
    assert_eq!(1, Translator::new(&untitled).look_up("蒔く", 0).unwrap().terms.len());
}

#[test]
fn an_entry_without_a_reading_joins_the_reading_its_definition_gives() {
    // Babylon's 迫る says it's read せまる; JM has 迫る as せまる and as せる, two words here, and 上 as うえ and かみ
    let e = |expression: &str, reading: &str, gloss: &str, dictionary: &str, sequence: i64| {
        with_id(
            entry(expression, reading, "", "", 0, &format!("[\"{gloss}\"]"), sequence, "", dictionary, if dictionary == "JM" { 1 } else { 2 }),
            sequence,
        )
    };
    let store = Fake {
        terms: vec![
            e("迫る", "せまる", "to approach", "JM", 1),
            e("迫る", "せる", "to compete", "JM", 2),
            e("迫る", "迫る", "v. (Alt=逼る, Hira=せまる) draw near", "Babylon", 10),
            e("上", "うえ", "above", "JM", 3),
            e("上", "かみ", "upper part", "JM", 4),
            e("上", "上", "n. upper", "Babylon", 11),
        ],
        strip_glossaries: true,
        glossaries: Some(Box::new(|store: &Fake, entries: Vec<TermEntry>| {
            entries.iter().map(|e| store.terms.iter().find(|t| t.id == e.id).unwrap().clone()).collect()
        })),
        titles: strings(&["JM", "Babylon"]),
        ..Default::default()
    };
    let near = Translator::new(&store).look_up("迫る", 0).unwrap().terms;
    let approach = near.iter().find(|t| t.reading == "せまる").unwrap();
    assert_eq!(strings(&["to approach", "v. (Alt=逼る, Hira=せまる) draw near"]), glosses(approach).into_iter().map(|g| g.0).collect::<Vec<_>>());
    let readings = |terms: &[TermGroup]| terms.iter().map(|t| t.reading.clone()).collect::<HashSet<_>>();
    assert_eq!(owned_set(&["せまる", "せる"]), readings(&near));
    // Without a hint, which word it is can't be told: a result of its own
    assert_eq!(owned_set(&["うえ", "かみ", "上"]), readings(&Translator::new(&store).look_up("上", 0).unwrap().terms));
}

#[test]
fn a_reading_in_katakana_joins_the_same_in_hiragana_unless_jitendex_has_both() {
    // Babylon reads 寿司 スシ, Jitendex すし; Jitendex has 煙草 as たばこ and as タバコ, Babylon as タバコ too
    let e = |expression: &str, reading: &str, dictionary: &str, sequence: i64| {
        entry(expression, reading, "", "", 0, &format!("[\"{expression} {reading} {dictionary}\"]"), sequence, "", dictionary, if dictionary == "Jitendex" { 1 } else { 2 })
    };
    let store = Fake {
        terms: vec![
            e("寿司", "すし", "Jitendex", 1),
            e("寿司", "スシ", "Babylon", 10),
            e("煙草", "たばこ", "Jitendex", 2),
            e("煙草", "タバコ", "Jitendex", 2),
            e("煙草", "タバコ", "Babylon", 11),
        ],
        by_sequence: true,
        titles: strings(&["Jitendex", "Babylon"]),
        ..Default::default()
    };
    for g in [Grouping::new("group"), Grouping::new("term"), Grouping::with_main("merge", "Jitendex")] {
        let mode = g.mode.clone();
        let sushi = look_up_grouped(&store, "寿司", g);
        assert_eq!(1, sushi.len(), "{mode}");
        assert_eq!(vec![Headword::new("寿司", "すし")], sushi[0].headwords, "{mode}");
        assert_eq!(strings(&["Jitendex", "Babylon"]), sushi[0].entries.iter().map(|e| e.dictionary.clone()).collect::<Vec<_>>(), "{mode}");
    }
    // Jitendex's readings stay as they were: two results by term and reading, Babylon's with タバコ
    let tobacco = Translator::new(&store).look_up("煙草", 0).unwrap().terms;
    let got: HashSet<(String, Vec<String>)> = tobacco.iter().map(|t| (t.reading.clone(), t.entries.iter().map(|e| e.dictionary.clone()).collect())).collect();
    let expected: HashSet<(String, Vec<String>)> =
        [("たばこ".to_string(), strings(&["Jitendex"])), ("タバコ".to_string(), strings(&["Jitendex", "Babylon"]))].into_iter().collect();
    assert_eq!(expected, got);
    let by_term = look_up_grouped(&store, "煙草", Grouping::new("term"));
    assert_eq!(1, by_term.len());
    assert_eq!(strings(&["たばこ", "タバコ"]), reading_list(&by_term[0]));
}

#[test]
fn reads_the_readings_babylons_definitions_give() {
    let hints = |g: &str| yomitan::reading_hints(g);
    assert_eq!(owned_set(&["せまる"]), hints(r#"["v. (Alt=逼る, Hira=せまる) draw near, get near"]"#));
    assert_eq!(owned_set(&["うえかわ", "かみかわ"]), hints(r#"["n. (Alt=カミカワ, Hira=うえかわ,かみかわ, Kanji=上川) Uekawa"]"#));
    assert_eq!(owned_set(&["あかつめくさ"]), hints(r#"["n. (Hira=あかつめくさ, Kata=アカツメクサ) clover"]"#));
    assert_eq!(owned_set(&[]), hints(r#"["adv. (Hira=2れつじゅうたいで) in double file"]"#));
    assert_eq!(owned_set(&[]), hints(r#"["n. (Medicine) hepatitis B"]"#));
}

#[test]
fn a_dictionary_numbering_all_its_terms_the_same_does_not_make_them_spellings() {
    // 和独辞典 gives every term sequence 0 (and no parts of speech): 擦る and 知る aren't other
    // spellings of する for it, so they're results of their own, sorted as such
    let e = |expression: &str, reading: &str| entry(expression, reading, "", "", 0, &format!("[\"{expression}\"]"), 0, "", "Wadoku", 1);
    let store = Fake {
        terms: vec![e("擦る", "する"), e("する", "する"), e("知る", "しる")],
        unnumbered: owned_set(&["Wadoku"]),
        ..Default::default()
    };
    let opts = DictionaryOptions {
        parts_of_speech_filter_off: owned_set(&["Wadoku"]),
        ..Default::default()
    };
    let terms = Translator::new(&store).with_options(options(opts)).look_up("しました", 0).unwrap().terms;
    assert_eq!("する", terms[0].expression);
    assert_eq!(set(&["する", "擦る", "知る"]), expression_set(&terms));
    assert!(terms.iter().all(|t| t.spelling_of.is_none()));
}

#[test]
fn part_of_speech_filtering_can_be_turned_off_per_dictionary() {
    // A dictionary without parts of speech: 食べた deinflects to 食べる, which it doesn't say is a verb
    let store = Fake {
        terms: vec![entry("食べる", "たべる", "", "", 0, r#"["to eat"]"#, 0, "", "NoPos", 1)],
        ..Default::default()
    };
    assert!(Translator::new(&store).look_up("食べた", 0).unwrap().terms.iter().all(|t| t.expression != "食べる"));
    let opts = DictionaryOptions {
        parts_of_speech_filter_off: owned_set(&["NoPos"]),
        ..Default::default()
    };
    let unfiltered = Translator::new(&store).with_options(options(opts)).look_up("食べた", 0).unwrap();
    assert_eq!("食べる", unfiltered.terms[0].expression);
    assert_eq!("食べた", unfiltered.terms[0].source);
}

#[test]
fn reads_the_glossaries_of_the_shown_results_only() {
    // Two entries alike but for their glossaries (and rows): both stay, each with its own glossary.
    let e = |expression: &str, reading: &str, rules: &str, id: i64| with_id(entry(expression, reading, "", rules, 0, "", 0, "", "Lazy", 1), id);
    let store = Fake {
        terms: vec![e("猫", "ねこ", "", 1), e("猫", "ねこ", "", 2), e("書く", "かく", "v5", 3)],
        glossaries: Some(Box::new(|store: &Fake, entries: Vec<TermEntry>| {
            entries
                .into_iter()
                .map(|e| {
                    store.asked.borrow_mut().push(e.id);
                    let glossary = match e.id {
                        1 => r#"["cat"]"#,
                        2 => r#"["kitty"]"#,
                        _ => r#"["to write"]"#,
                    };
                    TermEntry { glossary: glossary.to_string(), ..e }
                })
                .collect()
        })),
        ..Default::default()
    };
    let cat = Translator::new(&store).look_up("猫", 0).unwrap().terms;
    assert_eq!(1, cat.len());
    assert_eq!(strings(&["cat", "kitty"]), cat[0].definitions().iter().flat_map(|d| yomitan::glossary_items(&d.entry.glossary)).collect::<Vec<_>>());
    // 書く wasn't matched, so its glossary wasn't read
    assert_eq!(vec![1, 2], *store.asked.borrow());
    store.asked.borrow_mut().clear();
    let quick = Translator::new(&store).look_up_with("猫", 0, false, usize::MAX).unwrap().terms;
    assert_eq!(1, quick.len());
    assert_eq!("猫", quick[0].expression);
    assert!(store.asked.borrow().is_empty());
}

/// A dictionary with forms of other words, as wty's (their glossaries read only when asked for)
fn with_forms() -> Fake {
    let e = |expression: &str, reading: &str, tags: &str, rules: &str, glossary: &str, sequence: i64, dictionary: &str, priority: i32| {
        with_id(entry(expression, reading, tags, rules, 0, glossary, sequence, "", dictionary, priority), sequence)
    };
    Fake {
        terms: vec![
            e("痛い", "いたい", "", "adj-i", r#"["painful"]"#, 1, "Wty", 1),
            e("痛く", "痛く", "non-lemma", "adj-i", r#"[["痛い", ["adverbial"]], ["痛い", ["continuative stem"]]]"#, 2, "Wty", 1),
            e("國", "くに", "non-lemma", "", r#"[["国", ["alternative kanji kyūjitai"]], "country (old spelling)"]"#, 3, "Wty", 1),
            e("国", "くに", "", "", r#"["country"]"#, 4, "Wty", 1),
            e("国", "くに", "", "", r#"["country (Other)"]"#, 5, "Other", 2),
        ],
        strip_glossaries: true,
        glossaries: Some(Box::new(|store: &Fake, entries: Vec<TermEntry>| {
            entries
                .into_iter()
                .map(|e| {
                    if !e.glossary.is_empty() {
                        return e;
                    }
                    store.asked.borrow_mut().push(e.id);
                    store.terms.iter().find(|t| t.id == e.id).unwrap().clone()
                })
                .collect()
        })),
        with_forms: owned_set(&["Wty"]),
        ..Default::default()
    }
}

#[test]
fn forms_of_other_words_find_those_words() {
    let store = with_forms();
    let terms = Translator::new(&store).look_up("國", 0).unwrap().terms;
    // 國 with its own definition only; 国 found through it, after it, with how
    assert_eq!(vec!["國", "国"], expressions(&terms));
    let glossaries = |t: &TermGroup| t.entries.iter().map(|e| e.glossary.clone()).collect::<Vec<_>>();
    assert_eq!(strings(&[r#"["country (old spelling)"]"#]), glossaries(&terms[0]));
    assert_eq!(strings(&["alternative kanji kyūjitai"]), terms[1].inflections);
    assert_eq!(strings(&[r#"["country"]"#, r#"["country (Other)"]"#]), glossaries(&terms[1]));
    // To tell forms apart, only the glossaries of the dictionary that has them are read
    store.asked.borrow_mut().clear();
    Translator::new(&store).look_up_with("國", 0, false, usize::MAX);
    assert_eq!(vec![3, 4], *store.asked.borrow());
}

#[test]
fn an_entry_that_is_only_forms_is_no_result() {
    let store = with_forms();
    let terms = Translator::new(&store).look_up("痛く", 0).unwrap().terms;
    assert_eq!(vec!["痛い"], expressions(&terms));
    // Deinflected by Hiroi first (痛く → 痛い), which has fewer steps than the dictionary's two forms
    assert_eq!(strings(&[r#"["painful"]"#]), terms[0].entries.iter().map(|e| e.glossary.clone()).collect::<Vec<_>>());
}

#[test]
fn a_form_finds_only_the_word_it_is_a_form_of() {
    let e = |expression: &str, reading: &str, tags: &str, rules: &str, glossary: &str, sequence: i64, dictionary: &str, priority: i32| {
        entry(expression, reading, tags, rules, 0, glossary, sequence, "", dictionary, priority)
    };
    let store = Fake {
        terms: vec![
            e("して", "して", "non-lemma", "v", r#"[["する", ["conjunctive form"]]]"#, 1, "Wty", 2),
            e("すれば", "すれば", "non-lemma", "v", r#"[["する", ["provisional"]]]"#, 2, "Wty", 2),
            e("する", "する", "", "vs", r#"["to do"]"#, 3, "Words", 1),
            e("刷る", "する", "", "v5", r#"["to print"]"#, 4, "Words", 1),
            // 大辞泉's 擦る, under its reading; 和独辞典's, without rules
            e("する", "", "", "v5", r#"["こする"]"#, 5, "Kokugo", 3),
            e("する", "する", "", "", r#"["reiben"]"#, 6, "Rules", 4),
        ],
        with_forms: owned_set(&["Wty"]),
        ..Default::default()
    };
    let results = |text: &str| -> Vec<(String, Vec<String>)> {
        Translator::new(&store)
            .look_up(text, 0)
            .unwrap()
            .terms
            .into_iter()
            .map(|t| (t.expression, t.entries.into_iter().map(|e| e.glossary).collect()))
            .collect()
    };
    // して is a form of the verb する: 刷る, 擦る and する without rules aren't, though read the same
    let doing = vec![("する".to_string(), strings(&[r#"["to do"]"#]))];
    assert_eq!(doing, results("してる"));
    assert_eq!(doing, results("して"));
    // すれば can be 刷る's and 擦る's too
    assert_eq!(strings(&["する", "する", "刷る"]), results("すれば").into_iter().map(|r| r.0).collect::<Vec<_>>());
}

#[test]
fn forms_are_left_alone_with_use_deinflections_off() {
    let store = with_forms();
    let opts = DictionaryOptions {
        deinflections_off: owned_set(&["Wty"]),
        ..Default::default()
    };
    let translator = Translator::new(&store).with_options(options(opts));
    assert_eq!(vec!["國"], expressions(&translator.look_up("國", 0).unwrap().terms));
}

/// A store with a word dictionary and a name dictionary (JMnedict)
fn with_names() -> Fake {
    by_store(vec![
        term("春", "はる", ""),
        term("田", "た", ""),
        entry("春", "はる", "fem", "", 0, r#"["Haru"]"#, 0, "", "Names", 2),
        entry("田中", "たなか", "surname", "", 0, r#"["Tanaka"]"#, 0, "", "Names", 2),
    ])
}

#[test]
fn names_show_only_where_no_word_matches_as_much() {
    let store = with_names();
    let translator = Translator::new(&store).with_kinds(kinds(&[("Names", DictionaryKind::Names)]));
    let dictionaries = |r: LookupResult| r.terms.into_iter().flat_map(|t| t.entries.into_iter().map(|e| e.dictionary)).collect::<Vec<_>>();
    // 春 is a word, not the name Haru
    assert_eq!(strings(&["Test"]), dictionaries(translator.look_up("春が", 0).unwrap()));
    // No word is 田中: the name comes first, the word 田 after it
    assert_eq!(vec!["田中", "田"], expressions(&translator.look_up("田中さん", 0).unwrap().terms));
    // As words, names are results as any other
    let all: HashSet<String> = dictionaries(Translator::new(&store).look_up("春が", 0).unwrap()).into_iter().collect();
    assert_eq!(owned_set(&["Test", "Names"]), all);
}

#[test]
fn reads_as_many_characters_as_the_scan_length_says() {
    let base = store();
    let scan = |length: usize| DictionaryOptions {
        scan_length: length,
        ..Default::default()
    };
    let first = |length: usize| first_expression(&Translator::new(&base).with_options(options(scan(length))), "食べ物を");
    assert_eq!(Some("食べ物".to_string()), first(3));
    // 食べ alone deinflects to 食べる
    assert_eq!(Some("食べる".to_string()), first(2));
    assert!(Translator::new(&base).with_options(options(scan(1))).look_up("食べ物", 0).is_none_or(|r| r.terms.is_empty()));
    // A word longer than it isn't found
    let variants = variants();
    assert_eq!(Some("Ｔシャツ".to_string()), first_expression(&Translator::new(&variants).with_options(options(scan(4))), "Tシャツ"));
    assert!(Translator::new(&variants).with_options(options(scan(3))).look_up("Tシャツ", 0).is_none());
}

#[test]
fn shows_at_most_the_maximum_number_of_results() {
    let store = store();
    let count = |max: usize| {
        let opts = DictionaryOptions {
            max_results: max,
            ..Default::default()
        };
        Translator::new(&store).with_options(options(opts)).look_up("書く", 0).unwrap().terms.len()
    };
    assert_eq!(2, count(32));
    assert_eq!(1, count(1));
}

#[test]
fn archaic_verbs_forms_find_them() {
    // As Jitendex has them: 死す with a する verb's rules, おじゃる and 恐る without rules
    let store = by_store(vec![
        term("死す", "しす", "vs"),
        term("死ぬ", "しぬ", "v5"),
        term("おじゃる", "おじゃる", ""),
        term("恐る", "おそる", ""),
        term("或る", "ある", ""),
        term("在る", "ある", "v5"),
    ]);
    let translator = Translator::new(&store);
    assert_eq!(Some("死す".to_string()), first_expression(&translator, "死せず"));
    assert_eq!(strings(&["-ず"]), first_term(&translator, "死せず").unwrap().inflections);
    assert_eq!(Some("死す".to_string()), first_expression(&translator, "死すれば"));
    assert_eq!(Some("おじゃる".to_string()), first_expression(&translator, "おじゃらぬ"));
    assert_eq!(Some("恐る".to_string()), first_expression(&translator, "恐らず"));
    // ある's past is 在る's, not the pre-noun 或る's
    assert_eq!(vec!["在る"], expressions(&translator.look_up("あった", 0).unwrap().terms));
}

#[test]
fn orders_as_javas_hash_sets() {
    // Not a Kotlin test: what HashSet<String> and HashSet<Pair<Long, String>> iterate in on the JVM
    let mut letters = vec!["b", "a", "c"];
    java_hash::order(&mut letters);
    assert_eq!(vec!["a", "b", "c"], letters);
    // ア's keys in Jitendex, as the Kotlin's spellingsAfterWords takes them
    let mut keys = vec![(2394370i64, "あ".to_string()), (2220160i64, "あ".to_string())];
    java_hash::order(&mut keys);
    assert_eq!(2220160, keys[0].0);
}
