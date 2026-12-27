use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

use serde_json::Value;

use super::*;
use crate::dictionary::meanings;
use crate::dictionary::translator::Wildcard;
use crate::dictionary::yomitan::{self, KanjiEntry, MetaData, TagInfo, TermEntry, TermMeta};

/// A folder of its own for a test, deleted after (JUnit's TemporaryFolder)
pub(super) struct Folder {
    pub root: PathBuf,
    files: usize,
}

impl Folder {
    pub fn new() -> Folder {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "hiroi-dictionary-file-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, AtomicOrdering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Folder { root, files: 0 }
    }

    /// A new empty file
    pub fn new_file(&mut self) -> PathBuf {
        self.files += 1;
        let path = self.root.join(format!("junit{}.tmp", self.files));
        File::create(&path).unwrap();
        path
    }

    /// The names in the folder
    fn list(&self) -> Vec<String> {
        fs::read_dir(&self.root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn term(expression: &str, reading: &str, glossary: &str) -> TermEntry {
    term_with(expression, reading, glossary, 0, 0, "")
}

fn term_with(expression: &str, reading: &str, glossary: &str, sequence: i64, score: i32, tags: &str) -> TermEntry {
    TermEntry::new(expression, reading, tags, "v1", score, glossary, sequence, "")
}

fn facts() -> DictionaryFacts {
    DictionaryFacts::new(
        "Test",
        "1",
        Some("rank-based".into()),
        Some(r#"{"title":"Test"}"#.into()),
        Some(".a{}".into()),
    )
}

fn write(folder: &mut Folder, build: impl FnOnce(&mut Writer), dictionary: Option<Vec<u8>>) -> PathBuf {
    let file = folder.new_file();
    let mut writer = Writer::new(&file, dictionary).unwrap();
    build(&mut writer);
    writer.finish(facts(), false).unwrap();
    file
}

fn with_meanings(folder: &mut Folder, rows: &[TermEntry]) -> PathBuf {
    let file = folder.new_file();
    let mut writer = Writer::with_options(
        &file,
        None,
        WriterOptions {
            meanings: true,
            ..Default::default()
        },
    )
    .unwrap();
    writer.terms(rows).unwrap();
    writer.finish(facts(), false).unwrap();
    file
}

fn export(d: &DictionaryFile, folder: &mut Folder) -> PathBuf {
    let exported = folder.new_file();
    let mut out = File::create(&exported).unwrap();
    d.write_portable(&mut out).unwrap();
    exported
}

fn expressions(entries: &[TermEntry]) -> Vec<String> {
    entries.iter().map(|e| e.expression.clone()).collect()
}

fn found(entries: Vec<(TermEntry, i32)>) -> Vec<(String, i32)> {
    entries.into_iter().map(|(e, n)| (e.expression, n)).collect()
}

fn found_expressions(entries: Vec<(TermEntry, i32)>) -> Vec<String> {
    entries.into_iter().map(|(e, _)| e.expression).collect()
}

fn pairs(list: &[(&str, i32)]) -> Vec<(String, i32)> {
    list.iter().map(|(s, n)| (s.to_string(), *n)).collect()
}

fn len(path: &Path) -> u64 {
    fs::metadata(path).unwrap().len()
}

#[test]
fn finds_terms_by_the_words_of_their_definitions_best_fitting_first() {
    let mut folder = Folder::new();
    let file = with_meanings(
        &mut folder,
        &[
            term("食事", "しょくじ", r#"["meal", "to eat a meal"]"#),
            term("食べる", "たべる", r#"["to eat"]"#),
            term("食う", "くう", r#"["to eat (vulgar)", "to live"]"#),
            term("家", "いえ", r#"["house", "home"]"#),
            term("家庭", "かてい", r#"["household; family"]"#),
            term("住宅", "じゅうたく", r#"["Haus, Wohnhaus"]"#),
        ],
    );
    {
        let d = DictionaryFile::open(&file).unwrap();
        assert!(d.has_meanings());
        let find = |words: &[&str], prefix: bool| found_expressions(d.find_terms_by_meaning(words, prefix, 10, "T", 0).unwrap());
        // The shortest definition first; then the earlier one
        assert_eq!(vec!["食べる", "食う", "食事"], find(&["eat"], false));
        // Every word, as well as the worst fitting one fits
        assert_eq!(vec!["食べる", "食う", "食事"], find(&["to", "eat"], false));
        assert_eq!(vec!["食事"], find(&["eat", "meal"], false));
        assert_eq!(Vec::<String>::new(), find(&["eat", "house"], false));
        // German as English, accents and case aside
        let haus = meanings::words("HAUS");
        assert_eq!(vec!["住宅"], found_expressions(d.find_terms_by_meaning(&haus, false, 10, "T", 0).unwrap()));
        // The last word as the start of words, after the word itself
        assert_eq!(vec!["家", "家庭"], find(&["house"], true));
        assert_eq!(vec!["家", "家庭"], find(&["hous"], true));
        assert_eq!(Vec::<String>::new(), find(&["ho"], true));
        let fits: Vec<i32> = d
            .find_terms_by_meaning(&["eat"], false, 10, "T", 0).unwrap()
            .into_iter()
            .map(|p| p.1)
            .collect();
        let mut sorted = fits.clone();
        sorted.sort();
        assert_eq!(sorted, fits);
    }
    // Kept in an export
    let exported = export(&DictionaryFile::open(&file).unwrap(), &mut folder);
    let restored = folder.root.join("restored");
    restore(&exported, &restored).unwrap();
    let d = DictionaryFile::open(&restored).unwrap();
    assert_eq!(
        vec!["食べる", "食う", "食事"],
        found_expressions(d.find_terms_by_meaning(&["eat"], false, 10, "T", 0).unwrap())
    );
}

#[test]
fn without_meanings_nothing_is_found_by_them() {
    let mut folder = Folder::new();
    let file = write(
        &mut folder,
        |w| w.terms(&[term("食べる", "たべる", r#"["to eat"]"#)]).unwrap(),
        None,
    );
    let d = DictionaryFile::open(&file).unwrap();
    assert!(!d.has_meanings());
    assert!(d.find_terms_by_meaning(&["eat"], false, 10, "T", 0).unwrap().is_empty());
}

#[test]
fn finds_terms_by_expression_and_reading_with_their_glossaries() {
    let mut folder = Folder::new();
    let file = write(
        &mut folder,
        |w| {
            w.terms(&[
                term_with("食べる", "たべる", r#"["to eat"]"#, 1, 5, "★"),
                term_with("猫", "ねこ", r#"["cat"]"#, 2, 0, ""),
                term_with("寝子", "ねこ", r#"["sleeper"]"#, 3, 0, ""),
            ])
            .unwrap()
        },
        None,
    );
    assert!(is_dictionary_file(&file));
    let d = DictionaryFile::open(&file).unwrap();
    let eat = d.find_terms(["たべる"], "Test", 1).unwrap();
    assert_eq!(1, eat.len());
    let eat = &eat[0];
    let expected = TermEntry {
        dictionary: "Test".into(),
        priority: 1,
        id: eat.id,
        ..term_with("食べる", "たべる", "", 1, 5, "★")
    };
    assert_eq!(&expected, eat);
    assert_eq!(vec!["猫", "寝子"], expressions(&d.find_terms(["ねこ", "猫"], "Test", 1).unwrap()));
    assert!(d.find_terms(["犬", ""], "Test", 1).unwrap().is_empty());
    let all = d.find_terms(["食べる", "ねこ"], "Test", 1).unwrap();
    let glossaries: Vec<String> = all.iter().map(|e| d.glossaries([e.id]).unwrap()[&e.id].clone()).collect();
    assert_eq!(vec![r#"["to eat"]"#, r#"["cat"]"#, r#"["sleeper"]"#], glossaries);
    assert_eq!(vec!["寝子"], expressions(&d.find_terms_by_sequence([3, 9], "Test", 1).unwrap()));
    let f = d.facts();
    assert_eq!(
        DictionaryFacts {
            terms: 3,
            forms: Some(0),
            kanji_meta: Some(0),
            tags: Some(0),
            ..facts()
        },
        f
    );
}

#[test]
fn glossaries_across_many_blocks_with_a_dictionary() {
    let mut folder = Folder::new();
    let rows: Vec<TermEntry> = (0..5000)
        .map(|i| {
            term_with(
                &format!("語{i}"),
                &format!("ご{i}"),
                &format!(
                    r#"[{{"type":"structured-content","content":"meaning number {i} {}"}}]"#,
                    "x".repeat(i % 50)
                ),
                i as i64,
                0,
                "",
            )
        })
        .collect();
    let dictionary = train_dictionary(&rows.iter().map(|r| r.glossary.as_str()).collect::<Vec<_>>());
    let file = write(
        &mut folder,
        |w| {
            w.terms(&rows[0..2000]).unwrap();
            w.terms(&rows[2000..5000]).unwrap();
        },
        dictionary,
    );
    let d = DictionaryFile::open(&file).unwrap();
    let found = d.find_terms(rows.iter().map(|r| r.reading.as_str()), "Test", 0).unwrap();
    assert_eq!(5000, found.len());
    let glossaries = d.glossaries(found.iter().map(|e| e.id)).unwrap();
    for entry in &found {
        assert_eq!(rows[entry.sequence as usize].glossary, glossaries[&entry.id]);
    }
    // And again, from the cache
    assert_eq!(glossaries, d.glossaries(found.iter().map(|e| e.id)).unwrap());
}

#[test]
fn prefix_and_suffix_search_shortest_first() {
    let mut folder = Folder::new();
    let file = write(
        &mut folder,
        |w| {
            w.terms(&[
                term("食べる", "たべる", "[]"),
                term("食べ物", "たべもの", "[]"),
                term("食", "しょく", "[]"),
                term("調べる", "しらべる", "[]"),
            ])
            .unwrap()
        },
        None,
    );
    {
        let d = DictionaryFile::open(&file).unwrap();
        assert_eq!(
            pairs(&[("食べる", 3), ("食べ物", 3)]),
            found(d.find_terms_by_affix("食べ", false, 10, "Test", 0).unwrap())
        );
        assert_eq!(
            vec!["食べる"],
            found_expressions(d.find_terms_by_affix("食べ", false, 1, "Test", 0).unwrap())
        );
        assert!(!d.has_reverse_keys());
        d.build_reverse_keys().unwrap();
        assert!(d.has_reverse_keys());
        assert_eq!(
            pairs(&[("食べる", 3), ("調べる", 3)]),
            found(d.find_terms_by_affix("べる", true, 10, "Test", 0).unwrap())
        );
    }
    // Made once, kept beside the file
    let d = DictionaryFile::open(&file).unwrap();
    assert!(d.has_reverse_keys());
    assert_eq!(
        vec!["食べる"],
        found_expressions(d.find_terms_by_affix("たべる", true, 10, "Test", 0).unwrap())
    );
}

#[test]
fn wildcard_search_looks_at_the_keys_it_can() {
    let mut folder = Folder::new();
    let file = write(
        &mut folder,
        |w| {
            w.terms(&[
                term("食べる", "たべる", "[]"),
                term("食べ物", "たべもの", "[]"),
                term("食", "しょく", "[]"),
                term("調べる", "しらべる", "[]"),
                term("𠮟る", "しかる", "[]"),
            ])
            .unwrap()
        },
        None,
    );
    let d = DictionaryFile::open(&file).unwrap();
    let find = |query: &str, limit: usize| found(d.find_terms_matching(&Wildcard::parse(query).unwrap(), limit, "Test", 0).unwrap());
    // By the text it starts with
    assert_eq!(pairs(&[("食べる", 3), ("食べ物", 3)]), find("食?*", 10));
    assert_eq!(pairs(&[("食べ物", 3)]), find("食?物", 10));
    // Neither end: all keys, by expression or reading
    assert_eq!(pairs(&[("食べる", 3), ("調べる", 3)]), find("*べる*", 10));
    assert_eq!(pairs(&[("食べ物", 4)]), find("*べも*", 10));
    assert_eq!(pairs(&[("食べる", 3)]), find("*べ*", 1));
    assert_eq!(pairs(&[("𠮟る", 2)]), find("*𠮟*", 10));
    // The end only once suffix search's keys are made
    assert_eq!(pairs(&[]), find("?べる", 10));
    d.build_reverse_keys().unwrap();
    assert_eq!(pairs(&[("食べる", 3), ("調べる", 3)]), find("?べる", 10));
    assert_eq!(pairs(&[("調べる", 4)]), find("??べる", 10));
    assert_eq!(pairs(&[("𠮟る", 2)]), find("?る", 10));
}

#[test]
fn keys_sort_in_code_point_order() {
    // 𠮟 (U+20B9F) is a surrogate pair, which UTF-16 sorts before ｱ (U+FF71); code points after.
    let mut folder = Folder::new();
    let file = write(
        &mut folder,
        |w| {
            w.terms(&[term("𠮟る", "しかる", "[]"), term("ｱ", "ｱ", "[]"), term("", "", "[]")])
                .unwrap()
        },
        None,
    );
    let d = DictionaryFile::open(&file).unwrap();
    for key in ["𠮟る", "ｱ", "", "しかる"] {
        assert_eq!(1, d.find_terms([key], "Test", 0).unwrap().len(), "{key}");
    }
    assert_eq!(
        vec!["𠮟る"],
        found_expressions(d.find_terms_by_affix("𠮟", false, 10, "Test", 0).unwrap())
    );
    assert!(d.find_terms(["𠮟られる"], "Test", 0).unwrap().is_empty());
}

#[test]
fn counts_the_forms_of_other_words() {
    let mut folder = Folder::new();
    let file = write(
        &mut folder,
        |w| {
            w.terms(&[
                term("痛い", "いたい", r#"["painful"]"#),
                term("痛く", "痛く", r#"[["痛い", ["adverbial"]]]"#),
                // Arrays inside a definition aren't forms
                term("猫", "ねこ", r#"[{"type":"structured-content","content":["cat", ["kitty"]]}]"#),
            ])
            .unwrap()
        },
        None,
    );
    assert_eq!(Some(1), DictionaryFile::open(&file).unwrap().facts().forms);
}

fn meta_row(expression: &str, mode: &str, data: &str, dictionary: &str, priority: i32, parsed: Option<MetaData>) -> TermMeta {
    TermMeta {
        dictionary: dictionary.into(),
        priority,
        parsed,
        ..TermMeta::new(expression, mode, data)
    }
}

#[test]
fn meta_kanji_tags_and_images() {
    let mut folder = Folder::new();
    let png = vec![1u8, 2, 3, 4];
    let file = write(
        &mut folder,
        |w| {
            w.media("img/a.png", &png, "image/png", (10, 20)).unwrap();
            w.meta(
                &[
                    TermMeta::new("猫", "freq", "[5]"),
                    TermMeta::new("猫", "pitch", "[{}]"),
                    TermMeta::new("犬", "freq", "[9]"),
                ],
                false,
            )
            .unwrap();
            w.meta(&[TermMeta::new("猫", "freq", "[1]")], true).unwrap();
            let mut cat = KanjiEntry::new("猫", "ビョウ", "ねこ", "jouyou", vec!["cat".into(), "feline".into()]);
            cat.stats = r#"{"strokes":"11"}"#.into();
            w.kanji(&[cat]).unwrap();
            w.tags(&[
                TagInfo::new("v1", "partOfSpeech", 0, "ichidan verb", 0),
                TagInfo::new("★", "popular", -1, "common", 10),
            ]);
        },
        None,
    );
    let d = DictionaryFile::open(&file).unwrap();
    let frequency = |value| {
        Some(MetaData::Frequency {
            reading: None,
            value,
            display: None,
        })
    };
    // A number is kept as one; "{}" isn't a pitch accent's shape, so it's kept as it is
    assert_eq!(
        vec![
            meta_row("猫", "freq", "[5]", "T", 2, frequency(5)),
            meta_row("猫", "pitch", "[{}]", "T", 2, None)
        ],
        d.find_term_meta(["猫"], "T", 2).unwrap()
    );
    assert_eq!(
        vec![meta_row("猫", "freq", "[1]", "T", 2, frequency(1))],
        d.find_kanji_meta("猫", "T", 2).unwrap()
    );
    let mut cat = KanjiEntry::new("猫", "ビョウ", "ねこ", "jouyou", vec!["cat".into(), "feline".into()]);
    cat.dictionary = "T".into();
    cat.stats = r#"{"strokes":"11"}"#.into();
    assert_eq!(vec![cat], d.find_kanji("猫", "T").unwrap());
    assert_eq!(
        vec![TagInfo {
            dictionary: "T".into(),
            ..TagInfo::new("★", "popular", -1, "common", 10)
        }],
        d.find_tags(["★", "nope"], "T").unwrap()
    );
    let image = d.find_media("img/a.png").unwrap().unwrap();
    assert_eq!(("image/png", 10, 20), (image.media_type.as_str(), image.width, image.height));
    assert_eq!(png, image.read().unwrap());
    assert!(d.find_media("img/b.png").unwrap().is_none());
    assert_eq!(
        DictionaryFacts {
            meta: 4,
            kanji: 1,
            frequencies: 3,
            images: 1,
            forms: Some(0),
            kanji_meta: Some(1),
            tags: Some(2),
            ..facts()
        },
        d.facts()
    );
    assert!(d.find_terms(["猫"], "T", 0).unwrap().is_empty());
}

#[test]
fn terms_out_of_sequence_order_are_found_by_sequence_with_their_glossaries() {
    let mut folder = Folder::new();
    let rows: Vec<TermEntry> = [5i64, -3, 9, 5, 0, 9, 2]
        .iter()
        .enumerate()
        .map(|(i, &seq)| term_with(&format!("語{i}"), &format!("ご{i}"), &format!("[\"g{i}\"]"), seq, 0, ""))
        .collect();
    let file = write(
        &mut folder,
        |w| {
            w.terms(&rows[0..3]).unwrap();
            w.terms(&rows[3..7]).unwrap();
        },
        None,
    );
    let d = DictionaryFile::open(&file).unwrap();
    // By sequence, and in the order they came within one
    assert_eq!(
        vec!["語0", "語3", "語2", "語5"],
        expressions(&d.find_terms_by_sequence([9, 5, 7], "T", 0).unwrap())
    );
    assert_eq!(vec!["語1"], expressions(&d.find_terms_by_sequence([-3], "T", 0).unwrap()));
    for entry in d.find_terms(rows.iter().map(|r| r.expression.as_str()), "T", 0).unwrap() {
        let row = rows.iter().find(|r| r.expression == entry.expression).unwrap();
        assert_eq!(row.glossary, d.glossaries([entry.id]).unwrap()[&entry.id]);
    }
}

#[test]
fn an_export_restores_to_the_same_dictionary() {
    let mut folder = Folder::new();
    let png = vec![9u8, 8, 7];
    // Some dictionaries have entries without an expression
    let rows: Vec<TermEntry> = (0..3000)
        .map(|i| {
            let expression = if i % 1000 == 7 {
                String::new()
            } else {
                format!("語{}", i * 7919 % 3000)
            };
            term_with(
                &expression,
                &format!("ご{i}"),
                &format!("[\"meaning {i}\"]"),
                (i * 31 % 500) as i64,
                0,
                "",
            )
        })
        .collect();
    let dictionary = train_dictionary(&rows.iter().map(|r| r.glossary.as_str()).collect::<Vec<_>>());
    let file = write(
        &mut folder,
        |w| {
            w.media("a.png", &png, "image/png", (1, 2)).unwrap();
            w.terms(&rows).unwrap();
            w.meta(&[TermMeta::new("語1", "freq", "[1]")], false).unwrap();
            w.tags(&[TagInfo::new("v1", "partOfSpeech", 0, "ichidan verb", 0)]);
        },
        dictionary,
    );
    let exported = export(&DictionaryFile::open(&file).unwrap(), &mut folder);
    assert!(len(&exported) < len(&file));
    let restored = folder.root.join("restored");
    restore(&exported, &restored).unwrap();
    assert_eq!(len(&file), len(&restored));
    let a = DictionaryFile::open(&file).unwrap();
    let b = DictionaryFile::open(&restored).unwrap();
    let forms: Vec<&str> = rows.iter().flat_map(|r| [r.expression.as_str(), r.reading.as_str()]).collect();
    let found = a.find_terms(&forms, "T", 0).unwrap();
    assert_eq!(rows.len(), found.len());
    assert_eq!(found, b.find_terms(&forms, "T", 0).unwrap());
    let ids: Vec<i64> = found.iter().map(|e| e.id).collect();
    assert_eq!(a.glossaries(ids.clone()).unwrap(), b.glossaries(ids).unwrap());
    assert_eq!(
        a.find_terms_by_sequence([0, 31, 499], "T", 0).unwrap(),
        b.find_terms_by_sequence([0, 31, 499], "T", 0).unwrap()
    );
    assert_eq!(
        a.find_terms_by_affix("語1", false, 50, "T", 0).unwrap(),
        b.find_terms_by_affix("語1", false, 50, "T", 0).unwrap()
    );
    a.build_reverse_keys().unwrap();
    b.build_reverse_keys().unwrap();
    let ending_in_1 = b.find_terms_by_affix("1", true, 3000, "T", 0).unwrap();
    assert_eq!(a.find_terms_by_affix("1", true, 3000, "T", 0).unwrap(), ending_in_1);
    assert_eq!(
        rows.iter()
            .filter(|r| r.expression.ends_with('1') || r.reading.ends_with('1'))
            .count(),
        ending_in_1.len()
    );
    assert_eq!(a.find_term_meta(["語1"], "T", 0).unwrap(), b.find_term_meta(["語1"], "T", 0).unwrap());
    assert_eq!(a.find_tags(["v1"], "T").unwrap(), b.find_tags(["v1"], "T").unwrap());
    assert_eq!(png, b.find_media("a.png").unwrap().unwrap().read().unwrap());
    assert_eq!(a.facts(), b.facts());
}

#[test]
fn an_export_cant_be_opened_before_restoring() {
    let mut folder = Folder::new();
    let file = write(&mut folder, |w| w.terms(&[term("猫", "ねこ", "[]")]).unwrap(), None);
    let exported = export(&DictionaryFile::open(&file).unwrap(), &mut folder);
    assert!(is_dictionary_file(&exported));
    assert!(DictionaryFile::open(&exported).is_err());
}

#[test]
fn meta_rows_read_back_as_they_were_typed_or_not() {
    let mut folder = Folder::new();
    let rows: Vec<TermMeta> = [
        ("freq", "[5]"),
        ("freq", r#"[{"reading":"ねこ","frequency":120}]"#),
        ("freq", r#"[{"reading":"猫","frequency":7}]"#),
        ("freq", r#"[{"value":200,"displayValue":"200㋕"}]"#),
        ("freq", r#"[{"reading":"ねこ","frequency":{"value":3,"displayValue":"3"}}]"#),
        ("freq", r#"[{"reading":"ねこ","frequency":{"value":3,"displayValue":""}}]"#),
        ("freq", r#"["12㋕"]"#),
        ("freq", "[1.5]"),
        ("freq", "[5000000000]"),
        ("freq", "[-4]"),
        ("freq", r#"[{"value":7}]"#),
        (
            "freq",
            r#"[{"reading":"ねこ","frequency":{"value":3,"displayValue":"x"},"extra":1}]"#,
        ),
        ("freq", r#"[{"value":1.0,"displayValue":"1"}]"#),
        ("pitch", r#"[{"reading":"ねこ","pitches":[{"position":1}]}]"#),
        (
            "pitch",
            r#"[{"reading":"ねこ","pitches":[{"position":0,"nasal":[],"devoice":[2,3]},{"position":2,"nasal":[1]}]}]"#,
        ),
        ("pitch", r#"[{"reading":"ねこ","pitches":[]}]"#),
        ("pitch", r#"[{"reading":"ねこ","pitches":[{"position":"HLL"}]}]"#),
        ("pitch", r#"[{"reading":"ねこ","pitches":[{"position":1,"nasal":2}]}]"#),
        ("pitch", r#"[{"reading":"ねこ","pitches":[{"position":1,"tags":["a"]}]}]"#),
        ("ipa", r#"[{"reading":"ねこ","transcriptions":[{"ipa":"neko"}]}]"#),
        ("freq", r#"[{"value":1,"displayValue":"a\"b\\c\n"}]"#),
    ]
    .iter()
    .map(|(mode, data)| TermMeta::new("猫", *mode, *data))
    .collect();
    let typed = [0, 1, 2, 3, 4, 5, 9, 13, 14, 15, 20];
    let file = write(&mut folder, |w| w.meta(&rows, false).unwrap(), None);
    let d = DictionaryFile::open(&file).unwrap();
    let read = d.find_term_meta(["猫"], "", 0).unwrap();
    assert_eq!(rows.len(), read.len());
    for (i, (original, back)) in rows.iter().zip(&read).enumerate() {
        assert_eq!(typed.contains(&i), back.parsed.is_some(), "{i} typed");
        let json = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert_eq!(json(&original.data), json(&back.data), "{i}: {}", back.data);
        for reading in [None, Some("ねこ"), Some("猫"), Some("いぬ")] {
            assert_eq!(
                yomitan::frequency(original, reading),
                yomitan::frequency(back, reading),
                "{i} {reading:?}"
            );
        }
        for reading in ["ねこ", "いぬ"] {
            assert_eq!(yomitan::pitch(original, reading), yomitan::pitch(back, reading), "{i} {reading}");
        }
    }
}

#[test]
fn sorting_on_disk_makes_the_same_file() {
    let mut folder = Folder::new();
    let rows: Vec<TermEntry> = (0..3000)
        .map(|i| {
            term_with(
                &format!("語{}", i * 7919 % 3000),
                &format!("ご{i}"),
                &format!("[\"meaning {i}\"]"),
                (i * 31 % 500) as i64,
                0,
                "",
            )
        })
        .collect();
    let meta: Vec<TermMeta> = (0..2000)
        .map(|i| {
            TermMeta::new(
                format!("語{}", i % 700),
                "freq",
                format!("[{{\"reading\":\"ご{i}\",\"frequency\":{i}}}]"),
            )
        })
        .collect();
    let kanji: Vec<KanjiEntry> = (0..50)
        .map(|i| {
            KanjiEntry::new(
                char::from_u32('一' as u32 + i).unwrap().to_string(),
                format!("on{i}"),
                format!("kun{i}"),
                "",
                vec![format!("m{i}")],
            )
        })
        .collect();
    let build = |writer: &mut Writer| {
        writer.media("b.png", &[2], "image/png", (1, 1)).unwrap();
        writer.media("a.png", &[1], "image/png", (1, 1)).unwrap();
        writer.terms(&rows[0..1000]).unwrap();
        writer.terms(&rows[1000..3000]).unwrap();
        writer.meta(&meta, false).unwrap();
        writer.kanji(&kanji).unwrap();
    };
    let in_memory = folder.new_file();
    let mut writer = Writer::new(&in_memory, None).unwrap();
    build(&mut writer);
    writer.finish(facts(), false).unwrap();
    let on_disk = folder.new_file();
    let mut writer = Writer::with_options(
        &on_disk,
        None,
        WriterOptions {
            sort_memory: 64,
            ..Default::default()
        },
    )
    .unwrap();
    build(&mut writer);
    writer.finish(facts(), false).unwrap();
    assert_eq!(fs::read(&in_memory).unwrap(), fs::read(&on_disk).unwrap());
    let names = [file_name(&in_memory) + ".", file_name(&on_disk) + "."];
    assert_eq!(
        Vec::<String>::new(),
        folder
            .list()
            .into_iter()
            .filter(|n| names.iter().any(|p| n.starts_with(p)))
            .collect::<Vec<_>>()
    );
    let d = DictionaryFile::open(&on_disk).unwrap();
    assert_eq!(rows.len(), d.find_terms(rows.iter().map(|r| r.reading.as_str()), "T", 0).unwrap().len());
    assert_eq!(
        meta.iter().filter(|m| m.expression == "語5").count(),
        d.find_term_meta(["語5"], "T", 0).unwrap().len()
    );
    let third = char::from_u32('一' as u32 + 3).unwrap().to_string();
    let found = d.find_kanji(&third, "T").unwrap();
    assert_eq!(1, found.len());
    assert_eq!(vec!["m3"], found[0].meanings);
    assert_eq!(vec![1u8], d.find_media("a.png").unwrap().unwrap().read().unwrap());
}

#[test]
fn filters_let_every_key_through_and_no_other_is_found() {
    let mut folder = Folder::new();
    let rows: Vec<TermEntry> = (0..3000).map(|i| term(&format!("語{i}"), &format!("ご{i}"), "[]")).collect();
    let meta: Vec<TermMeta> = (0..3000)
        .map(|i| TermMeta::new(format!("語{i}"), "freq", format!("[{i}]")))
        .collect();
    let file = write(
        &mut folder,
        |w| {
            w.terms(&rows).unwrap();
            w.meta(&meta, false).unwrap();
        },
        None,
    );
    let absent: Vec<String> = (0..1000).map(|i| format!("無{i}")).collect();
    let d = DictionaryFile::open(&file).unwrap();
    // A Bloom filter never says a key that's there isn't
    assert_eq!(rows.len(), d.find_terms(rows.iter().map(|r| r.expression.as_str()), "T", 0).unwrap().len());
    assert_eq!(rows.len(), d.find_terms(rows.iter().map(|r| r.reading.as_str()), "T", 0).unwrap().len());
    assert_eq!(
        meta.len(),
        d.find_term_meta(meta.iter().map(|m| m.expression.as_str()), "T", 0).unwrap().len()
    );
    assert!(d.find_terms(&absent, "T", 0).unwrap().is_empty());
    assert!(d.find_term_meta(&absent, "T", 0).unwrap().is_empty());
}

#[test]
fn a_failed_write_leaves_nothing() {
    let mut folder = Folder::new();
    let file = folder.new_file();
    {
        let mut writer = Writer::new(&file, None).unwrap();
        writer.terms(&[term("猫", "ねこ", "[]")]).unwrap();
    }
    assert!(!file.exists());
    let prefix = file_name(&file) + ".";
    assert_eq!(
        Vec::<String>::new(),
        folder.list().into_iter().filter(|n| n.starts_with(&prefix)).collect::<Vec<_>>()
    );
}

#[test]
fn leaves_out_forms_longer_than_the_longest_key() {
    let forms = vec!["食べさせられた", "食べる", "食"];
    assert!(matches!(fitting(&forms, 7), Cow::Borrowed(f) if std::ptr::eq(f, forms.as_slice())));
    assert_eq!(vec!["食べる", "食"], fitting(&forms, 3).into_owned());
    // Counted in code points: 𠮟 is two chars in Kotlin but one character
    assert_eq!(vec!["𠮟る"], fitting(&["𠮟る", "𠮟られる"], 2).into_owned());
}

/// A block whose header is longer than what's inflated first (thousands of empty glossaries),
/// which the Kotlin can't read: read here all the same
#[test]
fn a_block_of_many_tiny_glossaries_reads() {
    let mut folder = Folder::new();
    let rows: Vec<TermEntry> = (0..3000)
        .map(|i| term(&format!("語{i}"), &format!("ご{i}"), if i == 2999 { "[1]" } else { "" }))
        .collect();
    let file = write(&mut folder, |w| w.terms(&rows).unwrap(), None);
    let d = DictionaryFile::open(&file).unwrap();
    let found = d.find_terms(["語2999", "語5"], "T", 0).unwrap();
    let glossaries = d.glossaries(found.iter().map(|e| e.id)).unwrap();
    assert_eq!(
        vec!["", "[1]"],
        found.iter().map(|e| glossaries[&e.id].as_str()).collect::<Vec<_>>()
    );
}

#[test]
fn a_closed_file_gives_no_glossaries() {
    let mut folder = Folder::new();
    let file = write(&mut folder, |w| w.terms(&[term("猫", "ねこ", "[\"cat\"]")]).unwrap(), None);
    let d = DictionaryFile::open(&file).unwrap();
    let cat = d.find_terms(["猫"], "T", 0).unwrap();
    d.close();
    assert!(matches!(d.glossaries([cat[0].id]), Err(Error::Closed(_))));
}

#[path = "dictionary_file_cross_tests.rs"]
mod cross;

/// A small dictionary with every section: terms (with their meanings' words and a glossaries'
/// dictionary), meta, kanji and their meta, tags and an image
fn every_section(folder: &mut Folder) -> PathBuf {
    let file = folder.new_file();
    let rows: Vec<TermEntry> = (0..60)
        .map(|i| term_with(&format!("語{i}"), &format!("ご{i}"), &format!("[\"word number {i}\"]"), i as i64 / 3, 0, if i % 2 == 0 { "v1" } else { "★" }))
        .collect();
    let dictionary = train_dictionary(&rows.iter().map(|r| r.glossary.as_str()).collect::<Vec<_>>());
    let mut w = Writer::with_options(&file, dictionary, WriterOptions { meanings: true, ..Default::default() }).unwrap();
    w.terms(&rows).unwrap();
    w.media("img/a.png", &[1, 2, 3, 4], "image/png", (10, 20)).unwrap();
    w.meta(&[TermMeta::new("語1", "freq", "[5]"), TermMeta::new("語1", "pitch", r#"[{"reading":"ご1","pitches":[{"position":1}]}]"#)], false).unwrap();
    w.meta(&[TermMeta::new("猫", "freq", "[1]")], true).unwrap();
    w.kanji(&[KanjiEntry::new("猫", "ビョウ", "ねこ", "jouyou", vec!["cat".into()])]).unwrap();
    w.tags(&[TagInfo::new("v1", "partOfSpeech", 0, "ichidan verb", 0), TagInfo::new("★", "name", -1, "common", 10)]);
    w.finish(facts(), false).unwrap();
    file
}

/// Every way of reading `path`'s dictionary; how many of them failed. A lookup in a damaged file
/// may fail, but never panics.
fn read_every_way(path: &Path, folder: &mut Folder) -> usize {
    let Ok(d) = DictionaryFile::open(path) else { return 1 };
    let mut failed = 0;
    let mut count = |ok: bool| failed += usize::from(!ok);
    let _ = (d.facts(), d.numbered(), d.name_share(20), d.description(), d.target_language(), d.has_meanings(), d.portable_size());
    let terms = d.find_terms(["語1", "ご25", "語59", "nope"], "T", 0);
    count(terms.is_ok());
    count(d.glossaries(terms.unwrap_or_default().iter().map(|t| t.id)).is_ok());
    count(d.glossaries(0..60).is_ok());
    count(d.find_terms_by_sequence([0, 7, 19], "T", 0).is_ok());
    count(d.find_terms_by_affix("語1", false, 10, "T", 0).is_ok());
    count(d.build_reverse_keys().is_ok());
    count(d.find_terms_by_affix("9", true, 10, "T", 0).is_ok());
    count(d.find_terms_matching(&Wildcard::parse("語*5").unwrap(), 10, "T", 0).is_ok());
    count(d.find_keys("ご", false, 100, |_| true).is_ok());
    count(d.find_term_meta(["語1", "語2"], "T", 0).is_ok());
    count(d.find_kanji_meta("猫", "T", 0).is_ok());
    count(d.find_kanji("猫", "T").is_ok());
    count(d.find_tags(["v1", "★"], "T").is_ok());
    count(d.find_media("img/a.png").is_ok_and(|m| m.is_none_or(|m| m.read().is_ok())));
    count(d.find_terms_by_meaning(&["word", "numb"], true, 10, "T", 0).is_ok());
    count(d.meaning_word_count("number").is_ok());
    count(d.has_form("語5").is_ok());
    // An export of it, restored: restoring reads the term records too
    let mut exported = Vec::new();
    if d.write_portable(&mut exported).is_ok() {
        let portable = folder.new_file();
        fs::write(&portable, &exported).unwrap();
        let restored = folder.new_file();
        count(restore(&portable, &restored).is_ok_and(|_| DictionaryFile::open(&restored).is_ok_and(|r| r.find_terms(["語1"], "T", 0).is_ok())));
    }
    failed
}

/// Not in Kotlin's tests (the JVM throws where Rust would panic): a file cut short anywhere
/// can't be opened, and one with any byte changed opens or not but is read without a panic
#[test]
fn damaged_and_cut_files_are_errors_not_panics() {
    let mut folder = Folder::new();
    let file = every_section(&mut folder);
    let bytes = fs::read(&file).unwrap();
    assert_eq!(0, read_every_way(&file, &mut folder));
    let damaged = folder.new_file();
    for end in (0..bytes.len()).step_by(7).chain([bytes.len() - 1]) {
        fs::write(&damaged, &bytes[..end]).unwrap();
        let _ = fs::remove_file(beside(&damaged, "rev"));
        assert!(DictionaryFile::open(&damaged).is_err(), "cut at {end} of {}", bytes.len());
    }
    // Each byte changed, on 4 threads (a few thousand files)
    let failures: usize = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..4)
            .map(|thread| {
                let bytes = &bytes;
                scope.spawn(move || {
                    let mut folder = Folder::new();
                    let damaged = folder.new_file();
                    let mut failures = 0;
                    for at in (thread..bytes.len()).step_by(4) {
                        for change in [0xffu8, 0x80, 0x01] {
                            let mut copy = bytes.clone();
                            copy[at] ^= change;
                            fs::write(&damaged, &copy).unwrap();
                            let _ = fs::remove_file(beside(&damaged, "rev"));
                            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read_every_way(&damaged, &mut folder)));
                            failures += read.unwrap_or_else(|_| panic!("byte {at} of {} changed by {change:#x}", bytes.len()));
                        }
                    }
                    failures
                })
            })
            .collect();
        readers.into_iter().map(|r| r.join().unwrap()).sum()
    });
    // Most changes are seen (some fall in a string's text or the header's padding)
    assert!(failures > 0);
}
