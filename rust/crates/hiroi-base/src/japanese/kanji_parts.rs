//! Port of the Kotlin core's `japanese/KanjiParts.kt`.

use std::collections::HashMap;
use std::sync::LazyLock;

use indexmap::IndexSet;

const APP_TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/japanese/kanji-parts.txt"
));

static APP: LazyLock<KanjiParts> = LazyLock::new(|| KanjiParts::new(APP_TEXT));

/// What kanji are built from, as Ideographic Description Sequences (働 is ⿰亻動: 亻 beside 動), and
/// which kanji are built with each: kanji-parts.txt (a resource next to the Kotlin class), made by
/// scripts/make-kanji-parts.py from cjkvi-ids, based on the CHISE IDS Database (GPL-2.0-or-later).
pub struct KanjiParts {
    /// Each kanji's description and its JIS level (1, 2, 3; 0 if it's only a part of others)
    descriptions: HashMap<String, String>,
    levels: HashMap<String, i32>,
    /// The kanji built with each part, directly (働 with 動, not with 力)
    users: HashMap<String, Vec<String>>,
}

/// A part as written (`text`: 亻), and the kanji to look it up as (`kanji`: 人, the one it's a
/// form of); None for a part without a character of its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Part {
    pub text: String,
    pub kanji: Option<String>,
}

impl Part {
    pub fn new(text: impl Into<String>, kanji: Option<&str>) -> Self {
        Part {
            text: text.into(),
            kanji: kanji.map(str::to_string),
        }
    }

    /// How it's shown: 亻(人), 動, or … for one without a character
    pub fn label(&self) -> String {
        match &self.kanji {
            None => "…".to_string(),
            Some(kanji) if *kanji == self.text => self.text.clone(),
            Some(kanji) => format!("{}({kanji})", self.text),
        }
    }
}

impl KanjiParts {
    /// `text` is kanji-parts.txt
    pub fn new(text: &str) -> Self {
        let mut descriptions = HashMap::new();
        let mut levels = HashMap::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 2 {
                continue;
            }
            descriptions.insert(fields[0].to_string(), fields[1].to_string());
            levels.insert(fields[0].to_string(), fields.get(2).and_then(|l| l.parse().ok()).unwrap_or(0));
        }
        let mut users: HashMap<String, Vec<String>> = HashMap::new();
        for (kanji, description) in &descriptions {
            if levels.get(kanji) == Some(&0) {
                continue;
            }
            for part in characters(description).collect::<IndexSet<_>>() {
                users.entry(part.to_string()).or_default().push(kanji.clone());
            }
        }
        // The commonest kanji first, as JIS has them (its first level), then by code
        for list in users.values_mut() {
            list.sort_by_key(|k| (levels.get(k).copied(), first_code(k)));
        }
        KanjiParts {
            descriptions,
            levels,
            users,
        }
    }

    /// The app's kanji parts, read once (Kotlin's `KanjiParts.get()`; on a background thread: it
    /// takes a moment)
    pub fn app() -> &'static KanjiParts {
        &APP
    }

    /// Whether there's anything to say about `kanji`: its parts, or kanji built with it
    pub fn has(&self, kanji: &str) -> bool {
        !self.parts(kanji).is_empty() || !self.used_in(kanji).is_empty()
    }

    /// The parts `kanji` is built from, in order (林: 木, 木); none for a kanji that has no smaller parts
    pub fn parts(&self, kanji: &str) -> Vec<Part> {
        let Some(description) = self.descriptions.get(kanji) else {
            return Vec::new();
        };
        characters(description)
            .enumerate()
            .map(|(i, part)| Part {
                text: part.to_string(),
                kanji: if is_placeholder(part) {
                    None
                } else {
                    Some(full_form(part, i == 0).unwrap_or(part).to_string())
                },
            })
            .collect()
    }

    /// The kanji built with `kanji` or one of its forms (人: 休 with 亻 too), those Japanese uses,
    /// the commonest first.
    pub fn used_in(&self, kanji: &str) -> Vec<String> {
        let forms = std::iter::once(kanji).chain(
            FORMS
                .iter()
                .filter(|(_, full)| full.split('/').any(|f| f == kanji))
                .map(|(form, _)| *form),
        );
        let used: IndexSet<&String> = forms.flat_map(|f| self.users.get(f).into_iter().flatten()).collect();
        let mut used: Vec<&String> = used.into_iter().collect();
        used.sort_by_key(|k| (self.levels.get(*k).copied(), first_code(k)));
        used.into_iter().cloned().collect()
    }

    /// `kanji`'s parts as a line: "亻(人) + 動"; None if it has none
    pub fn line(&self, kanji: &str) -> Option<String> {
        let parts = self.parts(kanji);
        if parts.is_empty() {
            None
        } else {
            Some(parts.iter().map(Part::label).collect::<Vec<_>>().join(" + "))
        }
    }
}

fn first_code(text: &str) -> u32 {
    text.chars().next().map_or(0, |c| c as u32)
}

/// The parts of a description: its characters but the layout ones (⿰ ⿱ …), each as a `&str`
fn characters(description: &str) -> impl Iterator<Item = &str> {
    description
        .char_indices()
        .filter(|&(_, c)| !matches!(c, '\u{2FF0}'..='\u{2FFF}' | '\u{31EF}'))
        .map(|(i, c)| &description[i..i + c.len_utf8()])
}

/// ①–⑳: parts that have no character of their own
fn is_placeholder(part: &str) -> bool {
    part.chars().next().is_some_and(|c| matches!(c, '\u{2460}'..='\u{2473}'))
}

/// The kanji a part is a form of, as the radicals are named (亻: 人, 氵: 水); `first`:
/// whether it comes first, for 阝 (阜 on the left, 邑 on the right).
fn full_form(part: &str, first: bool) -> Option<&'static str> {
    let full = FORMS.iter().find(|(form, _)| *form == part)?.1;
    Some(match full.split_once('/') {
        Some((_, right)) if !first => right,
        Some((left, _)) => left,
        None => full,
    })
}

const FORMS: [(&str, &str); 60] = [
    ("亻", "人"),
    ("⺅", "人"),
    ("𠆢", "人"),
    ("氵", "水"),
    ("⺡", "水"),
    ("扌", "手"),
    ("龵", "手"),
    ("忄", "心"),
    ("⺖", "心"),
    ("㣺", "心"),
    ("艹", "艸"),
    ("⺾", "艸"),
    ("⺿", "艸"),
    ("辶", "辵"),
    ("⻌", "辵"),
    ("⻍", "辵"),
    ("刂", "刀"),
    ("⺈", "刀"),
    ("礻", "示"),
    ("⺭", "示"),
    ("衤", "衣"),
    ("⻂", "衣"),
    ("犭", "犬"),
    ("飠", "食"),
    ("⻞", "食"),
    ("釒", "金"),
    ("糹", "糸"),
    ("訁", "言"),
    ("灬", "火"),
    ("爫", "爪"),
    ("⺤", "爪"),
    ("罒", "网"),
    ("⺲", "网"),
    ("㓁", "网"),
    ("攵", "攴"),
    ("⺌", "小"),
    ("⺍", "小"),
    ("⺮", "竹"),
    ("⺶", "羊"),
    ("⺷", "羊"),
    ("⻊", "足"),
    ("𧾷", "足"),
    ("耂", "老"),
    ("牜", "牛"),
    ("⺧", "牛"),
    ("⺩", "玉"),
    ("丬", "爿"),
    ("⺺", "聿"),
    ("⺻", "聿"),
    ("阝", "阜/邑"),
    ("⻖", "阜"),
    ("⻏", "邑"),
    ("⺼", "肉"),
    ("⺝", "月"),
    ("⺄", "乙"),
    ("⺆", "冂"),
    ("⻗", "雨"),
    ("⺗", "心"),
    ("⺢", "水"),
    ("⻀", "足"),
];

#[cfg(test)]
#[path = "kanji_parts_tests.rs"]
mod tests;
