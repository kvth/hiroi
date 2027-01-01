use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};

use indexmap::IndexMap;

use super::*;
use crate::dictionary::dictionary_settings::{AVERAGE, DictionarySettings};
use crate::dictionary::translator::{FrequencySort, Translator};
use crate::settings::memory_store::MemoryStore;
use crate::dictionary::zip_archive::{FileOptions, ZipWriter};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A folder of a test's own, deleted after it
struct Temp {
    root: PathBuf,
    /// The profile in use, for [Temp::db]
    profile: Arc<AtomicI32>,
}

impl Temp {
    fn new() -> Temp {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("hiroi-db-{}-{nanos}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
        fs::create_dir_all(&root).unwrap();
        Temp {
            root,
            profile: Arc::new(AtomicI32::new(0)),
        }
    }

    fn folder(&self) -> PathBuf {
        self.root.join("dictionaries")
    }

    fn db(&self) -> DictionaryDb {
        let profile = self.profile.clone();
        DictionaryDb::new(self.folder(), self.root.join("dictionaries.json"), move || profile.load(Ordering::SeqCst), |_| None)
    }

    fn set_profile(&self, id: i32) {
        self.profile.store(id, Ordering::SeqCst);
    }

    fn write_zip(&self, title: &str, files: &[(&str, String)]) -> PathBuf {
        let path = self.root.join(format!("{title}.zip"));
        let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, text) in files {
            zip.start_file(name, FileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    /// A Yomitan dictionary zip with `terms` (expression to definition), the `sequence` its index gives each
    fn zip_with(&self, title: &str, terms: &[(&str, &str)], styles: Option<&str>, sequence: impl Fn(usize) -> i64) -> PathBuf {
        let bank: Vec<String> = terms.iter().enumerate().map(|(i, (e, d))| format!("[\"{e}\",\"\",\"\",\"\",0,[\"{d}\"],{},\"\"]", sequence(i))).collect();
        let mut files = vec![
            ("index.json", format!(r#"{{"title":"{title}","revision":"1","format":3}}"#)),
            ("term_bank_1.json", format!("[{}]", bank.join(","))),
        ];
        if let Some(styles) = styles {
            files.push(("styles.css", styles.to_string()));
        }
        self.write_zip(title, &files)
    }

    fn zip(&self, title: &str, terms: &[(&str, &str)]) -> PathBuf {
        self.zip_with(title, terms, None, |_| 0)
    }

    /// A frequency list zip: 犬's `value`, of the `mode` its index says (none if None)
    fn frequency_zip(&self, title: &str, value: i32, mode: Option<&str>) -> PathBuf {
        let mode = mode.map(|m| format!(r#","frequencyMode":"{m}""#)).unwrap_or_default();
        self.write_zip(
            title,
            &[
                ("index.json", format!(r#"{{"title":"{title}","revision":"1","format":3{mode}}}"#)),
                ("term_meta_bank_1.json", format!(r#"[["犬","freq",{value}]]"#)),
            ],
        )
    }

    /// A name dictionary zip, as JMnedict: its terms have tags of category "name"
    fn names_zip(&self, title: &str) -> PathBuf {
        self.write_zip(
            title,
            &[
                ("index.json", format!(r#"{{"title":"{title}","revision":"1","format":3}}"#)),
                ("tag_bank_1.json", r#"[["fem","name",4,"female given name",0],["surname","name",4,"family or surname",0]]"#.to_string()),
                ("term_bank_1.json", r#"[["春","はる","fem","",0,["Haru"],0,""],["田中","たなか","surname","",0,["Tanaka"],0,""]]"#.to_string()),
            ],
        )
    }

    fn file_count(&self) -> usize {
        fs::read_dir(self.folder()).unwrap().count()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn import(db: &DictionaryDb, zip: &Path) -> DictionaryInfo {
    db.import(zip, &mut |_| {}).unwrap()
}

fn titles(db: &DictionaryDb) -> Vec<String> {
    db.dictionaries().into_iter().map(|d| d.title).collect()
}

fn enabled_titles(db: &DictionaryDb) -> Vec<String> {
    db.enabled_dictionaries().into_iter().map(|d| d.title).collect()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn glosses(db: &DictionaryDb, form: &str) -> Vec<String> {
    db.with_glossaries(db.find_terms(&[form]))
        .into_iter()
        .map(|e| e.glossary.trim_start_matches("[\"").trim_end_matches("\"]").to_string())
        .collect()
}

#[test]
fn results_are_sorted_by_the_lists_average_until_one_is_chosen() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("Words", &[("犬", "dog")]));
    import(&db, &temp.frequency_zip("JPDB", 100, Some("rank-based")));
    import(&db, &temp.frequency_zip("Counts", 5000, Some("occurrence-based")));
    import(&db, &temp.frequency_zip("BCCWJ", 300, None));
    let store = MemoryStore::new();
    let settings = DictionarySettings::new(&store);
    let average = |lists: &[&str]| FrequencySort {
        average: true,
        ..FrequencySort::of(strings(lists), true)
    };
    // The lists of ranks, counts left out
    assert_eq!(Some(average(&["JPDB", "BCCWJ"])), settings.frequency_sort(&db));
    settings.choose(&db, Some("Counts"));
    assert_eq!(Some(FrequencySort::new("Counts", false)), settings.frequency_sort(&db));
    settings.choose(&db, Some(AVERAGE));
    assert!(settings.frequency_sort(&db).unwrap().average);
    settings.choose(&db, Some(""));
    assert_eq!(None, settings.frequency_sort(&db));
    // A chosen list that's removed: the average again
    settings.choose(&db, Some("BCCWJ"));
    db.delete(db.dictionaries().iter().find(|d| d.title == "BCCWJ").unwrap().id).unwrap();
    assert_eq!(Some(average(&["JPDB"])), settings.frequency_sort(&db));

    // The first list, which was chosen for you before there was an average, becomes the average, once
    let before = MemoryStore::new();
    DictionarySettings::new(&before).set_sort_dictionary(Some("JPDB"));
    assert!(DictionarySettings::new(&before).frequency_sort(&db).unwrap().average);
    DictionarySettings::new(&before).choose(&db, Some("JPDB"));
    assert_eq!(Some(FrequencySort::new("JPDB", true)), DictionarySettings::new(&before).frequency_sort(&db));
    // Another list chosen stays chosen
    let chosen = MemoryStore::new();
    DictionarySettings::new(&chosen).set_sort_dictionary(Some("Counts"));
    assert_eq!(strings(&["Counts"]), DictionarySettings::new(&chosen).frequency_sort(&db).unwrap().dictionaries);
}

#[test]
fn the_word_in_short_tells_the_dictionaries_languages() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("Jitendex", &[("犬", "dog")]));
    import(&db, &temp.zip("和独大辞典", &[("犬", "Hund")]));
    import(&db, &temp.zip("Mine", &[("犬", "chien")]));
    import(&db, &temp.zip("Notes", &[("犬", "dog")]));
    let store = crate::settings::memory_store::MemoryStore::new();
    let settings = crate::dictionary::dictionary_settings::DictionarySettings::new(&store);
    // Wadoku by its title (its index.json doesn't say); a dictionary put in a language's tab is in that language, not in another tab
    settings.set_tab("Mine", Some("FR"), "EN");
    settings.set_tab("Notes", Some("Mine"), "EN");
    let expected: IndexMap<String, String> = [("Jitendex", "en"), ("和独大辞典", "de"), ("Mine", "fr"), ("Notes", "en")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(expected, crate::result_brief::languages(&db, &settings));
}

#[test]
fn kinds_are_detected_and_can_be_set() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("Words", &[("犬", "dog")]));
    import(&db, &temp.names_zip("Personal"));
    import(&db, &temp.zip("日本語文型辞典", &[("ばかりに", "just because")]));
    let kinds: IndexMap<String, DictionaryKind> = [
        ("Words".to_string(), DictionaryKind::Words),
        ("Personal".to_string(), DictionaryKind::Names),
        ("日本語文型辞典".to_string(), DictionaryKind::Grammar),
    ]
    .into_iter()
    .collect();
    assert_eq!(kinds, db.detected_kinds(true));

    let store = MemoryStore::new();
    let settings = DictionarySettings::new(&store);
    let map = |pairs: &[(&str, &str)]| pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<IndexMap<_, _>>();
    // A kind has its own tab, before the language's
    assert_eq!(map(&[("Words", "EN"), ("Personal", "名前"), ("日本語文型辞典", "文法")]), settings.tabs(&db));
    settings.set_kind("Personal", Some(DictionaryKind::Words), DictionaryKind::Names);
    assert_eq!(Some(&DictionaryKind::Words), settings.kinds(&db, true).get("Personal"));
    assert_eq!(Some(&"EN".to_string()), settings.tabs(&db).get("Personal"));
    // A tab chosen for it wins over its kind's
    settings.set_tab("日本語文型辞典", Some("JJ"), "文法");
    assert_eq!(Some(&"JJ".to_string()), settings.tabs(&db).get("日本語文型辞典"));
    // Setting the detected kind goes back to detecting it, and a new title keeps what was set
    settings.set_kind("Personal", Some(DictionaryKind::Names), DictionaryKind::Names);
    assert_eq!(IndexMap::<String, String>::new(), settings.kind_overrides());
    settings.set_kind("Words", Some(DictionaryKind::Encyclopedia), DictionaryKind::Words);
    settings.rename("Words", "Words 2");
    assert_eq!(map(&[("Words 2", "encyclopedia")]), settings.kind_overrides());
}

#[test]
fn tells_which_dictionaries_give_all_terms_one_sequence() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip_with("Numbered", &[("為る", "to do"), ("擦る", "to rub"), ("する", "to do")], None, |i| [1157170, 1595910, 1157170][i]));
    import(&db, &temp.zip("Zero", &[("為る", "tun"), ("擦る", "reiben")]));
    import(&db, &temp.zip_with("Ones", &[("する", "do"), ("擦る", "rub")], None, |_| 1));
    import(&db, &temp.zip_with("Single", &[("為る", "to do")], None, |_| 5));
    let expected: HashSet<String> = ["Zero", "Ones", "Single"].iter().map(|s| s.to_string()).collect();
    assert_eq!(expected, db.unnumbered_dictionaries());
}

#[test]
fn keeps_the_list_in_its_file() {
    let temp = Temp::new();
    let db = temp.db();
    let a = import(&db, &temp.zip_with("A", &[("犬", "dog")], Some(".a{}"), |_| 0));
    let b = import(&db, &temp.zip("B", &[("猫", "cat")]));
    import(&db, &temp.zip("C", &[("鳥", "bird")]));
    db.move_to(b.id, 0).unwrap();
    db.set_enabled(a.id, false).unwrap();

    // As another start of the app reads it
    let again = temp.db();
    assert_eq!(strings(&["B", "A", "C"]), titles(&again));
    assert_eq!(strings(&["B", "C"]), enabled_titles(&again));
    let styles: IndexMap<String, String> = [("A".to_string(), ".a{}".to_string())].into_iter().collect();
    assert_eq!(styles, again.styles());
    assert!(again.summary(a.id).unwrap().contains("\"title\":\"A\""));
    assert_eq!(1, again.dictionaries().iter().find(|d| d.title == "A").unwrap().terms);
    assert_eq!(strings(&["cat"]), glosses(&again, "猫"));
    // A dictionary that's off isn't searched
    assert!(again.find_terms(&["犬"]).is_empty());
}

/// Not a Kotlin test: a collection written ([DictionaryDb::export_collection], its entries'
/// sizes after their data) and read on another phone, as the app does through streams
#[test]
fn a_collection_written_here_is_read_there() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("A", &[("犬", "dog")]));
    let b = import(&db, &temp.zip("B", &[("猫", "cat")]));
    db.set_enabled(b.id, false).unwrap();
    let mut collection = Vec::new();
    let mut told = Vec::new();
    assert_eq!(2, db.export_collection(&mut collection, &mut |done, total| told.push((done, total))).unwrap());
    assert!(!told.is_empty());

    let there = Temp::new();
    let other = there.db();
    import(&other, &there.zip("A", &[("鳥", "bird")]));
    let mut read = 0;
    let result = other.import_collection(&collection[..], &mut |n| read = n).unwrap();
    assert_eq!(strings(&["B"]), result.added);
    assert_eq!(strings(&["A"]), result.skipped);
    assert_eq!(collection.len() as u64, read);
    assert_eq!(strings(&["A", "B"]), titles(&other));
    // B as it was there: off, with its words
    assert_eq!(strings(&["A"]), enabled_titles(&other));
    other.set_enabled(other.dictionaries()[1].id, true).unwrap();
    assert_eq!(strings(&["cat"]), glosses(&other, "猫"));
    assert_eq!(strings(&["bird"]), glosses(&other, "鳥"));
}

#[test]
fn deletes_a_dictionary_and_its_file() {
    let temp = Temp::new();
    let db = temp.db();
    let a = import(&db, &temp.zip("A", &[("犬", "dog")]));
    import(&db, &temp.zip("B", &[("猫", "cat")]));
    assert_eq!(2, temp.file_count());
    db.delete(a.id).unwrap();
    assert_eq!(strings(&["B"]), titles(&temp.db()));
    assert_eq!(1, temp.file_count());
}

#[test]
fn an_update_takes_the_old_ones_place_and_switch() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("A", &[("犬", "dog")]));
    let old = import(&db, &temp.zip("Jitendex 1", &[("猫", "cat")]));
    import(&db, &temp.zip("C", &[("鳥", "bird")]));
    db.set_enabled(old.id, false).unwrap();
    let new = db.replace(old.id, &temp.zip("Jitendex 2", &[("猫", "a cat")]), &mut |_| {}).unwrap();
    assert_eq!(strings(&["A", "Jitendex 2", "C"]), titles(&temp.db()));
    assert!(!new.enabled);
    assert!(temp.db().dictionaries().iter().all(|d| d.id != old.id));
}

#[test]
fn a_failed_update_leaves_the_old_one() {
    let temp = Temp::new();
    let db = temp.db();
    let old = import(&db, &temp.zip("A", &[("犬", "dog")]));
    let broken = temp.root.join("broken.zip");
    fs::write(&broken, "not a zip").unwrap();
    assert!(db.replace(old.id, &broken, &mut |_| {}).is_err());
    assert_eq!(strings(&["A"]), titles(&temp.db()));
}

#[test]
fn a_dictionary_is_imported_once() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("A", &[("犬", "dog")]));
    let again = temp.root.join("again");
    fs::create_dir_all(&again).unwrap();
    let second = again.join("A.zip");
    fs::rename(temp.zip("A", &[("猫", "cat")]), &second).unwrap();
    assert!(db.import(&second, &mut |_| {}).is_err());
    assert_eq!(strings(&["A"]), titles(&temp.db()));
}

#[test]
fn files_no_dictionary_has_are_deleted_on_first_use() {
    let temp = Temp::new();
    import(&temp.db(), &temp.zip("A", &[("犬", "dog")]));
    fs::write(temp.folder().join("left-by-an-import.hd.importing"), "").unwrap();
    assert_eq!(strings(&["A"]), titles(&temp.db()));
    assert_eq!(1, temp.file_count());
}

/// Words enough for many blocks of keys: 山, 川 and 山川 among kana
fn words_of_mountains_and_rivers() -> Vec<String> {
    (0..600)
        .map(|i| {
            let kana: String = [i / 26, i % 26].iter().map(|n| char::from_u32('あ' as u32 + n).unwrap()).collect();
            match i % 5 {
                0 => format!("{kana}山"),
                1 => format!("川{kana}"),
                2 => format!("{kana}山川"),
                3 => format!("山{kana}山"),
                _ => kana,
            }
        })
        .collect()
}

#[test]
fn a_kanjis_words_are_found_by_its_keys() {
    let temp = Temp::new();
    let db = temp.db();
    let words = words_of_mountains_and_rivers();
    let terms: Vec<(&str, &str)> = words.iter().map(|w| (w.as_str(), "x")).collect();
    import(&db, &temp.zip("A", &terms));
    import(&db, &temp.zip("B", &[("火山", "volcano")]));
    let having = |text: &str| words.iter().filter(|w| w.contains(text)).cloned().collect::<HashSet<_>>();
    let found = |db: &DictionaryDb, text: &str| {
        let keys = db.find_keys_with(text, &|title| title == "A");
        assert_eq!(keys.len(), keys.iter().collect::<HashSet<_>>().len());
        keys.into_iter().collect::<HashSet<_>>()
    };
    // Kana are looked for in every key, nothing's made for them
    assert_eq!(having("い"), found(&db, "い"));
    assert_eq!(2, temp.file_count());
    // Kanji make the keys of the dictionary searched, and only its
    for text in ["山", "川", "山川", "あ山", "川い", "川山", "谷", "山谷"] {
        assert_eq!(having(text), found(&db, text), "{text}");
    }
    assert_eq!(3, temp.file_count());
    // A word matched inside goes by them as well, the shortest first
    let matching = |db: &DictionaryDb| db.find_terms_matching(&Wildcard::new("*山川*"), 1000).into_iter().map(|e| e.expression).collect::<HashSet<_>>();
    assert_eq!(having("山川"), matching(&db));
    assert_eq!(4, temp.file_count());
    assert_eq!("火山", db.find_terms_matching(&Wildcard::new("*山*"), 1)[0].expression);

    // They stay, and one that's damaged is made again
    let kept = temp.db();
    assert_eq!(strings(&["A", "B"]), titles(&kept));
    assert_eq!(4, temp.file_count());
    let files: Vec<PathBuf> = fs::read_dir(temp.folder()).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "kanji")).collect();
    assert_eq!(2, files.len());
    for f in &files {
        fs::remove_file(f).unwrap();
        fs::write(f, "not these").unwrap();
    }
    let again = temp.db();
    assert_eq!(having("山川"), found(&again, "山川"));
    assert_eq!(having("山川"), matching(&again));
    assert!(files.iter().all(|f| fs::read(f).unwrap() != b"not these"));

    // A dictionary deleted takes its own with it
    let b = again.dictionaries().into_iter().find(|d| d.title == "B").unwrap();
    again.delete(b.id).unwrap();
    assert_eq!(2, temp.file_count());
}

#[test]
fn each_profile_has_its_own_order_and_switches() {
    let temp = Temp::new();
    let db = temp.db();
    let a = import(&db, &temp.zip("A", &[("犬", "dog")]));
    let b = import(&db, &temp.zip("B", &[("猫", "cat")]));
    db.set_enabled(b.id, false).unwrap();
    db.copy_profile(0, 2).unwrap();
    temp.set_profile(2);
    // A copy starts as the profile it's of
    assert_eq!(strings(&["A", "B"]), titles(&db));
    assert_eq!(strings(&["A"]), enabled_titles(&db));
    db.move_to(b.id, 0).unwrap();
    db.set_enabled(b.id, true).unwrap();
    db.set_enabled(a.id, false).unwrap();
    assert_eq!(strings(&["B", "A"]), titles(&temp.db()));
    assert_eq!(strings(&["cat"]), glosses(&temp.db(), "猫"));
    assert!(temp.db().find_terms(&["犬"]).is_empty());
    // Profile 0 is as it was
    temp.set_profile(0);
    assert_eq!(strings(&["A", "B"]), titles(&temp.db()));
    assert_eq!(strings(&["A"]), enabled_titles(&temp.db()));
    assert!(temp.db().find_terms(&["猫"]).is_empty());
}

#[test]
fn new_dictionaries_go_last_in_every_profile() {
    let temp = Temp::new();
    let db = temp.db();
    let a = import(&db, &temp.zip("A", &[("犬", "dog")]));
    import(&db, &temp.zip("B", &[("猫", "cat")]));
    db.copy_profile(0, 2).unwrap();
    temp.set_profile(2);
    db.move_to(a.id, 1).unwrap();
    import(&db, &temp.zip("C", &[("鳥", "bird")]));
    assert_eq!(strings(&["B", "A", "C"]), titles(&temp.db()));
    assert!(temp.db().dictionaries().iter().all(|d| d.enabled));
    temp.set_profile(0);
    assert_eq!(strings(&["A", "B", "C"]), titles(&temp.db()));
}

#[test]
fn an_update_takes_the_old_ones_place_and_switch_in_every_profile() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("A", &[("犬", "dog")]));
    let old = import(&db, &temp.zip("Jitendex 1", &[("猫", "cat")]));
    import(&db, &temp.zip("C", &[("鳥", "bird")]));
    db.copy_profile(0, 2).unwrap();
    temp.set_profile(2);
    db.move_to(old.id, 2).unwrap();
    db.set_enabled(old.id, false).unwrap();
    temp.set_profile(0);
    db.replace(old.id, &temp.zip("Jitendex 2", &[("猫", "a cat")]), &mut |_| {}).unwrap();
    assert_eq!(strings(&["A", "Jitendex 2", "C"]), titles(&temp.db()));
    assert!(temp.db().dictionaries().iter().all(|d| d.enabled));
    temp.set_profile(2);
    assert_eq!(strings(&["A", "C", "Jitendex 2"]), titles(&temp.db()));
    assert!(!temp.db().dictionaries().last().unwrap().enabled);
}

#[test]
fn a_deleted_dictionary_leaves_no_trace_in_profiles() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("A", &[("犬", "dog")]));
    let b = import(&db, &temp.zip("B", &[("猫", "cat")]));
    db.copy_profile(0, 2).unwrap();
    temp.set_profile(2);
    db.set_enabled(b.id, false).unwrap();
    db.delete(b.id).unwrap();
    // Its id is given out again, to a dictionary that's on
    let c = import(&db, &temp.zip("C", &[("鳥", "bird")]));
    assert_eq!(b.id, c.id);
    assert!(temp.db().dictionaries().iter().all(|d| d.enabled));
}

#[test]
fn a_removed_profile_forgets_its_order() {
    let temp = Temp::new();
    let db = temp.db();
    let a = import(&db, &temp.zip("A", &[("犬", "dog")]));
    import(&db, &temp.zip("B", &[("猫", "cat")]));
    temp.set_profile(2);
    db.move_to(a.id, 1).unwrap();
    assert_eq!(strings(&["B", "A"]), titles(&temp.db()));
    db.remove_profile(2).unwrap();
    // A profile without an order of its own has profile 0's
    assert_eq!(strings(&["A", "B"]), titles(&temp.db()));
}

#[test]
fn a_settings_file_puts_the_order_of_the_profile_its_for() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("A", &[("犬", "dog")]));
    import(&db, &temp.zip("B", &[("猫", "cat")]));
    let states = [DictionaryState::new("B", false), DictionaryState::new("X", true)];
    assert_eq!(strings(&["X"]), db.apply_order(&states, 3).unwrap());
    temp.set_profile(3);
    assert_eq!(strings(&["B", "A"]), titles(&temp.db()));
    assert_eq!(strings(&["A"]), enabled_titles(&temp.db()));
    assert_eq!(strings(&["A", "B"]), temp.db().dictionaries_of(0).into_iter().map(|d| d.title).collect::<Vec<_>>());
}

#[test]
fn a_scoped_view_searches_only_the_dictionaries_chosen() {
    let temp = Temp::new();
    let db = temp.db();
    import(&db, &temp.zip("A", &[("犬", "dog"), ("犬小", "small dog"), ("犬小屋", "kennel")]));
    import(&db, &temp.zip("B", &[("犬", "Hund"), ("犬小屋番", "Hundehüttenwächter")]));
    let only = |titles: &[&str]| titles.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
    let b = db.scoped(only(&["B"]));
    let dictionaries = |entries: Vec<TermEntry>| entries.into_iter().map(|e| e.dictionary).collect::<Vec<_>>();
    assert_eq!(strings(&["A", "B"]), dictionaries(db.find_terms(&["犬"])));
    assert_eq!(strings(&["B"]), dictionaries(b.find_terms(&["犬"])));
    // The limit is filled from the dictionaries chosen alone, which A's shorter words would take otherwise
    assert!(db.find_terms_by_affix("犬小", false, 2).iter().all(|e| e.dictionary != "B"));
    let expressions = |entries: Vec<TermEntry>| entries.into_iter().map(|e| e.expression).collect::<Vec<_>>();
    assert_eq!(strings(&["犬小屋番"]), expressions(b.find_terms_by_affix("犬小", false, 2)));
    assert_eq!(strings(&["犬小屋番"]), expressions(b.find_terms_matching(&Wildcard::new("*屋*"), 10)));
    assert_eq!(only(&["犬"]), b.existing_forms(&["犬", "犬小"]));
    assert_eq!(only(&["A"]), db.scoped(only(&["A"])).find_terms_by_meaning("kennel", 10).into_iter().map(|(e, _)| e.dictionary).collect::<HashSet<_>>());
    assert!(b.find_terms_by_meaning("kennel", 10).is_empty());
    assert!(db.meaning_search_available(Some(&only(&["B"]))));
    // Every key with a text, wherever it has it, each once; of those dictionaries that are to be searched
    assert_eq!(only(&["犬小", "犬小屋", "犬小屋番"]), db.find_keys_with("小", &|_| true).into_iter().collect::<HashSet<_>>());
    assert_eq!(1, db.find_keys_with("犬", &|_| true).iter().filter(|k| *k == "犬").count());
    assert_eq!(strings(&["犬小屋番"]), db.find_keys_with("番", &|_| true));
    assert!(db.find_keys_with("番", &|title| title == "A").is_empty());
    assert_eq!(strings(&["犬小屋番"]), b.find_keys_with("屋", &|_| true));
    assert!(db.find_keys_with("猫", &|_| true).is_empty());
    // One turned off isn't searched, chosen or not
    db.set_enabled(db.dictionaries().iter().find(|d| d.title == "B").unwrap().id, false).unwrap();
    assert!(b.find_terms(&["犬"]).is_empty());
}

#[test]
fn names_show_when_only_they_are_searched() {
    let temp = Temp::new();
    let db = Arc::new(temp.db());
    import(&db, &temp.zip("Words", &[("春", "spring")]));
    import(&db, &temp.names_zip("Personal"));
    let store = MemoryStore::new();
    let settings = DictionarySettings::new(&store);
    let kinds: std::collections::HashMap<String, DictionaryKind> = settings.kinds(&db, true).into_iter().collect();
    let dictionaries = |store: &dyn DictionaryStore| {
        let kinds = kinds.clone();
        Translator::new(store)
            .with_kinds(move || kinds.clone())
            .look_up("春", 0)
            .map(|r| r.terms)
            .unwrap_or_default()
            .iter()
            .flat_map(|t| t.definitions().into_iter().map(|d| d.entry.dictionary))
            .collect::<Vec<_>>()
    };
    // A word matches, so the name isn't shown…
    assert_eq!(strings(&["Words"]), dictionaries(&*db));
    // …unless only names are searched
    let names = db.scoped(["Personal".to_string()].into_iter().collect());
    assert_eq!(strings(&["Personal"]), dictionaries(&names));
}

// ---- Reading what the Kotlin wrote, the golden comparison and the benchmark ---------------------

#[test]
fn reads_the_kotlins_list() {
    // As DictionaryDb.kt writes it (org.json's toString(1)), with a profile of its own
    let temp = Temp::new();
    fs::create_dir_all(temp.folder()).unwrap();
    let list = r#"{
 "version": 1,
 "profiles": {"2": {
  "order": [2, 1],
  "off": [1]
 }},
 "dictionaries": [
  {
   "id": 1,
   "title": "A",
   "revision": "1",
   "file": "a.hd",
   "enabled": true,
   "terms": 3,
   "meta": 0,
   "kanji": 0,
   "frequencies": 0,
   "frequencyMode": null,
   "images": 0,
   "forms": null,
   "styles": ".a{}",
   "index": "{\"title\":\"A\"}"
  },
  {
   "id": 2,
   "title": "B",
   "file": "b.hd",
   "enabled": false,
   "terms": 1,
   "forms": 2
  }
 ]
}"#;
    fs::write(temp.root.join("dictionaries.json"), list).unwrap();
    let db = temp.db();
    assert_eq!(strings(&["A", "B"]), titles(&db));
    assert_eq!(strings(&["A"]), enabled_titles(&db));
    let b = db.dictionaries().into_iter().find(|d| d.title == "B").unwrap();
    assert_eq!((String::new(), Some(2), 1), (b.revision, b.forms, b.terms));
    temp.set_profile(2);
    assert_eq!(strings(&["B", "A"]), titles(&db));
    assert_eq!(strings(&["B"]), enabled_titles(&db));
    // And writes it back so the Kotlin reads it
    db.set_enabled(1, true).unwrap();
    let written: serde_json::Value = serde_json::from_str(&fs::read_to_string(temp.root.join("dictionaries.json")).unwrap()).unwrap();
    assert_eq!(serde_json::json!([2, 1]), written["profiles"]["2"]["order"]);
    assert_eq!(serde_json::json!([]), written["profiles"]["2"]["off"]);
    assert_eq!(serde_json::json!("{\"title\":\"A\"}"), written["dictionaries"][0]["index"]);
    assert_eq!(serde_json::Value::Null, written["dictionaries"][0]["forms"]);
}

/// The queries of the golden file (`HIROI_GOLDEN_QUERIES`), as GoldenLookups.kt reads them
fn queries(path: &str) -> Vec<String> {
    fs::read_to_string(path).unwrap().lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect()
}

fn result_json(r: &crate::dictionary::translator::LookupResult) -> serde_json::Value {
    use serde_json::json;
    let entry = |e: &TermEntry| {
        json!({
            "expression": e.expression, "reading": e.reading, "dictionary": e.dictionary,
            "definitionTags": e.definition_tags, "termTags": e.term_tags, "rules": e.rules,
            "score": e.score, "sequence": e.sequence, "glossary": e.glossary,
        })
    };
    json!({
        "start": r.start,
        "end": r.end,
        "kanji": r.kanji.iter().map(|k| format!("{}|{}", k.character, k.dictionary)).collect::<Vec<_>>(),
        "sections": r.sections.iter().map(|s| json!({
            "first": s.first, "title": s.title, "words": s.words, "count": s.count, "tiles": s.tiles, "results": s.results,
        })).collect::<Vec<_>>(),
        "terms": r.terms.iter().map(|t| json!({
            "expression": t.expression,
            "reading": t.reading,
            "source": t.source,
            "inflections": t.inflections,
            "deinflected": t.deinflected,
            "transformed": t.transformed,
            "headwords": t.headwords.iter().map(|h| format!("{}|{}|{}", h.expression, h.reading, h.primary)).collect::<Vec<_>>(),
            "spellingOf": t.spelling_of.as_ref().map(|h| format!("{}|{}", h.expression, h.reading)),
            "kanji": t.kanji.iter().map(|k| k.character.clone()).collect::<Vec<_>>(),
            "meta": t.meta.len(),
            "entries": t.entries.iter().map(entry).collect::<Vec<_>>(),
            "more": t.more.iter().map(entry).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// GoldenLookups.kt's lines from the Rust port, reading the dictionaries in `folder`
fn golden_lines(folder: &Path, queries: &[String]) -> Vec<serde_json::Value> {
    use crate::dictionary::translator::SectionTitles;
    let db = Arc::new(DictionaryDb::new(folder.join("dictionaries"), folder.join("dictionaries.json"), || 0, |_| None));
    let kinds: std::collections::HashMap<String, DictionaryKind> = db.detected_kinds(true).into_iter().collect();
    let translator = Translator::new(db.clone()).with_kinds(move || kinds.clone());
    let titles = SectionTitles {
        japanese: Box::new(|k| format!("Japanese: {k}")),
        meaning: "Meaning".to_string(),
        did_you_mean: Box::new(|s| format!("Did you mean {s}?")),
    };
    let mut times: IndexMap<&str, (usize, std::time::Duration)> = IndexMap::new();
    let lines = queries
        .iter()
        .map(|q| {
            let started = std::time::Instant::now();
            let line = golden_line(&translator, &titles, q);
            let time = times.entry(if line["mode"] == "lookUp" { "lookUp" } else if line["mode"] == "latin" { "latin" } else { "wildcard" }).or_default();
            time.0 += 1;
            time.1 += started.elapsed();
            line
        })
        .collect();
    for (mode, (n, time)) in &times {
        eprintln!("    {mode}: {n} in {time:?}");
    }
    lines
}

fn golden_line<S: DictionaryStore>(translator: &Translator<S>, titles: &crate::dictionary::translator::SectionTitles, q: &String) -> serde_json::Value {
    use crate::dictionary::translator::WordsWith;
    use crate::japanese::romaji;
    use serde_json::json;
    {
        {
            if let Some(wildcard) = Wildcard::parse(q) {
                return json!({"q": q, "mode": "wildcard", "result": result_json(&translator.look_up_wildcard_pattern(&wildcard))});
            }
            if romaji::has_romaji(q) && q.is_ascii() {
                let kana = Some(romaji::to_kana(&q.to_lowercase())).filter(|k| !k.is_empty() && !k.chars().any(|c| c.is_ascii_lowercase()));
                return json!({"q": q, "mode": "latin", "kana": kana, "result": result_json(&translator.look_up_latin(q, kana.as_deref(), true, titles))});
            }
            let mut line = json!({"q": q, "mode": "lookUp", "result": translator.look_up(q, 0).as_ref().map(result_json)});
            if q.encode_utf16().count() <= 2 && WordsWith::searched(q) {
                let with = translator.words_with(q, 5);
                let heads = |h: &[crate::dictionary::translator::Headword]| h.iter().map(|h| format!("{}|{}", h.expression, h.reading)).collect::<Vec<_>>();
                line["with"] = json!({"starting": heads(&with.starting), "ending": heads(&with.ending), "inside": heads(&with.inside)});
            }
            line
        }
    }
}

/// With HIROI_GOLDEN_DB (a folder GoldenLookups.kt read: dictionaries.json and dictionaries/, as
/// ImportDictionaries.kt writes it), HIROI_GOLDEN_QUERIES and HIROI_GOLDEN_KOTLIN (its output):
/// the Rust port's lookups of the same dictionaries must give the same results, line by line.
/// HIROI_GOLDEN_OUT writes the Rust's lines there too. The Kotlin tools went with the Kotlin core
/// (Android stage 3 phase F): their outputs come from a checkout before it.
#[test]
fn golden_lookups_are_the_kotlins() {
    let (Ok(folder), Ok(queries_file), Ok(kotlin)) = (std::env::var("HIROI_GOLDEN_DB"), std::env::var("HIROI_GOLDEN_QUERIES"), std::env::var("HIROI_GOLDEN_KOTLIN")) else {
        return;
    };
    let queries = queries(&queries_file);
    let started = std::time::Instant::now();
    let lines = golden_lines(Path::new(&folder), &queries);
    eprintln!("    {} golden queries in {:?}", queries.len(), started.elapsed());
    if let Ok(out) = std::env::var("HIROI_GOLDEN_OUT") {
        let text: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        fs::write(out, text.join("\n") + "\n").unwrap();
    }
    let expected: Vec<serde_json::Value> = fs::read_to_string(kotlin).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(expected.len(), lines.len());
    let mut differ = Vec::new();
    for (k, r) in expected.iter().zip(&lines) {
        // Glossaries Kotlin wrote again (those of forms of other words left out) have their keys in
        // the JVM's org.json order (a HashMap's; Android's keeps them as they came, as this does)
        if normalized(k) != normalized(r) {
            differ.push(k["q"].as_str().unwrap_or("").to_string());
        }
    }
    assert!(differ.is_empty(), "{} of {} differ: {:?}", differ.len(), lines.len(), differ);
}

/// `line` with its glossaries as JSON, which compares objects whatever their keys' order
fn normalized(line: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match line {
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, v)| {
                    let v = match (k.as_str(), v) {
                        ("glossary", Value::String(s)) => serde_json::from_str(s).unwrap_or_else(|_| v.clone()),
                        _ => normalized(v),
                    };
                    (k.clone(), v)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(normalized).collect()),
        _ => line.clone(),
    }
}

/// With HIROI_JITENDEX (a Jitendex zip) and HIROI_BENCH_DIR (a scratch folder): imports it, times
/// that and lookups of the golden queries (HIROI_GOLDEN_QUERIES) or a few words. Release mode.
#[test]
fn benchmark_jitendex() {
    let (Ok(zip), Ok(dir)) = (std::env::var("HIROI_JITENDEX"), std::env::var("HIROI_BENCH_DIR")) else { return };
    let dir = PathBuf::from(dir).join("rust-db");
    // HIROI_BENCH_REUSE: the lookups only, of what an earlier run kept (HIROI_BENCH_KEEP)
    let reuse = std::env::var("HIROI_BENCH_REUSE").is_ok() && dir.join("dictionaries.json").is_file();
    if !reuse {
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
    }
    let db = Arc::new(DictionaryDb::new(dir.join("dictionaries"), dir.join("dictionaries.json"), || 0, crate::dictionary::raster_header::size));
    if !reuse {
        let started = std::time::Instant::now();
        let info = db.import(Path::new(&zip), &mut |_| {}).unwrap();
        eprintln!("    {}: {} terms imported in {} ms", info.title, info.terms, started.elapsed().as_millis());
    }
    let words: Vec<String> = match std::env::var("HIROI_GOLDEN_QUERIES") {
        Ok(q) => queries(&q).into_iter().filter(|q| Wildcard::parse(q).is_none() && !crate::japanese::romaji::has_romaji(q)).collect(),
        Err(_) => strings(&["食べさせられた", "日本語を勉強しています", "行かなかった", "猫", "ありがとう"]),
    };
    let kinds: std::collections::HashMap<String, DictionaryKind> = db.detected_kinds(true).into_iter().collect();
    let translator = Translator::new(db.clone()).with_kinds(move || kinds.clone());
    for _ in 0..5 {
        for w in &words {
            translator.look_up(w, 0);
        }
    }
    let rounds: usize = std::env::var("HIROI_BENCH_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(20);
    let started = std::time::Instant::now();
    for _ in 0..rounds {
        for w in &words {
            translator.look_up(w, 0);
        }
    }
    let each = started.elapsed().as_secs_f64() * 1000.0 / (rounds * words.len()) as f64;
    eprintln!("    {} lookups × {rounds} rounds: {each:.3} ms a lookup", words.len());
    if std::env::var("HIROI_BENCH_KEEP").is_err() {
        drop(translator);
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn chunks_prepared_by_helpers_are_written_in_their_order() {
    for helpers in [0, 1, 3] {
        let mut order = Vec::new();
        let read = |each: &mut dyn FnMut(Vec<u32>) -> Result<()>| -> Result<()> {
            for i in 0..40u32 {
                each(vec![i; 40 - i as usize])?;
            }
            Ok(())
        };
        // The first chunks take longest, so helpers finish later ones first
        let prepare = |rows: Vec<u32>| {
            std::thread::sleep(std::time::Duration::from_micros(rows.len() as u64 * 50));
            Part::Tags(vec![TagInfo::new(rows[0].to_string(), "", 0, "", 0)])
        };
        let mut send = |part: Part| {
            if let Part::Tags(tags) = part {
                order.push(tags[0].name.parse::<u32>().unwrap());
            }
            Ok(())
        };
        in_chunks(helpers, read, prepare, &mut send).unwrap();
        assert_eq!((0..40).collect::<Vec<u32>>(), order, "{helpers} helpers");
    }
}

/// The one dictionary file in the folder that isn't in `before`
fn new_file(temp: &Temp, before: &HashSet<PathBuf>) -> PathBuf {
    let files: Vec<PathBuf> = fs::read_dir(temp.folder()).unwrap().map(|e| e.unwrap().path()).filter(|p| !before.contains(p)).collect();
    assert_eq!(1, files.len(), "{files:?}");
    files.into_iter().next().unwrap()
}

fn folder_files(temp: &Temp) -> HashSet<PathBuf> {
    fs::read_dir(temp.folder()).map(|d| d.map(|e| e.unwrap().path()).collect()).unwrap_or_default()
}

#[test]
fn says_which_dictionaries_cant_be_opened_until_theyre_deleted() {
    let temp = Temp::new();
    let db = temp.db();
    let a = import(&db, &temp.zip("A", &[("犬", "dog")]));
    let a_file = new_file(&temp, &HashSet::new());
    import(&db, &temp.zip("B", &[("猫", "cat")]));
    assert_eq!(Vec::<(i64, DictionaryProblem)>::new(), temp.db().problems());
    // Cut short, as by a copy that didn't finish
    let bytes = fs::read(&a_file).unwrap();
    fs::write(&a_file, &bytes[..bytes.len() / 2]).unwrap();
    let db = temp.db();
    let problems = db.problems();
    assert_eq!(1, problems.len(), "{problems:?}");
    assert_eq!(a.id, problems[0].0);
    assert_eq!("unopenable", problems[0].1.kind());
    assert!(problems[0].1.reason().contains(".hd "), "{problems:?}");
    // Lookups leave it out and still find the others' words; the list still has it
    assert!(glosses(&db, "犬").is_empty());
    assert_eq!(strings(&["cat"]), glosses(&db, "猫"));
    assert_eq!(strings(&["A", "B"]), titles(&db));
    db.delete(a.id).unwrap();
    assert!(db.problems().is_empty());
}

#[test]
fn says_which_dictionaries_a_lookup_found_damaged() {
    let temp = Temp::new();
    let db = temp.db();
    let a = import(&db, &temp.zip("A", &[("犬", "dog"), ("猫", "cat"), ("鳥", "bird")]));
    let file = new_file(&temp, &HashSet::new());
    let before = folder_files(&temp);
    let bytes = fs::read(&file).unwrap();
    // A byte changed where the file opens but a lookup of 犬 can't read it
    let mut found = None;
    for at in (0..bytes.len()).rev() {
        let mut changed = bytes.clone();
        changed[at] ^= 0xff;
        fs::write(&file, &changed).unwrap();
        let db = temp.db();
        if !db.problems().is_empty() {
            continue;
        }
        let _ = glosses(&db, "犬");
        let problems = db.problems();
        if !problems.is_empty() {
            found = Some(problems);
            break;
        }
    }
    let problems = found.expect("a byte a lookup finds damaged");
    assert_eq!(a.id, problems[0].0);
    assert_eq!("damaged", problems[0].1.kind());
    assert!(problems[0].1.reason().contains("damaged"), "{problems:?}");
    assert_eq!(before, folder_files(&temp));
}
