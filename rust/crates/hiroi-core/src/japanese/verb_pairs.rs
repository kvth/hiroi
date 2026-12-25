//! Port of the Kotlin core's `japanese/VerbPairs.kt`.
//!
//! Intransitive and transitive verbs that go together (上がる and 上げる, 開く and 開ける): verb-pairs.txt
//! (a resource next to the Kotlin class), made by scripts/make-verb-pairs.py from Jitendex (JMdict, CC BY-SA 4.0).

use std::collections::HashMap;
use std::sync::LazyLock;

/// A verb another goes with: `transitive` says which of the two it is; `common`: both are common words
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Partner {
    pub written: String,
    pub reading: String,
    pub transitive: bool,
    pub common: bool,
}

const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/japanese/verb-pairs.txt"
));

static PARTNERS: LazyLock<HashMap<String, Vec<Partner>>> = LazyLock::new(|| {
    let mut map: HashMap<String, Vec<Partner>> = HashMap::new();
    for line in TEXT.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 4 {
            continue;
        }
        let common = f.get(4) == Some(&"common");
        map.entry(key(f[0], f[1])).or_default().push(Partner {
            written: f[2].to_string(),
            reading: f[3].to_string(),
            transitive: true,
            common,
        });
        map.entry(key(f[2], f[3])).or_default().push(Partner {
            written: f[0].to_string(),
            reading: f[1].to_string(),
            transitive: false,
            common,
        });
    }
    map
});

fn key(written: &str, reading: &str) -> String {
    format!("{written}\t{reading}")
}

/// The verbs `written` (read `reading`) goes with, the common pairs first; none if it has no pair
pub fn of(written: &str, reading: &str) -> Vec<Partner> {
    let mut out = PARTNERS
        .get(&key(written, if reading.is_empty() { written } else { reading }))
        .cloned()
        .unwrap_or_default();
    out.sort_by_key(|p| !p.common);
    out
}

#[cfg(test)]
#[path = "verb_pairs_tests.rs"]
mod tests;
