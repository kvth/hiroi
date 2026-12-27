//! Port of the Kotlin core's `marks/NoteMemory.kt`.

use std::collections::{HashMap, HashSet};
#[cfg(test)]
use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::anki::anki_backend::AnkiBackend;
use crate::org_json::kotlin_double;
use crate::marks::mark_settings;

/// How well a note's word is known, as the sync's searches found it: the `level` of its weakest
/// studied card's FSRS stability (the days until its chance of recall falls to 90%), or its
/// interval (`by_interval`) when Anki has no FSRS data, and what else the searches found. A note
/// with several cards is as known as its weakest; new cards don't count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NoteMemory {
    /// An index into [LEVEL_DAYS]; None when no studied card has one (all new)
    pub level: Option<usize>,
    pub by_interval: bool,
    /// A card is due now (or overdue)
    pub due: bool,
    /// A card is in its learning or relearning steps
    pub learning: bool,
    /// A card's chance of recall now is below [RECALL_LOW], or with `recall_very_low` below [RECALL_VERY_LOW]
    pub recall_low: bool,
    pub recall_very_low: bool,
    /// A card's FSRS difficulty is above [HARD]
    pub hard: bool,
}

/// Where each level starts, in days: under a week, 1–3 weeks, 3 weeks–2 months (Anki's
/// mature from 21 days), 2–6 months, 6 months–1 year, a year or more. Each roughly doubles,
/// as intervals grow, so a review that goes well moves a card about one level up.
pub const LEVEL_DAYS: [i32; 6] = [0, 7, 21, 60, 180, 365];
const LEVEL_SPANS: [&str; 6] = [
    "under a week",
    "1–3 weeks",
    "3 weeks–2 months",
    "2–6 months",
    "6 months–1 year",
    "a year or more",
];
pub const RECALL_LOW: f64 = 0.85;
pub const RECALL_VERY_LOW: f64 = 0.7;
pub const HARD: f64 = 0.7;

fn percent(fraction: f64) -> String {
    // Java's Math.round: half up
    format!("{}%", (fraction * 100.0 + 0.5).floor() as i64)
}

impl NoteMemory {
    /// A note at `level`, nothing else found
    pub fn new(level: Option<usize>) -> Self {
        NoteMemory {
            level,
            ..Default::default()
        }
    }

    fn flags(&self) -> [bool; 6] {
        [
            self.by_interval,
            self.due,
            self.learning,
            self.recall_low,
            self.recall_very_low,
            self.hard,
        ]
    }

    pub fn to_json(&self) -> Value {
        let flags: i32 = self.flags().iter().enumerate().map(|(i, on)| if *on { 1 << i } else { 0 }).sum();
        json!([self.level.map_or(-1, |l| l as i64), flags])
    }

    /// What a tapped Anki tag says of it, in the results: a line for the level, one for the rest
    /// (the popup shows four lines before it scrolls, the rule's search taking the first).
    pub fn details(&self) -> String {
        let level = self.level.map(|l| {
            format!(
                "{} {} (level {} of {})",
                if self.by_interval { "Interval" } else { "FSRS stability" },
                LEVEL_SPANS[l],
                l + 1,
                LEVEL_DAYS.len()
            )
        });
        let recall = format!(
            "recall now below {}",
            percent(if self.recall_very_low { RECALL_VERY_LOW } else { RECALL_LOW })
        );
        let hard = format!("hard for you (difficulty above {})", percent(HARD));
        let states: Vec<&str> = [
            self.due.then_some("due"),
            self.learning.then_some("in learning steps"),
            self.recall_low.then_some(recall.as_str()),
            self.hard.then_some(hard.as_str()),
        ]
        .into_iter()
        .flatten()
        .collect();
        let states = capitalized(&states.join(" · "));
        [level, (!states.is_empty()).then_some(states)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The memory kept by [Self::to_json]; None where Kotlin's org.json throws (not two ints)
    pub fn from_json(a: &Value) -> Option<NoteMemory> {
        let a = a.as_array()?;
        let level = get_int(a.first()?)?;
        let flags = get_int(a.get(1)?)?;
        let flag = |i: u32| flags & (1 << i) != 0;
        Some(NoteMemory {
            level: usize::try_from(level).ok().filter(|l| *l < LEVEL_DAYS.len()),
            by_interval: flag(0),
            due: flag(1),
            learning: flag(2),
            recall_low: flag(3),
            recall_very_low: flag(4),
            hard: flag(5),
        })
    }
}

/// Kotlin's `replaceFirstChar { it.uppercase() }`
fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// org.json's `getInt`: a number (truncated) or a string of one
pub(crate) fn get_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f as i64),
        _ => None,
    }
}

/// The searches for the levels, lowest first: by FSRS stability (prop:s), or by interval, without new cards (whose interval is 0)
pub fn level_searches(by_interval: bool) -> Vec<String> {
    let prop = if by_interval { "ivl" } else { "s" };
    (0..LEVEL_DAYS.len())
        .map(|i| {
            [
                by_interval.then(|| "-is:new".to_string()),
                (LEVEL_DAYS[i] > 0).then(|| format!("prop:{prop}>={}", LEVEL_DAYS[i])),
                LEVEL_DAYS.get(i + 1).map(|next| format!("prop:{prop}<{next}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
        })
        .collect()
}

/// The memory of the notes `ids` (those under `base`, the marks' base filter), by note: a
/// search per level, the lowest a note is found in counting, then is:due, is:learn and, with
/// FSRS, recall and difficulty. About 11 searches over the deck, however many notes; 14
/// without FSRS data (the stability searches find nothing, or Anki doesn't know them), which
/// skips recall and difficulty. A failing search counts as finding nothing. Notes nothing
/// was found for (new ones) are left out.
pub async fn search(client: &impl AnkiBackend, base: &str, ids: &HashSet<i64>) -> HashMap<i64, NoteMemory> {
    if ids.is_empty() {
        return HashMap::new();
    }
    let find = async |search: &str| -> HashSet<i64> {
        let query = mark_settings::rule_query(base, search).unwrap_or_default();
        client
            .find_notes(&query)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|id| ids.contains(id))
            .collect()
    };
    let levels = async |by_interval: bool| -> HashMap<i64, usize> {
        let mut out = HashMap::new();
        for (level, search) in level_searches(by_interval).iter().enumerate() {
            for id in find(search).await {
                out.entry(id).or_insert(level);
            }
        }
        out
    };
    let mut by_interval = false;
    let mut levels_found = levels(false).await;
    if levels_found.is_empty() {
        by_interval = true;
        levels_found = levels(true).await;
    }
    let due = find("is:due").await;
    let learning = find("is:learn").await;
    let recall_low = if by_interval {
        HashSet::new()
    } else {
        find(&format!("prop:r<{}", kotlin_double(RECALL_LOW))).await
    };
    let recall_very_low = if by_interval || recall_low.is_empty() {
        HashSet::new()
    } else {
        find(&format!("prop:r<{}", kotlin_double(RECALL_VERY_LOW))).await
    };
    let hard = if by_interval {
        HashSet::new()
    } else {
        find(&format!("prop:d>{}", kotlin_double(HARD))).await
    };
    let mut out = HashMap::new();
    for &id in ids {
        let memory = NoteMemory {
            level: levels_found.get(&id).copied(),
            by_interval,
            due: due.contains(&id),
            learning: learning.contains(&id),
            recall_low: recall_low.contains(&id),
            recall_very_low: recall_very_low.contains(&id),
            hard: hard.contains(&id),
        };
        if memory.level.is_some() || memory.due || memory.learning {
            out.insert(id, memory);
        }
    }
    out
}

#[cfg(test)]
#[path = "note_memory_tests.rs"]
mod tests;
