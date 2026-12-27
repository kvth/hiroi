//! Port of the Kotlin core's `japanese/Deinflector.kt`.
//!
//! Yomitan's Japanese deinflection rules, loaded from japanese-transforms.json, and archaic verbs'
//! forms as JL takes them back: classical す verbs (死す, JMdict's "vs-c") and yodan verbs in る
//! (おじゃる, "v4r").

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use super::language_transformer::{self, LanguageTransformer};

/// A form the scanned text may be an inflection of. `conditions` are [`LanguageTransformer`] flags
/// (0: the text as written, fits any entry); `inflections` are the names of the applied
/// transforms, starting at the dictionary form: 食べさせられた -> 食べる with
/// [causative, potential or passive, -た].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Deinflection {
    pub text: String,
    pub conditions: u32,
    pub inflections: Vec<String>,
}

const TRANSFORMS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/japanese/japanese-transforms.json"
));

const YODAN_VERBS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/japanese/yodan-verbs.txt"
));

static TRANSFORMER: LazyLock<LanguageTransformer> =
    LazyLock::new(|| LanguageTransformer::new(TRANSFORMS).expect("japanese-transforms.json"));

pub fn transformer() -> &'static LanguageTransformer {
    &TRANSFORMER
}

/// What the lookups need of the transformer, read once
struct Flags {
    suru: u32,
    godan: u32,
    descriptions: HashMap<&'static str, &'static str>,
}

static FLAGS: LazyLock<Flags> = LazyLock::new(|| {
    let t = transformer();
    Flags {
        suru: t.condition_flags_from_condition_type("vs"),
        godan: t.condition_flags_from_condition_type("v5"),
        descriptions: t.transforms.iter().map(|t| (t.name.as_str(), t.description.as_str())).collect(),
    }
});

/// What an inflection (by its name, as in [`Deinflection::inflections`]) does, as Yomitan describes it; Hiroi's own for する.
pub fn description(name: &str) -> Option<&'static str> {
    if name == "する" {
        return Some(SURU_DESCRIPTION);
    }
    FLAGS.descriptions.get(name).copied().filter(|d| !d.is_empty())
}

const SURU_DESCRIPTION: &str = "A noun used as a verb with する (勉強 → 勉強する).\nDictionaries list these verbs under the noun.";

/// Hiroi's own condition, beyond [`LanguageTransformer`]'s flags: a classical す verb's form, which
/// only an entry written with す and the rules of a する verb (Jitendex's for "vs-c") or the
/// tag vs-c takes ([`accepts_word`]).
pub const CLASSICAL_SU: u32 = 1 << 30;

/// The archaic yodan verbs in る (JMdict's "v4r"), "written\treading" (written twice if in kana):
/// yodan-verbs.txt, made by scripts/make-yodan-verbs.py from Jitendex (JMdict, CC BY-SA 4.0).
static YODAN: LazyLock<HashSet<String>> = LazyLock::new(|| {
    YODAN_VERBS
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            format!("{}\t{}", f[0], f.get(1).unwrap_or(&f[0]))
        })
        .collect()
});

/// `text` itself (first) and every form it could be an inflection of, fewest steps first.
pub fn deinflect(text: &str) -> Vec<Deinflection> {
    let t = transformer();
    let suru = FLAGS.suru;
    let nodes = t.transform_nodes(text);
    let mut out = Vec::with_capacity(nodes.len() + 4);
    for node in &nodes {
        let mut inflections = Vec::new();
        let mut at = node;
        while let Some(parent) = at.parent {
            inflections.push(t.transforms[at.transform as usize].name.clone());
            at = &nodes[parent];
        }
        let ends_with_suru = node.text.ends_with("する");
        let length = if ends_with_suru { node.text.chars().count() } else { 0 };
        // Not in Yomitan: dictionaries list する verbs under the noun (勉強, rules "vs"), so 勉強した
        // also gives 勉強. Single-kanji ones (愛する, 察する) have their own entries.
        let could_be_suru = node.conditions == 0 || (node.conditions & suru) != 0;
        let noun = (could_be_suru && ends_with_suru && length >= 4).then(|| {
            let mut with_suru = Vec::with_capacity(inflections.len() + 1);
            with_suru.push("する".to_string());
            with_suru.extend(inflections.iter().cloned());
            Deinflection {
                text: node.text[..node.text.len() - "する".len()].to_string(),
                conditions: suru,
                inflections: with_suru,
            }
        });
        // Not in Yomitan, as JL: classical す verbs go as する does in what Yomitan's rules take
        // back (死せず, 死すれば, 死せよ, 死した -> 死する -> 死す). Only inflected forms: 死する as
        // written is the modern verb.
        let classical = (!inflections.is_empty() && (node.conditions & suru) != 0 && ends_with_suru && length >= 3).then(|| Deinflection {
            text: node.text[..node.text.len() - "る".len()].to_string(),
            conditions: CLASSICAL_SU,
            inflections: inflections.clone(),
        });
        out.push(Deinflection {
            text: node.text.clone(),
            conditions: node.conditions,
            inflections,
        });
        out.extend(noun);
        out.extend(classical);
    }
    out
}

/// Can a dictionary entry with these space-separated part-of-speech `rules` be the word `conditions` describe?
pub fn accepts(conditions: u32, rules: &str) -> bool {
    language_transformer::conditions_match(conditions, transformer().condition_flags_from_parts_of_speech(rules.split(' ')))
}

/// [`accepts`], and also for archaic verbs, which Yomitan's rules leave out: a classical す verb
/// ([`CLASSICAL_SU`]) and a yodan verb in る, which goes as a godan verb (おじゃらぬ, おじゃった).
/// Jitendex gives the latter no rules, so they're the words of yodan-verbs.txt or `tags` (an entry's
/// term and definition tags, as JMdict for Yomitan has its parts of speech) with "v4r".
pub fn accepts_word(conditions: u32, rules: &str, expression: &str, reading: &str, tags: &str) -> bool {
    if accepts(conditions, rules) {
        return true;
    }
    let mut tagged = tags.split(' ');
    if conditions & CLASSICAL_SU != 0 {
        return expression.ends_with('す') && (rules.split(' ').any(|r| r == "vs") || tagged.any(|t| t == "vs-c"));
    }
    conditions & FLAGS.godan != 0
        && expression.ends_with('る')
        && (tagged.any(|t| t == "v4r")
            || YODAN.contains(&format!("{expression}\t{}", if reading.is_empty() { expression } else { reading })))
}

#[cfg(test)]
#[path = "deinflector_tests.rs"]
mod tests;
