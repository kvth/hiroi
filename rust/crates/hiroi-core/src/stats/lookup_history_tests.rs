use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// A folder of its own for a test (JUnit's TemporaryFolder), removed after it
pub(crate) struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "hiroi-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn at(date: &str) -> i64 {
    at_hour(date, 12)
}

fn at_hour(date: &str, hour: i64) -> i64 {
    LocalDate::parse(date).unwrap().start_of_day_millis(&Zone::UTC) + hour * 3_600_000
}

fn names(words: &[WordStats]) -> Vec<&str> {
    words.iter().map(|w| w.word.as_str()).collect()
}

#[test]
fn counts_lookups_and_cards_per_word_and_keeps_them_in_the_file() {
    let temp = TempDir::new("lookups");
    let file = temp.0.join("lookups.tsv");
    let history = LookupHistory::new(&file);
    history.looked_up("食べる", "たべる", at("2026-11-01"));
    history.looked_up("食べる", "たべる", at("2026-11-03"));
    history.looked_up("猫", "ねこ", at("2026-11-02"));
    history.card_added("食べる", "たべる", at("2026-11-03"));
    history.card_added("犬", "いぬ", at("2026-11-04"));
    let again = LookupHistory::new(&file);
    assert_eq!(
        Some(WordStats::new("食べる", "たべる", 2, at("2026-11-01"), at("2026-11-03"), 1)),
        again.stats("食べる")
    );
    // A card's time isn't a lookup's
    history.card_added("猫", "ねこ", at("2026-11-05"));
    assert_eq!(Some(at("2026-11-02")), history.stats("猫").map(|s| s.last));
    history.looked_up("犬", "いぬ", at("2026-11-06"));
    assert_eq!(
        Some(WordStats::new("犬", "いぬ", 1, at("2026-11-06"), at("2026-11-06"), 1)),
        history.stats("犬")
    );
    assert_eq!(
        Some(WordStats::new("犬", "いぬ", 0, at("2026-11-04"), at("2026-11-04"), 1)),
        again.stats("犬")
    );
    assert_eq!(None, again.stats("鳥"));
    // Most looked up first, then the one looked up last
    assert_eq!(vec!["食べる", "猫", "犬"], names(&again.words()));
}

#[test]
fn finds_the_words_looked_up_often_without_a_card() {
    let temp = TempDir::new("lookups");
    let history = LookupHistory::new(temp.0.join("lookups.tsv"));
    for i in 0..3 {
        history.looked_up("食べる", "たべる", i);
    }
    for i in 0..3 {
        history.looked_up("猫", "ねこ", i);
    }
    for i in 0..2 {
        history.looked_up("犬", "いぬ", i);
    }
    history.card_added("猫", "ねこ", now_millis());
    let keys = |min| history.looked_up_at_least(min).into_keys().collect::<IndexSet<_>>();
    assert_eq!(IndexSet::from(["食べる".to_string()]), keys(3));
    assert_eq!(IndexSet::from(["食べる".to_string(), "犬".to_string()]), keys(2));
}

#[test]
fn counts_by_period_in_local_days() {
    let temp = TempDir::new("lookups");
    let history = LookupHistory::new(temp.0.join("lookups.tsv"));
    history.looked_up("猫", "ねこ", at("2026-10-01"));
    history.looked_up("食べる", "たべる", at_hour("2026-11-24", 0));
    history.looked_up("食べる", "たべる", at_hour("2026-11-29", 8));
    history.looked_up("犬", "いぬ", at_hour("2026-11-29", 9));
    history.card_added("犬", "いぬ", at_hour("2026-11-29", 10));
    let today = LocalDate::parse("2026-11-30").unwrap();
    assert_eq!(PeriodStats::new(0, 0, 0), history.period(Some(1), today, &Zone::UTC));
    assert_eq!(PeriodStats::new(2, 2, 1), history.period(Some(2), today, &Zone::UTC));
    assert_eq!(PeriodStats::new(3, 2, 1), history.period(Some(7), today, &Zone::UTC));
    assert_eq!(PeriodStats::new(4, 3, 1), history.period(None, today, &Zone::UTC));
}

#[test]
fn skips_lines_it_cant_read_and_clears() {
    let temp = TempDir::new("lookups");
    let file = temp.0.join("lookups.tsv");
    fs::write(&file, "1\tL\t猫\tねこ\nnonsense\n2\tX\t犬\t\n3\tL\t\t\n4\tC\t猫\n").unwrap();
    let history = LookupHistory::new(&file);
    assert_eq!(vec![WordStats::new("猫", "ねこ", 1, 1, 1, 1)], history.words());
    let changed = Arc::new(AtomicUsize::new(0));
    let counter = changed.clone();
    history.add_listener(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    history.looked_up("犬\t", "いぬ\n", now_millis());
    assert_eq!(Some("いぬ".to_string()), history.stats("犬").map(|s| s.reading));
    history.clear();
    assert_eq!(2, changed.load(Ordering::SeqCst));
    assert_eq!(Vec::<WordStats>::new(), history.words());
    assert_eq!(Vec::<WordStats>::new(), LookupHistory::new(&file).words());
}

#[test]
fn lookups_from_another_phone_are_added_once() {
    let temp = TempDir::new("lookups");
    let file = temp.0.join("lookups.tsv");
    let here = LookupHistory::new(&file);
    here.looked_up("猫", "ねこ", at("2026-11-01"));
    here.looked_up("犬", "いぬ", at("2026-11-03"));
    let there = LookupHistory::new(temp.0.join("there.tsv"));
    there.looked_up("猫", "ねこ", at("2026-11-01"));
    there.looked_up("猫", "ねこ", at("2026-11-02"));
    there.card_added("猫", "ねこ", at("2026-11-04"));
    assert_eq!(PeriodStats::new(2, 1, 1), summary(&(there.text() + "nonsense\n")));
    let changed = Arc::new(AtomicUsize::new(0));
    let counter = changed.clone();
    here.add_listener(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(2, here.merge(&there.text()));
    assert_eq!(1, changed.load(Ordering::SeqCst));
    assert_eq!(
        Some(WordStats::new("猫", "ねこ", 2, at("2026-11-01"), at("2026-11-02"), 1)),
        here.stats("猫")
    );
    // In the file, in order of time
    let again = LookupHistory::new(&file);
    assert_eq!(here.words(), again.words());
    let times: Vec<i64> = fs::read_to_string(&file)
        .unwrap()
        .lines()
        .map(|l| l.split('\t').next().unwrap().parse().unwrap())
        .collect();
    assert_eq!(vec![at("2026-11-01"), at("2026-11-02"), at("2026-11-03"), at("2026-11-04")], times);
    assert_eq!(0, again.merge(&there.text()));
    assert_eq!(PeriodStats::new(0, 0, 0), summary(""));
}

/// Not in Kotlin's tests: Java's LocalDate arithmetic, which Kotlin has from the JDK
#[test]
fn dates_as_java_has_them() {
    assert_eq!(0, LocalDate::new(1970, 1, 1).epoch_day());
    assert_eq!(
        LocalDate::new(2024, 2, 29),
        LocalDate::of_epoch_day(LocalDate::new(2024, 3, 1).epoch_day() - 1)
    );
    assert_eq!(None, LocalDate::parse("2026-02-30"));
    assert_eq!("2026-11-24", LocalDate::parse("2026-11-30").unwrap().minus_days(6).to_string());
    assert_eq!(LocalDate::new(2026, 11, 30), date(at_hour("2026-11-29", 20), &Zone::fixed(9 * 3600)));
    assert_eq!(LocalDate::new(1969, 12, 31), date(-1, &Zone::UTC));
}

/// Not in Kotlin's tests (Java has the system's zone rules): a zone whose offset changes, as Berlin's
/// on 2026-03-29 at 01:00 UTC from +1 to +2 hours, counts each day from its own midnight
#[test]
fn days_start_at_their_own_offset_across_daylight_saving() {
    let change = at_hour("2026-03-29", 1);
    let berlin = Zone::new(move |time| if time < change { 3600 } else { 7200 });
    assert_eq!(at_hour("2026-03-28", 23), LocalDate::new(2026, 3, 29).start_of_day_millis(&berlin));
    assert_eq!(at_hour("2026-03-29", 22), LocalDate::new(2026, 3, 30).start_of_day_millis(&berlin));
    // 22:30 UTC is still the 29th in winter time, already the 30th in summer time
    assert_eq!(LocalDate::new(2026, 3, 28), date(at_hour("2026-03-28", 22) + 1_800_000, &berlin));
    assert_eq!(LocalDate::new(2026, 3, 30), date(at_hour("2026-03-29", 22) + 1_800_000, &berlin));
    let temp = TempDir::new("lookups");
    let history = LookupHistory::new(temp.0.join("lookups.tsv"));
    // 23:30 in Berlin on the 28th, then 00:30 on the 30th
    history.looked_up("猫", "ねこ", at_hour("2026-03-28", 22) + 1_800_000);
    history.looked_up("犬", "いぬ", at_hour("2026-03-29", 22) + 1_800_000);
    let today = LocalDate::new(2026, 3, 30);
    assert_eq!(PeriodStats::new(1, 1, 0), history.period(Some(1), today, &berlin));
    assert_eq!(PeriodStats::new(1, 1, 0), history.period(Some(2), today, &berlin));
    assert_eq!(PeriodStats::new(2, 2, 0), history.period(Some(3), today, &berlin));
}
