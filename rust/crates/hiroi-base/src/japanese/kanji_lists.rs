//! Port of the Kotlin core's `japanese/KanjiLists.kt`: [`KanjiLevel`] and
//! the objects `KanjiLevels` and `Radicals` as the modules [`kanji_levels`] and [`radicals`].

/// A kanji's JLPT level (5 for N5 to 1 for N1), school grade (8: the rest of the Jōyō kanji, 9 and 10: name kanji), strokes, frequency rank and Kanken level (one of [`kanji_levels::KANKEN`])
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KanjiLevel {
    pub kanji: String,
    pub jlpt: Option<i32>,
    pub grade: Option<i32>,
    pub strokes: Option<i32>,
    pub frequency: Option<i32>,
    pub kanken: Option<String>,
}

/// A radical to find kanji by: its `strokes`, `names` to type (its meanings, its Japanese name) and the `kanji` it's in
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Radical {
    pub glyph: String,
    pub strokes: i32,
    pub names: Vec<String>,
    pub kanji: indexmap::IndexSet<String>,
}

/// One character that's a kanji (BMP only, as Kotlin's `length == 1 && isKanji(it[0])`)
fn is_single_kanji(text: &str) -> bool {
    let mut chars = text.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if super::japanese::is_kanji(c))
}

/// The kanji page's lists: kanji-levels.txt (a resource next to the Kotlin class), made by
/// scripts/make-kanji-lists.py from Jonathan Waller's JLPT lists (CC BY), Kanjium's
/// Kanken levels and KANJIDIC (both CC BY-SA).
pub mod kanji_levels {
    use std::cmp::Ordering;
    use std::sync::LazyLock;

    use indexmap::{IndexMap, IndexSet};

    use super::{KanjiLevel, is_single_kanji};

    const TEXT: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/data/japanese/kanji-levels.txt"
    ));

    static ALL: LazyLock<IndexMap<String, KanjiLevel>> = LazyLock::new(|| parse(TEXT));

    pub fn all() -> &'static IndexMap<String, KanjiLevel> {
        &ALL
    }

    pub fn parse(text: &str) -> IndexMap<String, KanjiLevel> {
        let mut out = IndexMap::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 5 {
                continue;
            }
            let int = |s: &str| s.parse::<i32>().ok();
            out.insert(
                f[0].to_string(),
                KanjiLevel {
                    kanji: f[0].to_string(),
                    jlpt: int(f[1]),
                    grade: int(f[2]),
                    strokes: int(f[3]),
                    frequency: int(f[4]),
                    kanken: f.get(5).filter(|s| KANKEN.contains(*s)).map(|s| s.to_string()),
                },
            );
        }
        out
    }

    /// A part of the grid: its `name` and its kanji, the commonest first
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Section {
        pub name: String,
        pub kanji: Vec<String>,
    }

    fn order(a: &KanjiLevel, b: &KanjiLevel) -> Ordering {
        let key = |l: &KanjiLevel| (l.frequency.unwrap_or(i32::MAX), l.strokes.unwrap_or(i32::MAX));
        key(a).cmp(&key(b)).then_with(|| a.kanji.cmp(&b.kanji))
    }

    fn sorted(mut levels: Vec<&KanjiLevel>, by: impl Fn(&KanjiLevel, &KanjiLevel) -> Ordering) -> Vec<String> {
        levels.sort_by(|a, b| by(a, b));
        levels.into_iter().map(|l| l.kanji.clone()).collect()
    }

    /// [`sections_with`] the app's levels
    pub fn sections<S: AsRef<str>>(deck: &[S]) -> Vec<Section> {
        sections_with(deck, all())
    }

    /// The grid's sections: N5 to N1, then the Jōyō kanji the JLPT lists don't have (by school
    /// grade, the commonest first), the name kanji (jinmeiyō), and every other kanji of `deck`
    /// (the words you have in Anki), so none of yours is missing. Empty sections are left out.
    pub fn sections_with<S: AsRef<str>>(deck: &[S], levels: &IndexMap<String, KanjiLevel>) -> Vec<Section> {
        let mut sections = Vec::new();
        for n in (1..=5).rev() {
            let kanji = sorted(levels.values().filter(|l| l.jlpt == Some(n)).collect(), order);
            sections.push(Section {
                name: format!("N{n}"),
                kanji,
            });
        }
        let joyo: Vec<&KanjiLevel> = levels
            .values()
            .filter(|l| l.jlpt.is_none() && l.grade.is_some_and(|g| g <= 8))
            .collect();
        sections.push(Section {
            name: JOYO.to_string(),
            kanji: sorted(joyo, |a, b| a.grade.cmp(&b.grade).then_with(|| order(a, b))),
        });
        let names: Vec<&KanjiLevel> = levels
            .values()
            .filter(|l| l.jlpt.is_none() && matches!(l.grade, Some(9) | Some(10)))
            .collect();
        sections.push(Section {
            name: JINMEIYO.to_string(),
            kanji: sorted(names, order),
        });
        with_others(sections, deck, levels)
    }

    /// [`kanken_sections_with`] the app's levels
    pub fn kanken_sections<S: AsRef<str>>(deck: &[S]) -> Vec<Section> {
        kanken_sections_with(deck, all())
    }

    /// The grid's sections by Kanken level: 10 to 1 ([`KANKEN`]), then every other kanji of `deck`,
    /// as [`sections_with`] has them
    pub fn kanken_sections_with<S: AsRef<str>>(deck: &[S], levels: &IndexMap<String, KanjiLevel>) -> Vec<Section> {
        let sections = KANKEN
            .iter()
            .map(|&level| Section {
                name: kanken_name(level),
                kanji: sorted(levels.values().filter(|l| l.kanken.as_deref() == Some(level)).collect(), order),
            })
            .collect();
        with_others(sections, deck, levels)
    }

    /// `sections`, then the kanji of `deck` none of them has; without the empty ones
    fn with_others<S: AsRef<str>>(mut sections: Vec<Section>, deck: &[S], levels: &IndexMap<String, KanjiLevel>) -> Vec<Section> {
        let listed: IndexSet<&str> = sections.iter().flat_map(|s| s.kanji.iter().map(String::as_str)).collect();
        let others: IndexSet<&str> = deck
            .iter()
            .map(|k| k.as_ref())
            .filter(|k| !listed.contains(k) && is_single_kanji(k))
            .collect();
        let mut others: Vec<&str> = others.into_iter().collect();
        let key = |k: &str| {
            let level = levels.get(k);
            (
                level.and_then(|l| l.frequency).unwrap_or(i32::MAX),
                level.and_then(|l| l.strokes).unwrap_or(i32::MAX),
            )
        };
        others.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.cmp(b)));
        let others = others.into_iter().map(str::to_string).collect();
        sections.push(Section {
            name: DECK.to_string(),
            kanji: others,
        });
        sections.retain(|s| !s.kanji.is_empty());
        sections
    }

    /// `kanji` the commonest first (by the app's levels' frequency, then their strokes), as the
    /// grid's last section has them
    pub fn by_frequency<S: AsRef<str>>(kanji: &[S]) -> Vec<String> {
        let levels = all();
        let key = |k: &str| {
            let level = levels.get(k);
            (
                level.and_then(|l| l.frequency).unwrap_or(i32::MAX),
                level.and_then(|l| l.strokes).unwrap_or(i32::MAX),
            )
        };
        let mut sorted: Vec<&str> = kanji.iter().map(AsRef::as_ref).collect::<IndexSet<_>>().into_iter().collect();
        sorted.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.cmp(b)));
        sorted.into_iter().map(str::to_string).collect()
    }

    /// [`section_of_with`] the app's levels
    pub fn section_of(kanji: &str, in_deck: bool) -> Option<String> {
        section_of_with(kanji, in_deck, all())
    }

    /// The section of [`sections`] `kanji` is in: its JLPT level (N5…N1), [`JOYO`], [`JINMEIYO`], or
    /// [`DECK`] if it's in none of the lists but `in_deck`; None if it's in none.
    pub fn section_of_with(kanji: &str, in_deck: bool, levels: &IndexMap<String, KanjiLevel>) -> Option<String> {
        let level = levels.get(kanji);
        if let Some(jlpt) = level.and_then(|l| l.jlpt) {
            return Some(format!("N{jlpt}"));
        }
        match level.and_then(|l| l.grade) {
            Some(grade) if grade <= 8 => Some(JOYO.to_string()),
            Some(9) | Some(10) => Some(JINMEIYO.to_string()),
            _ if in_deck && is_single_kanji(kanji) => Some(DECK.to_string()),
            _ => None,
        }
    }

    /// The section of [`kanken_sections`] `kanji` is in by its level; None if it has none
    pub fn kanken_section_of(kanji: &str) -> Option<String> {
        all().get(kanji)?.kanken.as_deref().map(kanken_name)
    }

    /// The section of the Kanken level `level`: "Kanken pre-2"
    pub fn kanken_name(level: &str) -> String {
        format!("{KANKEN_PREFIX}{level}")
    }

    /// The Kanken's levels, the easiest first
    pub const KANKEN: [&str; 12] = ["10", "9", "8", "7", "6", "5", "4", "3", "pre-2", "2", "pre-1", "1"];
    pub const KANKEN_PREFIX: &str = "Kanken ";

    pub const JOYO: &str = "Jōyō, not in the JLPT lists";
    pub const JINMEIYO: &str = "Name kanji (jinmeiyō)";
    pub const DECK: &str = "Others in your deck";
}

/// Finding kanji by their radicals, as Akebi and Jisho do: radicals.txt (a resource next to the
/// Kotlin class), made by scripts/make-kanji-lists.py from EDRDG's RADKFILE (CC BY-SA).
pub mod radicals {
    use std::collections::HashMap;
    use std::sync::LazyLock;

    use indexmap::{IndexMap, IndexSet};

    use super::{KanjiLevel, Radical, kanji_levels};
    use crate::japanese::japanese;

    const TEXT: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/data/japanese/radicals.txt"
    ));

    static ALL: LazyLock<Vec<Radical>> = LazyLock::new(|| parse(TEXT));

    pub fn all() -> &'static [Radical] {
        &ALL
    }

    pub fn parse(text: &str) -> Vec<Radical> {
        text.lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|line| {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() < 4 {
                    return None;
                }
                Some(Radical {
                    glyph: f[0].to_string(),
                    strokes: f[1].parse().expect("a radical's strokes"),
                    names: f[2]
                        .split(',')
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_string)
                        .collect(),
                    kanji: f[3].chars().map(String::from).collect(),
                })
            })
            .collect()
    }

    /// Kanji that have all chosen radicals, and the radicals that can still be chosen with them
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Search {
        pub kanji: Vec<String>,
        pub possible: IndexSet<String>,
    }

    /// [`search_in`] the app's radicals and levels
    pub fn search(chosen: &IndexSet<String>) -> Search {
        search_in(chosen, all(), kanji_levels::all())
    }

    /// The kanji with every radical `chosen` (by glyph), the fewest strokes first and among those
    /// the commonest (`levels`); and the radicals the next choice can be, those some of them have
    /// besides. Nothing chosen: no kanji, every radical possible.
    pub fn search_in(chosen: &IndexSet<String>, radicals: &[Radical], levels: &IndexMap<String, KanjiLevel>) -> Search {
        if chosen.is_empty() {
            return Search {
                kanji: Vec::new(),
                possible: radicals.iter().map(|r| r.glyph.clone()).collect(),
            };
        }
        let picked: Vec<&Radical> = radicals.iter().filter(|r| chosen.contains(&r.glyph)).collect();
        if picked.len() < chosen.len() {
            return Search {
                kanji: Vec::new(),
                possible: chosen.clone(),
            };
        }
        let kanji: IndexSet<&String> = picked[0]
            .kanji
            .iter()
            .filter(|k| picked[1..].iter().all(|r| r.kanji.contains(*k)))
            .collect();
        let possible = radicals
            .iter()
            .filter(|r| chosen.contains(&r.glyph) || r.kanji.iter().any(|k| kanji.contains(k)))
            .map(|r| r.glyph.clone())
            .collect();
        let mut kanji: Vec<&String> = kanji.into_iter().collect();
        let key = |k: &str| {
            let level = levels.get(k);
            (
                level.and_then(|l| l.strokes).unwrap_or(i32::MAX),
                level.and_then(|l| l.frequency).unwrap_or(i32::MAX),
            )
        };
        kanji.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.cmp(b)));
        Search {
            kanji: kanji.into_iter().cloned().collect(),
            possible,
        }
    }

    /// [`named_in`] the app's radicals
    pub fn named(query: &str, nicknames: &HashMap<String, Vec<String>>) -> IndexSet<String> {
        named_in(query, nicknames, all())
    }

    /// The radicals `query` names: one of its [`Radical::names`] or the `nicknames` given (by glyph)
    /// starts with it, or it's the radical itself. Kana as hiragana, Latin letters in any case.
    pub fn named_in(query: &str, nicknames: &HashMap<String, Vec<String>>, radicals: &[Radical]) -> IndexSet<String> {
        let q = normalize(query);
        if q.is_empty() {
            return radicals.iter().map(|r| r.glyph.clone()).collect();
        }
        let query = query.trim();
        radicals
            .iter()
            .filter(|r| {
                r.glyph == query
                    || r.names
                        .iter()
                        .chain(nicknames.get(&r.glyph).into_iter().flatten())
                        .any(|n| normalize(n).starts_with(&q))
            })
            .map(|r| r.glyph.clone())
            .collect()
    }

    fn normalize(text: &str) -> String {
        japanese::to_hiragana(&text.trim().to_lowercase())
    }
}

#[cfg(test)]
#[path = "kanji_lists_tests.rs"]
mod tests;
