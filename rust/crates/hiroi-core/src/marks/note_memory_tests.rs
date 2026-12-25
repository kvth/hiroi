use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use regex::Regex;
use serde_json::json;

use super::*;
use crate::anki::anki_connect::AnkiConnect;

/// A card as Anki's searches see it: FSRS stability, recall and difficulty (None without FSRS), interval and state.
#[derive(Clone, Default)]
struct Card {
    s: Option<f64>,
    ivl: i32,
    new: bool,
    due: bool,
    learn: bool,
    r: Option<f64>,
    d: Option<f64>,
}

impl Card {
    fn matches(&self, term: &str) -> bool {
        static PROP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^prop:(\w+)(>=|<|>)([\d.]+)$").unwrap());
        if let Some(m) = PROP.captures(term) {
            let value = match &m[1] {
                "s" => self.s,
                "r" => self.r,
                "d" => self.d,
                _ => Some(self.ivl as f64),
            };
            let Some(value) = value else { return false };
            let number: f64 = m[3].parse().unwrap();
            return match &m[2] {
                ">=" => value >= number,
                "<" => value < number,
                _ => value > number,
            };
        }
        match term {
            "-is:new" => !self.new,
            "is:due" => self.due,
            "is:learn" => self.learn,
            _ => panic!("unknown search {term}"),
        }
    }
}

#[derive(Default)]
struct Anki {
    notes: Vec<(i64, Vec<Card>)>,
    /// Anki without FSRS's searches (before 23.10): prop:s, prop:r and prop:d are invalid
    old_anki: bool,
    searches: Vec<String>,
}

type Client = AnkiConnect<Box<dyn Fn(&str) -> String + Send + Sync>>;

/// Understands the memory searches: the base filter, then the search's terms, all of which one card must match.
fn client(anki: Arc<Mutex<Anki>>) -> Client {
    let invalid = Regex::new("prop:[srd][<>]").unwrap();
    AnkiConnect::with_transport(
        None,
        Box::new(move |body: &str| {
            let request: Value = serde_json::from_str(body).unwrap();
            let query = request["params"]["query"].as_str().unwrap().to_string();
            let mut anki = anki.lock().unwrap();
            anki.searches.push(query.clone());
            let terms: Vec<&str> = query
                .strip_prefix("(\"deck:Japanese\") (")
                .unwrap_or(&query)
                .strip_suffix(')')
                .unwrap_or(&query)
                .split(' ')
                .collect();
            if anki.old_anki && terms.iter().any(|t| invalid.is_match(t)) {
                return json!({"result": null, "error": "invalid search"}).to_string();
            }
            let found: Vec<i64> = anki
                .notes
                .iter()
                .filter(|(_, cards)| cards.iter().any(|card| terms.iter().all(|t| card.matches(t))))
                .map(|(id, _)| *id)
                .collect();
            json!({"result": found, "error": null}).to_string()
        }) as Box<dyn Fn(&str) -> String + Send + Sync>,
    )
}

struct Fixture {
    anki: Arc<Mutex<Anki>>,
    client: Client,
}

impl Fixture {
    fn new(notes: Vec<(i64, Vec<Card>)>) -> Self {
        let anki = Arc::new(Mutex::new(Anki {
            notes,
            ..Default::default()
        }));
        Fixture {
            client: client(anki.clone()),
            anki,
        }
    }

    async fn search(&self) -> HashMap<i64, NoteMemory> {
        let ids: HashSet<i64> = self.anki.lock().unwrap().notes.iter().map(|(id, _)| *id).collect();
        self.search_ids(&ids).await
    }

    async fn search_ids(&self, ids: &HashSet<i64>) -> HashMap<i64, NoteMemory> {
        search(&self.client, "\"deck:Japanese\"", ids).await
    }

    fn searches(&self) -> usize {
        self.anki.lock().unwrap().searches.len()
    }
}

fn s(s: f64) -> Card {
    Card {
        s: Some(s),
        ..Default::default()
    }
}

fn new_card() -> Card {
    Card {
        new: true,
        ..Default::default()
    }
}

#[tokio::test]
async fn a_notes_level_is_its_least_known_studied_cards() {
    let f = Fixture::new(vec![
        (1, vec![s(6.9)]),
        (2, vec![s(7.0)]),
        (3, vec![s(100.0), s(25.0)]),    // recognition and recall: the recall card counts
        (4, vec![s(400.0), new_card()]), // a recall card not studied yet doesn't count
        (5, vec![new_card()]),
    ]);
    let memory = f.search().await;
    assert_eq!(Some(0), memory[&1].level);
    assert_eq!(Some(1), memory[&2].level);
    assert_eq!(Some(2), memory[&3].level);
    assert_eq!(Some(5), memory[&4].level);
    assert!(!memory[&4].by_interval);
    assert!(!memory.contains_key(&5), "only new cards: nothing known");
    // Only the notes asked about
    let asked: HashSet<i64> = [1, 2, 9].into_iter().collect();
    assert_eq!(
        [1, 2].into_iter().collect::<HashSet<i64>>(),
        f.search_ids(&asked).await.into_keys().collect()
    );
}

#[tokio::test]
async fn says_what_else_the_searches_found() {
    let f = Fixture::new(vec![
        (
            1,
            vec![Card {
                s: Some(30.0),
                due: true,
                r: Some(0.82),
                d: Some(0.8),
                ..Default::default()
            }],
        ),
        (
            2,
            vec![Card {
                s: Some(2.0),
                learn: true,
                r: Some(0.6),
                ..Default::default()
            }],
        ),
        (
            3,
            vec![Card {
                s: Some(200.0),
                r: Some(0.97),
                d: Some(0.3),
                ..Default::default()
            }],
        ),
    ]);
    let memory = f.search().await;
    assert_eq!(
        NoteMemory {
            due: true,
            recall_low: true,
            hard: true,
            ..NoteMemory::new(Some(2))
        },
        memory[&1]
    );
    assert_eq!(
        NoteMemory {
            learning: true,
            recall_low: true,
            recall_very_low: true,
            ..NoteMemory::new(Some(0))
        },
        memory[&2]
    );
    assert_eq!(NoteMemory::new(Some(4)), memory[&3]);
    assert_eq!(11, f.searches());
}

#[tokio::test]
async fn without_fsrs_its_by_interval_without_recall_or_difficulty() {
    let f = Fixture::new(vec![
        (
            1,
            vec![Card {
                ivl: 3,
                due: true,
                ..Default::default()
            }],
        ),
        (
            2,
            vec![Card {
                ivl: 90,
                ..Default::default()
            }],
        ),
        (3, vec![new_card()]), // interval 0, but new
    ]);
    let memory = f.search().await;
    assert_eq!(
        NoteMemory {
            by_interval: true,
            due: true,
            ..NoteMemory::new(Some(0))
        },
        memory[&1]
    );
    assert_eq!(
        NoteMemory {
            by_interval: true,
            ..NoteMemory::new(Some(3))
        },
        memory[&2]
    );
    assert!(!memory.contains_key(&3));
    assert!(
        f.anki
            .lock()
            .unwrap()
            .searches
            .iter()
            .all(|q| !q.contains("prop:r") && !q.contains("prop:d"))
    );
    assert_eq!(14, f.searches());
    // Anki without FSRS's searches: theirs fail, so by interval too
    {
        let mut anki = f.anki.lock().unwrap();
        anki.old_anki = true;
        anki.searches.clear();
    }
    assert_eq!(memory, f.search().await);
    assert_eq!(14, f.searches());
}

#[test]
fn keeps_as_json() {
    for memory in [
        NoteMemory {
            due: true,
            hard: true,
            ..NoteMemory::new(Some(3))
        },
        NoteMemory {
            by_interval: true,
            learning: true,
            ..NoteMemory::new(None)
        },
        NoteMemory {
            recall_low: true,
            recall_very_low: true,
            ..NoteMemory::new(Some(5))
        },
    ] {
        let json: Value = serde_json::from_str(&memory.to_json().to_string()).unwrap();
        assert_eq!(Some(memory), NoteMemory::from_json(&json));
    }
}

#[test]
fn level_searches_cover_every_day_once() {
    assert_eq!(
        vec![
            "prop:s<7",
            "prop:s>=7 prop:s<21",
            "prop:s>=21 prop:s<60",
            "prop:s>=60 prop:s<180",
            "prop:s>=180 prop:s<365",
            "prop:s>=365"
        ],
        level_searches(false)
    );
    assert_eq!("-is:new prop:ivl>=7 prop:ivl<21", level_searches(true)[1]);
}

#[test]
fn details_say_the_level_and_the_rest() {
    let memory = NoteMemory {
        due: true,
        recall_low: true,
        recall_very_low: true,
        hard: true,
        ..NoteMemory::new(Some(2))
    };
    assert_eq!(
        "FSRS stability 3 weeks–2 months (level 3 of 6)\nDue · recall now below 70% · hard for you (difficulty above 70%)",
        memory.details()
    );
    assert_eq!(
        "Interval under a week (level 1 of 6)",
        NoteMemory {
            by_interval: true,
            ..NoteMemory::new(Some(0))
        }
        .details()
    );
    assert_eq!(
        "In learning steps",
        NoteMemory {
            learning: true,
            ..NoteMemory::new(None)
        }
        .details()
    );
}
