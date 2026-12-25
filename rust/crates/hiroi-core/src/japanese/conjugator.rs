//! Port of the Kotlin core's `japanese/Conjugator.kt`: the data class
//! `Conjugations` (with its `Form` and `Row`) and the object `Conjugator`, as free functions.
//!
//! Conjugates verbs and adjectives by their dictionary's part of speech (Yomitan's rules: v1, v5,
//! vs, vk, vz, adj-i), the irregular ones (行く, ある, くださる, 問う, くれる…) told apart by their
//! spelling. Dictionaries leave some out of the rules, so their tags and definitions are read for
//! JMdict's parts of speech too: する nouns (勉強, "vs"), な-adjectives (静か, "adj-na"), 愛する's
//! class ("vs-s") and いい's ("adj-ix").

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use super::verb_pairs;

/// A verb's or adjective's conjugations, as Akebi's table shows them: `rows` of forms (past,
/// potential…), each affirmative and negative, plain and polite, and `more` forms made with them
/// (ている, てしまう, なきゃ…). `kind` says what conjugates so ("godan verb").
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Conjugations {
    pub kind: String,
    pub rows: Vec<Row>,
    pub more: Vec<Row>,
    pub group: String,
}

/// One way to say a form: as the dictionary writes the word (`text`: 書かない) and in kana (かかない)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Form {
    pub text: String,
    pub kana: String,
}

impl Form {
    pub fn new(text: impl Into<String>, kana: impl Into<String>) -> Self {
        Form {
            text: text.into(),
            kana: kana.into(),
        }
    }
}

/// A form of the word: each cell has its ways to say it, none if there's no such form (食べよう's
/// negative); `description` says what it's for. `guessed`: made by a rule that doesn't hold for
/// every word (お〜になる), so it may not be said. `group`: what a more form is made from
/// ("て-form"), which the results head them with.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Row {
    pub name: String,
    pub affirmative: Vec<Form>,
    pub negative: Vec<Form>,
    pub polite_affirmative: Vec<Form>,
    pub polite_negative: Vec<Form>,
    pub description: String,
    pub guessed: bool,
    pub group: String,
}

impl Row {
    pub fn forms(&self) -> Vec<Form> {
        self.affirmative
            .iter()
            .chain(&self.negative)
            .chain(&self.polite_affirmative)
            .chain(&self.polite_negative)
            .cloned()
            .collect()
    }
}

/// What conjugates so, as [`Conjugations::group`]: verbs, い-adjectives, な-adjectives
pub const VERB: &str = "verb";
pub const ADJECTIVE: &str = "adj-i";
pub const NA_ADJECTIVE: &str = "adj-na";

/// The more forms' groups, by what they're made from, in the order the results show them
pub const TE: &str = "て-form";
pub const STEM: &str = "ます-stem";
pub const TA: &str = "た-form";
pub const NEGATIVE: &str = "Negative";
pub const DICTIONARY: &str = "Dictionary form";
pub const COMMANDS: &str = "Commands";
pub const OTHER: &str = "Other";

/// `s` without its last `n` characters
fn drop_last(s: &str, n: usize) -> &str {
    match s.char_indices().rev().nth(n.saturating_sub(1)) {
        Some((i, _)) if n > 0 => &s[..i],
        _ if n == 0 => s,
        _ => "",
    }
}

/// `a` and `b` as one string
fn c(a: &str, b: &str) -> String {
    let mut out = String::with_capacity(a.len() + b.len());
    out.push_str(a);
    out.push_str(b);
    out
}

/// `expression`'s conjugations (`reading` its kana), none if it doesn't conjugate or the parts
/// of speech don't say how. `rules`: each dictionary entry's rules (space-separated);
/// `parts_of_speech`: its tags and definitions, searched for the parts of speech the rules don't
/// have. `suru`: the word was found as a する verb (勉強した), so it's one even if no entry says.
/// A noun can be both a する verb and a な-adjective (心配), so it has both tables, in the
/// order the parts of speech give them (the する verb first if it was found as one).
pub fn conjugate<R: AsRef<str>, P: AsRef<str>>(
    expression: &str,
    reading: &str,
    rules: &[R],
    parts_of_speech: &[P],
    suru: bool,
) -> Vec<Conjugations> {
    let kana = if reading.is_empty() { expression } else { reading };
    let pos = |i: usize| parts_of_speech.get(i).map_or("", |p| p.as_ref());
    let ruled = rules
        .iter()
        .enumerate()
        .find_map(|(i, r)| kind(expression, kana, &r.as_ref().split(' ').collect(), pos(i)).map(|k| (k, i)));
    let all_parts = || parts_of_speech.iter().map(|p| p.as_ref()).collect::<Vec<_>>().join("\n");
    let kinds = match &ruled {
        Some((kind, _)) => vec![*kind],
        None => noun_kinds(expression, &all_parts(), suru),
    };
    let transitive = ruled.and_then(|(_, i)| transitive(pos(i))).or_else(|| transitive(&all_parts()));
    kinds
        .into_iter()
        .filter_map(|kind| {
            let written = rows(kind, expression, transitive)?;
            let spoken = rows(kind, kana, transitive).filter(|s| s.len() == written.len())?;
            let mut rows = Vec::new();
            let mut more = Vec::new();
            for (w, k) in written.into_iter().zip(spoken) {
                let cell = |i: usize| {
                    w.cells[i]
                        .iter()
                        .zip(&k.cells[i])
                        .map(|(text, in_kana)| Form::new(text.clone(), in_kana.clone()))
                        .collect()
                };
                let row = Row {
                    name: w.name.to_string(),
                    affirmative: cell(0),
                    negative: cell(1),
                    polite_affirmative: cell(2),
                    polite_negative: cell(3),
                    description: description(w.name).to_string(),
                    guessed: false,
                    group: w.group.to_string(),
                };
                if w.more { more.push(row) } else { rows.push(row) }
            }
            // The honorific and humble forms before the ます-stem
            let at = rows.iter().position(|r| r.name == "ます-stem").unwrap_or(rows.len());
            rows.splice(at..at, keigo(kind, expression, kana, transitive));
            let group = match kind {
                Kind::Adjective { .. } => ADJECTIVE,
                Kind::NaAdjective => NA_ADJECTIVE,
                _ => VERB,
            };
            Some(Conjugations {
                kind: kind.label().to_string(),
                rows,
                more,
                group: group.to_string(),
            })
        })
        .collect()
}

/// Where `code` is in `text` on its own, between whitespace (Java's) or the ends: where the
/// regex `(^|\s)code(\s|$)` finds it
fn token_at(text: &str, code: &str) -> Option<usize> {
    let space = |c: Option<char>| c.is_none_or(|c| matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r'));
    text.match_indices(code).find_map(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + code.len()..].chars().next();
        (space(before) && space(after)).then(|| at - before.map_or(0, char::len_utf8))
    })
}

/// Whether a verb is transitive by the first sense its parts of speech say ("vt", "vi", or
/// Jitendex's titles); None if they don't say
fn transitive(parts_of_speech: &str) -> Option<bool> {
    let at = |code: &str, title: &str| {
        let title = format!("\"{title}\"");
        [token_at(parts_of_speech, code), parts_of_speech.find(&title)]
            .into_iter()
            .flatten()
            .min()
    };
    let vt = at("vt", "transitive verb");
    let vi = at("vi", "intransitive verb");
    match (vt, vi) {
        (Some(vt), Some(vi)) => Some(vt < vi),
        (Some(_), None) => Some(true),
        (None, Some(_)) => Some(false),
        (None, None) => None,
    }
}

/// Without rules: what JMdict's parts of speech, as a tag (JMdict for Yomitan's "vs", "adj-na")
/// or a definition's (Jitendex's titles) say the noun is, the first said first.
fn noun_kinds(expression: &str, parts_of_speech: &str, suru: bool) -> Vec<Kind> {
    let at = |code: &str, title: &str| -> Option<i64> {
        [token_at(parts_of_speech, code), parts_of_speech.find(title)]
            .into_iter()
            .flatten()
            .min()
            .map(|i| i as i64)
    };
    let suru_at = if expression.ends_with("する") {
        None
    } else if suru {
        Some(-1)
    } else {
        at("vs", "takes the aux. verb suru")
    };
    let mut kinds: Vec<(i64, Kind)> = [
        suru_at.map(|i| {
            (
                i,
                Kind::Suru {
                    noun: true,
                    special: false,
                },
            )
        }),
        at("adj-na", "adjectival nouns or quasi-adjectives (keiyodoshi)").map(|i| (i, Kind::NaAdjective)),
    ]
    .into_iter()
    .flatten()
    .collect();
    kinds.sort_by_key(|k| k.0);
    kinds.into_iter().map(|k| k.1).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `special`: 行く's -って, ある's ない, くださる's -い, 問う's -うて
    Godan {
        special: Option<Special>,
    },
    /// `kureru`: くれる, whose imperative is くれ
    Ichidan {
        kureru: bool,
    },
    /// `noun`: the dictionary has the noun (勉強), without する; `special`: 愛する, which goes like 愛す
    Suru {
        noun: bool,
        special: bool,
    },
    Kuru,
    Zuru,
    /// `ii`: いい and words ending in it, which conjugate as よい
    Adjective {
        ii: bool,
    },
    NaAdjective,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Godan { special: None } => "godan verb",
            Kind::Godan { special: Some(_) } => "godan verb, irregular",
            Kind::Ichidan { .. } => "ichidan verb",
            Kind::Suru { special: true, .. } => "する verb, special",
            Kind::Suru { .. } => "する verb",
            Kind::Kuru => "irregular verb (来る)",
            Kind::Zuru => "ずる verb",
            Kind::Adjective { .. } => "い-adjective",
            Kind::NaAdjective => "な-adjective",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Special {
    Iku,
    Aru,
    AruHonorific,
    UTe,
}

const GODAN_ENDINGS: [char; 9] = ['う', 'く', 'ぐ', 'す', 'つ', 'ぬ', 'ぶ', 'む', 'る'];

const HONORIFIC_ENDINGS: [&str; 5] = ["いらっしゃる", "おっしゃる", "くださる", "なさる", "ござる"];

fn kind(expression: &str, kana: &str, rules: &HashSet<&str>, parts_of_speech: &str) -> Option<Kind> {
    // Tags are space-separated; a definition's JSON never has a code on its own between spaces
    let tags: HashSet<&str> = parts_of_speech.split(' ').collect();
    let says = |code: &str, title: &str| tags.contains(code) || parts_of_speech.contains(title);
    let ends_both = |written: &str, spoken: &str| expression.ends_with(written) && kana.ends_with(spoken);
    if rules.contains("vk") {
        // Jitendex has some 来る compounds without a reading (やって來る)
        return ((kanji_kuru(expression) && (kana.ends_with("くる") || kana == expression)) || ends_both("くる", "くる"))
            .then_some(Kind::Kuru);
    }
    if rules.contains("vz") {
        return ends_both("ずる", "ずる").then_some(Kind::Zuru);
    }
    if rules.contains("vs") {
        let verb = expression.ends_with("する") || expression.ends_with("為る");
        // Classical す verbs (宣す, "vs-c"), which Jitendex gives the rules of する verbs
        let classical = !verb && (says("vs-c", "precursor to the modern suru") || kana.ends_with('す'));
        let fits = if verb { kana.ends_with("する") } else { !classical };
        return fits.then_some(Kind::Suru {
            noun: !verb,
            special: verb && says("vs-s", "suru verb - special class"),
        });
    }
    if rules.contains("v1") {
        let kureru = kana.ends_with("くれる") && (expression.ends_with("くれる") || expression.ends_with("呉れる"));
        return (expression.ends_with('る') && kana.ends_with('る')).then_some(Kind::Ichidan { kureru });
    }
    if rules.contains("v5") {
        let last = expression.chars().next_back();
        if !last.is_some_and(|l| GODAN_ENDINGS.contains(&l)) || kana.chars().next_back() != last {
            return None;
        }
        let special = if ["ある", "有る", "在る"].contains(&expression) {
            Some(Special::Aru)
        } else if ends_both("行く", "いく")
            || ends_both("行く", "ゆく")
            || ends_both("逝く", "いく")
            || ends_both("逝く", "ゆく")
            || ends_both("往く", "ゆく")
            || (expression == kana && (kana.ends_with("いく") || kana.ends_with("ゆく")) && says("v5k-s", "Iku/Yuku special class"))
        {
            Some(Special::Iku)
        } else if HONORIFIC_ENDINGS.iter().any(|e| kana.ends_with(e)) {
            Some(Special::AruHonorific)
        } else if ["とう", "こう"].contains(&kana) && ["問う", "請う", "乞う", "恋う", "とう", "こう"].contains(&expression)
        {
            Some(Special::UTe)
        } else {
            None
        };
        return Some(Kind::Godan { special });
    }
    if rules.contains("adj-i") {
        // かわいい is an い-adjective of its own; only those the parts of speech say go like いい
        return expression.ends_with('い').then_some(Kind::Adjective {
            ii: ends_both("いい", "いい") && says("adj-ix", "yoi/ii class"),
        });
    }
    // No rules: JMdict's parts of speech, as a tag (JMdict for Yomitan) or a definition's (Jitendex's)
    (says("adj-ix", "yoi/ii class") && ends_both("いい", "いい")).then_some(Kind::Adjective { ii: true })
}

/// A row's cells (affirmative, negative, polite affirmative, polite negative) for one spelling
/// of the word; `more`: one of the more forms ([`Conjugations::more`]), made from `group`
struct Cells {
    name: &'static str,
    cells: [Vec<String>; 4],
    more: bool,
    group: &'static str,
}

impl Cells {
    fn new(name: &'static str, cells: Vec<Vec<String>>, more: bool, group: &'static str) -> Self {
        let mut cells = cells.into_iter();
        let cells = std::array::from_fn(|_| cells.next().unwrap_or_default());
        Cells { name, cells, more, group }
    }
}

/// A row of the table: `cells!("Present", vec![…], vec![…])`
macro_rules! cells {
    ($name:expr $(, $cell:expr)* $(,)?) => {
        Cells::new($name, vec![$($cell),*], false, "")
    };
}

/// One of the more forms, made from `group`: `more!(TE, "Try (てみる)", vec![…])`; Some, for lists
/// some of whose forms only some words have
macro_rules! more {
    ($group:expr, $name:expr $(, $cell:expr)* $(,)?) => {
        Some(Cells::new($name, vec![$($cell),*], true, $group))
    };
}

/// What a verb's forms are made from, for one spelling of it
#[derive(Clone)]
struct Verb {
    dictionary: String,
    /// Before ない: 書か, 食べ, し, こ (ある: nothing, its negative is ない)
    nai: String,
    /// Before ます: 書き
    masu: String,
    te: String,
    ta: String,
    /// Ichidan verbs of their own: 書ける, 書かれる, 書かせる, 書かされる (none for ある)
    potential: Option<String>,
    passive: Option<String>,
    causative: Option<String>,
    causative_passive: Option<String>,
    volitional: String,
    imperative: String,
    ba: String,
    /// Before たい: as [masu] but for いらっしゃる's kind (いらっしゃいます, いらっしゃりたい)
    tai: String,
    /// Before ずに: as [nai] but for する (せずに)
    zu: String,
    /// 食べれる, 来れる: ichidan verbs' and 来る's potential without ら
    colloquial_potential: Option<String>,
    /// 書かす, 食べさす
    short_causative: Option<String>,
    /// ある, which has few of the forms made with others
    aru: bool,
    /// Godan verbs' long causative-passive, besides [causative_passive]'s short one: 書かせられる
    causative_passive_long: Option<String>,
    /// The written imperative, where it isn't [imperative]: 食べよ, 勉強せよ
    written_imperative: Option<String>,
}

impl Verb {
    /// A verb with the forms most have: [tai] as [masu], [zu] as [nai], and none of the others
    fn new(
        dictionary: String,
        nai: String,
        masu: String,
        te: String,
        ta: String,
        potential: Option<String>,
        passive: Option<String>,
        causative: Option<String>,
        causative_passive: Option<String>,
        volitional: String,
        imperative: String,
        ba: String,
    ) -> Self {
        Verb {
            tai: masu.clone(),
            zu: nai.clone(),
            dictionary,
            nai,
            masu,
            te,
            ta,
            potential,
            passive,
            causative,
            causative_passive,
            volitional,
            imperative,
            ba,
            colloquial_potential: None,
            short_causative: None,
            aru: false,
            causative_passive_long: None,
            written_imperative: None,
        }
    }
}

/// `transitive`: whether the verb is, for てある; None if the parts of speech don't say
fn rows(kind: Kind, word: &str, transitive: Option<bool>) -> Option<Vec<Cells>> {
    match kind {
        Kind::Adjective { ii } => adjective(word, ii),
        Kind::NaAdjective => Some(na_adjective(word)),
        _ => verb(kind, word).map(|v| verb_rows(&v, transitive == Some(true))),
    }
}

fn verb(kind: Kind, word: &str) -> Option<Verb> {
    match kind {
        Kind::Godan { special } => godan(word, word, special),
        Kind::Ichidan { kureru } => Some(ichidan(word, drop_last(word, 1), kureru)),
        Kind::Suru { noun, special } => {
            let base = if noun { word } else { drop_last(word, 2) };
            if special {
                godan(&c(base, "す"), word, None).map(|v| Verb {
                    ba: c(base, "すれば"),
                    ..v
                })
            } else {
                Some(Verb {
                    zu: c(base, "せ"),
                    written_imperative: Some(c(base, "せよ")),
                    ..Verb::new(
                        c(base, "する"),
                        c(base, "し"),
                        c(base, "し"),
                        c(base, "して"),
                        c(base, "した"),
                        Some(c(base, "できる")),
                        Some(c(base, "される")),
                        Some(c(base, "させる")),
                        Some(c(base, "させられる")),
                        c(base, "しよう"),
                        c(base, "しろ"),
                        c(base, "すれば"),
                    )
                })
            }
        }
        Kind::Kuru => {
            // 来る keeps its kanji, and only its reading changes; くる's kana do
            let (ko, ki, ku) = if kanji_kuru(word) {
                let stem = drop_last(word, 1);
                (stem.to_string(), stem.to_string(), stem.to_string())
            } else {
                let stem = drop_last(word, 2);
                (c(stem, "こ"), c(stem, "き"), c(stem, "く"))
            };
            Some(Verb {
                colloquial_potential: Some(c(&ko, "れる")),
                ..Verb::new(
                    word.to_string(),
                    ko.clone(),
                    ki.clone(),
                    c(&ki, "て"),
                    c(&ki, "た"),
                    Some(c(&ko, "られる")),
                    Some(c(&ko, "られる")),
                    Some(c(&ko, "させる")),
                    Some(c(&ko, "させられる")),
                    c(&ko, "よう"),
                    c(&ko, "い"),
                    c(&ku, "れば"),
                )
            })
        }
        // 信ずる goes like 信じる, but for its dictionary form and 信ずれば
        Kind::Zuru => Some(Verb {
            ba: c(drop_last(word, 1), "れば"),
            ..ichidan(word, &c(drop_last(word, 2), "じ"), false)
        }),
        Kind::Adjective { .. } | Kind::NaAdjective => None,
    }
}

fn kanji_kuru(word: &str) -> bool {
    word.ends_with("来る") || word.ends_with("來る")
}

fn ichidan(dictionary: &str, stem: &str, kureru: bool) -> Verb {
    Verb {
        colloquial_potential: Some(c(stem, "れる")),
        short_causative: Some(c(stem, "さす")),
        written_imperative: if kureru { None } else { Some(c(stem, "よ")) },
        ..Verb::new(
            dictionary.to_string(),
            stem.to_string(),
            stem.to_string(),
            c(stem, "て"),
            c(stem, "た"),
            Some(c(stem, "られる")),
            Some(c(stem, "られる")),
            Some(c(stem, "させる")),
            Some(c(stem, "させられる")),
            c(stem, "よう"),
            if kureru { stem.to_string() } else { c(stem, "ろ") },
            c(stem, "れば"),
        )
    }
}

/// `word` a godan verb (`dictionary` is how the dictionary writes it: 愛する for 愛す)
fn godan(word: &str, dictionary: &str, special: Option<Special>) -> Option<Verb> {
    let last = word.chars().next_back()?;
    let row = GODAN_ENDINGS.iter().position(|&e| e == last)?;
    let base = drop_last(word, 1);
    let with = |kana: &str| {
        let mut s = base.to_string();
        s.push(kana.chars().nth(row).expect("a kana per ending"));
        s
    };
    let a = with("わかがさたなばまら");
    let i = with("いきぎしちにびみり");
    let e = with("えけげせてねべめれ");
    let o = with("おこごそとのぼもろ");
    let (te, ta) = match special {
        Some(Special::Iku) => (c(base, "って"), c(base, "った")),
        Some(Special::UTe) => (c(word, "て"), c(word, "た")),
        _ => match last {
            'う' | 'つ' | 'る' => (c(base, "って"), c(base, "った")),
            'く' => (c(base, "いて"), c(base, "いた")),
            'ぐ' => (c(base, "いで"), c(base, "いだ")),
            'す' => (c(base, "して"), c(base, "した")),
            _ => (c(base, "んで"), c(base, "んだ")),
        },
    };
    let honorific = special == Some(Special::AruHonorific);
    let aru = special == Some(Special::Aru);
    let unless_aru = |form: String| if aru { None } else { Some(form) };
    Some(Verb {
        tai: i.clone(),
        short_causative: unless_aru(c(&a, "す")),
        aru,
        causative_passive_long: if aru || last == 'す' { None } else { Some(c(&a, "せられる")) },
        ..Verb::new(
            dictionary.to_string(),
            if aru { String::new() } else { a.clone() },
            if honorific { c(base, "い") } else { i.clone() },
            te,
            ta,
            unless_aru(c(&e, "る")),
            unless_aru(c(&a, "れる")),
            unless_aru(c(&a, "せる")),
            unless_aru(if last == 'す' { c(&a, "せられる") } else { c(&a, "される") }),
            c(&o, "う"),
            if honorific { c(base, "い") } else { e.clone() },
            c(&e, "ば"),
        )
    })
}

fn verb_rows(v: &Verb, transitive: bool) -> Vec<Cells> {
    let ichidan = |name: &'static str, forms: &[&Option<String>]| -> Option<Cells> {
        let forms: Vec<String> = forms.iter().filter_map(|f| f.as_ref().cloned()).collect();
        if forms.is_empty() {
            return None;
        }
        let stems: Vec<&str> = forms.iter().map(|f| drop_last(f, 1)).collect();
        let with = |ending: &str| stems.iter().map(|s| c(s, ending)).collect::<Vec<_>>();
        Some(cells!(name, forms.clone(), with("ない"), with("ます"), with("ません")))
    };
    let mut rows: Vec<Cells> = [
        Some(cells!(
            "Present",
            vec![v.dictionary.clone()],
            vec![c(&v.nai, "ない")],
            vec![c(&v.masu, "ます")],
            vec![c(&v.masu, "ません")]
        )),
        Some(cells!(
            "Past",
            vec![v.ta.clone()],
            vec![c(&v.nai, "なかった")],
            vec![c(&v.masu, "ました")],
            vec![c(&v.masu, "ませんでした")]
        )),
        Some(cells!(
            "て-form",
            vec![v.te.clone()],
            vec![c(&v.nai, "ないで"), c(&v.nai, "なくて")]
        )),
        Some(cells!(
            "Volitional",
            vec![v.volitional.clone()],
            vec![],
            vec![c(&v.masu, "ましょう")]
        )),
        Some(cells!(
            "Imperative",
            vec![v.imperative.clone()],
            vec![c(&v.dictionary, "な")],
            vec![c(&v.te, "ください")],
            vec![c(&v.nai, "ないでください")]
        )),
        Some(cells!("ば-conditional", vec![v.ba.clone()], vec![c(&v.nai, "なければ")])),
        Some(cells!("たら-conditional", vec![c(&v.ta, "ら")], vec![c(&v.nai, "なかったら")])),
        Some(cells!("Want to (たい)", vec![c(&v.tai, "たい")], vec![c(&v.tai, "たくない")])),
        ichidan("Potential", &[&v.potential]),
        ichidan("Passive", &[&v.passive]),
        ichidan("Causative", &[&v.causative]),
        ichidan("Causative-passive", &[&v.causative_passive, &v.causative_passive_long]),
        Some(cells!("ます-stem", vec![v.masu.clone()])),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !v.aru {
        rows.extend(verb_more(v, transitive));
    }
    rows
}

/// The forms made with a verb's て-form, stems and negative: ている, てしまう, なきゃ…, by what
/// they're made from; てある only for a `transitive` verb (窓が開けてある), which it's for.
fn verb_more(v: &Verb, transitive: bool) -> Vec<Cells> {
    // 読んで: 読んじゃう, 読んどく, 読んじゃだめ
    let voiced = v.te.ends_with('で');
    let t = drop_last(&v.te, 1);
    let te = |plain: &str, voiced_form: &str| c(t, if voiced { voiced_form } else { plain });
    // する verbs: するべき and すべき
    let suru = v.dictionary.ends_with("する") && v.zu.ends_with('せ');
    [
        more!(
            TE,
            "Progressive (ている)",
            vec![c(&v.te, "いる")],
            vec![c(&v.te, "いない")],
            vec![c(&v.te, "います")],
            vec![c(&v.te, "いません")]
        ),
        more!(TE, "Progressive, casual (てる)", vec![c(&v.te, "る")], vec![c(&v.te, "ない")]),
        if transitive {
            more!(TE, "Done and so (てある)", vec![c(&v.te, "ある")], vec![c(&v.te, "ない")])
        } else {
            None
        },
        more!(
            TE,
            "Completed (てしまう)",
            vec![c(&v.te, "しまう"), te("ちゃう", "じゃう"), te("ちまう", "じまう")]
        ),
        more!(TE, "In advance (ておく)", vec![c(&v.te, "おく"), te("とく", "どく")]),
        more!(TE, "Try (てみる)", vec![c(&v.te, "みる")]),
        more!(TE, "For someone (てあげる)", vec![c(&v.te, "あげる")]),
        more!(TE, "For me (てくれる)", vec![c(&v.te, "くれる")], vec![c(&v.te, "くれない")]),
        more!(TE, "Get it done (てもらう)", vec![c(&v.te, "もらう")]),
        more!(TE, "Going on (ていく)", vec![c(&v.te, "いく")]),
        more!(TE, "Coming (てくる)", vec![c(&v.te, "くる")]),
        more!(TE, "After (てから)", vec![c(&v.te, "から")]),
        more!(TE, "Even if (ても)", vec![c(&v.te, "も")], vec![c(&v.nai, "なくても")]),
        more!(
            TE,
            "Ask someone to (てほしい)",
            vec![c(&v.te, "ほしい")],
            vec![c(&v.nai, "ないでほしい")]
        ),
        more!(
            TE,
            "May (てもいい)",
            vec![c(&v.te, "もいい"), c(&v.te, "もかまわない")],
            vec![c(&v.nai, "なくてもいい"), c(&v.nai, "なくていい")]
        ),
        more!(
            TE,
            "Mustn't (てはいけない)",
            vec![
                c(&v.te, "はいけない"),
                c(&v.te, "はならない"),
                c(&v.te, "はだめ"),
                te("ちゃだめ", "じゃだめ")
            ]
        ),
        more!(
            TE,
            "Glad (てよかった)",
            vec![c(&v.te, "よかった")],
            vec![c(&v.nai, "なくてよかった")]
        ),
        more!(TE, "Sorry for (てすみません)", vec![c(&v.te, "すみません")]),
        more!(STEM, "While (ながら)", vec![c(&v.tai, "ながら")]),
        more!(STEM, "About to (そう)", vec![c(&v.tai, "そう")], vec![c(&v.nai, "なさそう")]),
        more!(STEM, "Easy to (やすい)", vec![c(&v.tai, "やすい")]),
        more!(STEM, "Hard to (にくい)", vec![c(&v.tai, "にくい")]),
        more!(STEM, "Too much (すぎる)", vec![c(&v.tai, "すぎる")]),
        more!(STEM, "Wants to, of others (たがる)", vec![c(&v.tai, "たがる")]),
        more!(STEM, "Won't at all (はしない)", vec![c(&v.tai, "はしない"), c(&v.tai, "やしない")]),
        more!(STEM, "Tends to (がち)", vec![c(&v.tai, "がち")]),
        more!(STEM, "Way of (方)", vec![c(&v.tai, "方")]),
        more!(STEM, "Go to (に行く)", vec![c(&v.tai, "に行く")]),
        more!(STEM, "Come to (に来る)", vec![c(&v.tai, "に来る")]),
        more!(STEM, "Rude (やがる)", vec![c(&v.tai, "やがる")]),
        more!(STEM, "Polite て-form (まして)", vec![c(&v.masu, "まして")]),
        more!(
            STEM,
            "Polite conditional (ましたら)",
            vec![c(&v.masu, "ましたら"), c(&v.masu, "ますれば")]
        ),
        more!(TA, "Listing (たり)", vec![c(&v.ta, "り")], vec![c(&v.nai, "なかったり")]),
        more!(TA, "Just did (たばかり)", vec![c(&v.ta, "ばかり")]),
        more!(
            TA,
            "Had better (たほうがいい)",
            vec![c(&v.ta, "ほうがいい")],
            vec![c(&v.nai, "ないほうがいい")]
        ),
        more!(TA, "How about (たらどう)", vec![c(&v.ta, "らどう"), c(&v.te, "はどう")]),
        more!(
            TA,
            "Have done (たことがある)",
            vec![c(&v.ta, "ことがある")],
            vec![c(&v.ta, "ことがない")]
        ),
        more!(
            NEGATIVE,
            "Must (なければならない)",
            vec![
                c(&v.nai, "なければならない"),
                c(&v.nai, "なければいけない"),
                c(&v.nai, "なくてはならない"),
                c(&v.nai, "なくてはいけない"),
                c(&v.nai, "なきゃ"),
                c(&v.nai, "なくちゃ"),
            ]
        ),
        more!(NEGATIVE, "Without (ずに)", vec![c(&v.zu, "ずに")]),
        more!(NEGATIVE, "Negative, classical (ず・ぬ)", vec![c(&v.zu, "ず"), c(&v.zu, "ぬ")]),
        more!(NEGATIVE, "Negative, casual (ん)", vec![c(&v.zu, "ん")]),
        more!(NEGATIVE, "Probably not (なかろう)", vec![c(&v.nai, "なかろう")]),
        more!(
            DICTIONARY,
            "Nominalized (の・こと)",
            vec![c(&v.dictionary, "の"), c(&v.dictionary, "こと")],
            vec![c(&v.nai, "ないの"), c(&v.nai, "ないこと")]
        ),
        more!(DICTIONARY, "When (と)", vec![c(&v.dictionary, "と")], vec![c(&v.nai, "ないと")]),
        more!(
            DICTIONARY,
            "If it's so (なら)",
            vec![c(&v.dictionary, "なら")],
            vec![c(&v.nai, "ないなら")]
        ),
        more!(
            DICTIONARY,
            "Because (から)",
            vec![c(&v.dictionary, "から"), c(&v.dictionary, "ので")],
            vec![c(&v.nai, "ないから"), c(&v.nai, "ないので")]
        ),
        more!(
            DICTIONARY,
            "I hear (そうだ)",
            vec![c(&v.dictionary, "そうだ")],
            vec![c(&v.nai, "ないそうだ")]
        ),
        more!(
            DICTIONARY,
            "Seems like (みたい)",
            vec![c(&v.dictionary, "みたい")],
            vec![c(&v.nai, "ないみたい")]
        ),
        more!(
            DICTIONARY,
            "Apparently (らしい)",
            vec![c(&v.dictionary, "らしい")],
            vec![c(&v.nai, "ないらしい")]
        ),
        more!(DICTIONARY, "Can (ことができる)", vec![c(&v.dictionary, "ことができる")]),
        more!(
            DICTIONARY,
            "Sometimes (ことがある)",
            vec![c(&v.dictionary, "ことがある")],
            vec![c(&v.nai, "ないことがある")]
        ),
        more!(DICTIONARY, "Decide to (ことにする)", vec![c(&v.dictionary, "ことにする")]),
        more!(DICTIONARY, "It's decided (ことになる)", vec![c(&v.dictionary, "ことになる")]),
        more!(DICTIONARY, "Before (前に)", vec![c(&v.dictionary, "前に")]),
        more!(
            DICTIONARY,
            "Should (べき)",
            if suru {
                vec![c(&v.dictionary, "べき"), c(drop_last(&v.dictionary, 2), "すべき")]
            } else {
                vec![c(&v.dictionary, "べき")]
            }
        ),
        more!(DICTIONARY, "Won't (まい)", vec![c(&v.dictionary, "まい")]),
        more!(DICTIONARY, "As soon as (が早いか)", vec![c(&v.dictionary, "が早いか")]),
        more!(DICTIONARY, "Without meaning to (ともなく)", vec![c(&v.dictionary, "ともなく")]),
        more!(COMMANDS, "Command, polite (なさい)", vec![c(&v.tai, "なさい")]),
        more!(COMMANDS, "Command, casual (な)", vec![c(&v.tai, "な")]),
        v.written_imperative
            .as_ref()
            .map(|it| Cells::new("Command, written (よ)", vec![vec![it.clone()]], true, COMMANDS)),
        more!(
            OTHER,
            "Should have (ばよかった)",
            vec![c(&v.ba, "よかった")],
            vec![c(&v.nai, "なければよかった")]
        ),
        v.colloquial_potential.as_ref().map(|it| {
            Cells::new(
                "Potential, casual (ら抜き)",
                vec![vec![it.clone()], vec![c(drop_last(it, 1), "ない")]],
                true,
                OTHER,
            )
        }),
        v.short_causative
            .as_ref()
            .map(|it| Cells::new("Causative, short", vec![vec![it.clone()]], true, OTHER)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn adjective(word: &str, ii: bool) -> Option<Vec<Cells>> {
    if !word.ends_with('い') {
        return None;
    }
    let stem = if ii {
        c(drop_last(word, 2), "よ")
    } else {
        drop_last(word, 1).to_string()
    };
    let stem = stem.as_str();
    // よさそう, なさそう: the stem is one kana
    let sou = if ii || ["よい", "良い", "好い", "ない", "無い"].contains(&word) {
        c(stem, "さそう")
    } else {
        c(stem, "そう")
    };
    Some(
        [
            Some(cells!(
                "Present",
                vec![word.to_string()],
                vec![c(stem, "くない")],
                vec![c(word, "です")],
                vec![c(stem, "くないです")]
            )),
            Some(cells!(
                "Past",
                vec![c(stem, "かった")],
                vec![c(stem, "くなかった")],
                vec![c(stem, "かったです")],
                vec![c(stem, "くなかったです")]
            )),
            Some(cells!("て-form", vec![c(stem, "くて")], vec![c(stem, "くなくて")])),
            Some(cells!("Adverb", vec![c(stem, "く")])),
            Some(cells!("ば-conditional", vec![c(stem, "ければ")], vec![c(stem, "くなければ")])),
            Some(cells!("たら-conditional", vec![c(stem, "かったら")], vec![c(stem, "くなかったら")])),
            Some(cells!("Seems (そう)", vec![sou], vec![c(stem, "くなさそう")])),
            Some(cells!("Noun (さ)", vec![c(stem, "さ")])),
            more!("", "Too (すぎる)", vec![c(stem, "すぎる")]),
            more!("", "Become (なる)", vec![c(stem, "くなる")]),
            more!("", "Make (する)", vec![c(stem, "くする")]),
            more!("", "Even if (ても)", vec![c(stem, "くても")]),
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

/// A な-adjective's forms: the word itself with だ, です, な, に… after it
fn na_adjective(word: &str) -> Vec<Cells> {
    [
        Some(cells!(
            "Present",
            vec![c(word, "だ")],
            vec![c(word, "じゃない"), c(word, "ではない")],
            vec![c(word, "です")],
            vec![c(word, "じゃありません"), c(word, "ではありません")]
        )),
        Some(cells!(
            "Past",
            vec![c(word, "だった")],
            vec![c(word, "じゃなかった")],
            vec![c(word, "でした")],
            vec![c(word, "じゃありませんでした")]
        )),
        Some(cells!("て-form", vec![c(word, "で")], vec![c(word, "じゃなくて")])),
        Some(cells!("Before a noun", vec![c(word, "な")])),
        Some(cells!("Adverb", vec![c(word, "に")])),
        Some(cells!("ば-conditional", vec![c(word, "なら")], vec![c(word, "じゃなければ")])),
        Some(cells!(
            "たら-conditional",
            vec![c(word, "だったら")],
            vec![c(word, "じゃなかったら")]
        )),
        Some(cells!("Seems (そう)", vec![c(word, "そう")], vec![c(word, "じゃなさそう")])),
        more!("", "Too (すぎる)", vec![c(word, "すぎる")]),
        more!("", "Become (なる)", vec![c(word, "になる")]),
        more!("", "Make (する)", vec![c(word, "にする")]),
        more!("", "Even if (でも)", vec![c(word, "でも")]),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A verb's honorific and humble forms (尊敬語, 謙譲語): those of its own (食べる: 召し上がる,
/// いただく) for the verbs that have them ([KEIGO]), else する verbs' 〜なさる and 〜いたす, else
/// the regular お〜になる and お〜する, the humble one only for a `transitive` verb (or one whose
/// parts of speech don't say). None for what happens rather than what people do: the
/// intransitive verb of a pair (壊れる, 開く, 始まる; [`verb_pairs`]), but for those people do
/// ([DONE_BY_PEOPLE]: 帰る, 乗る). None either for verbs whose ます-stem is one kana (見る, 寝る
/// have their own, お見になる isn't said), nor for ずる verbs, 愛する's kind or honorific verbs.
fn keigo(kind: Kind, expression: &str, kana: &str, transitive: Option<bool>) -> Vec<Row> {
    let row = |name: &str, forms: Vec<Form>, guessed: bool| Row {
        name: name.to_string(),
        polite_affirmative: forms.iter().map(|f| Form::new(polite(&f.text), polite(&f.kana))).collect(),
        affirmative: forms,
        negative: Vec::new(),
        polite_negative: Vec::new(),
        description: description(name).to_string(),
        guessed,
        group: String::new(),
    };
    let rows = |honorific: Vec<Form>, humble: Vec<Form>, guessed: bool| {
        let mut out = Vec::new();
        if !honorific.is_empty() {
            out.push(row("Honorific", honorific, guessed));
        }
        if !humble.is_empty() {
            out.push(row("Humble", humble, guessed));
        }
        out
    };
    if let Some(k) = KEIGO.iter().find(|k| k.spellings.contains(&expression) && (k.kind)(kind)) {
        return rows(k.honorific(), k.humble(), false);
    }
    match kind {
        Kind::Suru { noun, special } => {
            if special {
                return Vec::new();
            }
            let (w, k) = if noun {
                (expression, kana)
            } else {
                (drop_last(expression, 2), drop_last(kana, 2))
            };
            rows(
                vec![Form::new(c(w, "なさる"), c(k, "なさる"))],
                vec![Form::new(c(w, "いたす"), c(k, "いたす"))],
                false,
            )
        }
        Kind::Godan { .. } | Kind::Ichidan { .. } => {
            if kind
                == (Kind::Godan {
                    special: Some(Special::AruHonorific),
                })
            {
                return Vec::new();
            }
            let (Some(w), Some(k)) = (verb(kind, expression).map(|v| v.tai), verb(kind, kana).map(|v| v.tai)) else {
                return Vec::new();
            };
            if k.chars().count() < 2 {
                return Vec::new();
            }
            if !DONE_BY_PEOPLE.contains(&expression) && verb_pairs::of(expression, kana).iter().any(|p| p.transitive) {
                return Vec::new();
            }
            let humble = if transitive == Some(false) {
                Vec::new()
            } else {
                vec![Form::new(format!("お{w}する"), format!("お{k}する"))]
            };
            // The regular forms: a guess, as not every verb has them
            rows(vec![Form::new(format!("お{w}になる"), format!("お{k}になる"))], humble, true)
        }
        _ => Vec::new(),
    }
}

/// Intransitive verbs of pairs that people do, which have お〜になる: お帰りになる, お乗りになる
const DONE_BY_PEOPLE: [&str; 27] = [
    "帰る",
    "乗る",
    "入る",
    "戻る",
    "降りる",
    "起きる",
    "渡る",
    "通る",
    "集まる",
    "並ぶ",
    "進む",
    "移る",
    "上がる",
    "下がる",
    "残る",
    "回る",
    "動く",
    "立つ",
    "座る",
    "休む",
    "泊まる",
    "止まる",
    "逃げる",
    "隠れる",
    "向かう",
    "揃う",
    "続く",
];

/// A keigo verb's polite form: 召し上がります, いらっしゃいます, ご存じです, 拝見します
fn polite(word: &str) -> String {
    if word.ends_with('だ') {
        c(drop_last(word, 1), "です")
    } else if word.ends_with("する") {
        c(drop_last(word, 2), "します")
    } else if HONORIFIC_ENDINGS.iter().any(|e| word.ends_with(e)) {
        c(drop_last(word, 1), "います")
    } else if ICHIDAN_KEIGO.iter().any(|k| word == *k || word.ends_with(k)) {
        c(drop_last(word, 1), "ます")
    } else {
        godan(word, word, None).map_or_else(|| word.to_string(), |v| c(&v.masu, "ます"))
    }
}

/// The ichidan verbs among [KEIGO]'s: the others are godan verbs or する
const ICHIDAN_KEIGO: [&str; 14] = [
    "見える",
    "みえる",
    "申し上げる",
    "もうしあげる",
    "存じる",
    "ぞんじる",
    "存じ上げる",
    "ぞんじあげる",
    "差し上げる",
    "さしあげる",
    "お目にかける",
    "おめにかける",
    "ご覧に入れる",
    "ごらんにいれる",
];

/// Verbs with honorific or humble words of their own, by how they're written; `kind`: the kind they must be (いる "to be", not 要る)
struct Keigo {
    spellings: &'static [&'static str],
    honorific: &'static str,
    humble: &'static str,
    kind: fn(Kind) -> bool,
}

impl Keigo {
    fn honorific(&self) -> Vec<Form> {
        keigo_forms(self.honorific)
    }

    fn humble(&self) -> Vec<Form> {
        keigo_forms(self.humble)
    }
}

// "召し上がる めしあがる, いただく いただく"
fn keigo_forms(list: &str) -> Vec<Form> {
    list.split(", ")
        .filter(|f| !f.is_empty())
        .map(|f| {
            let (w, k) = f.split_once(' ').expect("written and kana");
            Form::new(w, k)
        })
        .collect()
}

const fn any(_: Kind) -> bool {
    true
}

const KEIGO: [Keigo; 22] = [
    Keigo {
        spellings: &["食べる", "喰べる", "たべる", "飲む", "呑む", "のむ"],
        honorific: "召し上がる めしあがる",
        humble: "いただく いただく",
        kind: any,
    },
    Keigo {
        spellings: &["いる", "居る"],
        honorific: "いらっしゃる いらっしゃる, おいでになる おいでになる",
        humble: "おる おる",
        kind: |k| matches!(k, Kind::Ichidan { .. }),
    },
    Keigo {
        spellings: &["行く", "往く", "いく", "ゆく"],
        honorific: "いらっしゃる いらっしゃる, おいでになる おいでになる",
        humble: "参る まいる, 伺う うかがう",
        kind: any,
    },
    Keigo {
        spellings: &["来る", "來る", "くる"],
        honorific: "いらっしゃる いらっしゃる, おいでになる おいでになる, 見える みえる",
        humble: "参る まいる",
        kind: |k| k == Kind::Kuru,
    },
    Keigo {
        spellings: &["する", "為る"],
        honorific: "なさる なさる",
        humble: "いたす いたす",
        kind: |k| matches!(k, Kind::Suru { .. }),
    },
    Keigo {
        spellings: &["言う", "云う", "いう"],
        honorific: "おっしゃる おっしゃる",
        humble: "申す もうす, 申し上げる もうしあげる",
        kind: any,
    },
    Keigo {
        spellings: &["見る", "観る", "視る", "みる"],
        honorific: "ご覧になる ごらんになる",
        humble: "拝見する はいけんする",
        kind: |k| matches!(k, Kind::Ichidan { .. }),
    },
    Keigo {
        spellings: &["知る", "しる"],
        honorific: "ご存じだ ごぞんじだ",
        humble: "存じる ぞんじる, 存じ上げる ぞんじあげる",
        kind: any,
    },
    Keigo {
        spellings: &["寝る", "ねる"],
        honorific: "お休みになる おやすみになる",
        humble: "",
        kind: |k| matches!(k, Kind::Ichidan { .. }),
    },
    Keigo {
        spellings: &["着る", "きる"],
        honorific: "お召しになる おめしになる",
        humble: "",
        kind: |k| matches!(k, Kind::Ichidan { .. }),
    },
    Keigo {
        spellings: &["くれる", "呉れる"],
        honorific: "くださる くださる",
        humble: "",
        kind: any,
    },
    Keigo {
        spellings: &["もらう", "貰う"],
        honorific: "",
        humble: "いただく いただく",
        kind: any,
    },
    Keigo {
        spellings: &["会う", "逢う"],
        honorific: "お会いになる おあいになる",
        humble: "お目にかかる おめにかかる",
        kind: any,
    },
    Keigo {
        spellings: &["聞く", "聴く", "訊く"],
        honorific: "お聞きになる おききになる",
        humble: "伺う うかがう, 拝聴する はいちょうする",
        kind: any,
    },
    Keigo {
        spellings: &["訪ねる", "訪れる"],
        honorific: "お訪ねになる おたずねになる",
        humble: "伺う うかがう",
        kind: any,
    },
    Keigo {
        spellings: &["思う", "想う", "おもう"],
        honorific: "お思いになる おおもいになる",
        humble: "存じる ぞんじる",
        kind: any,
    },
    Keigo {
        spellings: &["ある", "有る", "在る"],
        honorific: "おありになる おありになる",
        humble: "ござる ござる",
        kind: any,
    },
    Keigo {
        spellings: &["分かる", "判る", "解る", "わかる"],
        honorific: "お分かりになる おわかりになる",
        humble: "かしこまる かしこまる, 承知する しょうちする",
        kind: any,
    },
    Keigo {
        spellings: &["死ぬ"],
        honorific: "お亡くなりになる おなくなりになる",
        humble: "",
        kind: any,
    },
    Keigo {
        spellings: &["読む"],
        honorific: "お読みになる およみになる",
        humble: "拝読する はいどくする",
        kind: any,
    },
    Keigo {
        spellings: &["見せる"],
        honorific: "お見せになる おみせになる",
        humble: "お目にかける おめにかける, ご覧に入れる ごらんにいれる",
        kind: any,
    },
    Keigo {
        spellings: &["借りる"],
        honorific: "お借りになる おかりになる",
        humble: "拝借する はいしゃくする",
        kind: any,
    },
];

/// What each row's form is for, shown when its name is tapped; "" for one without a description
fn description(name: &str) -> &'static str {
    DESCRIPTIONS.get(name).copied().unwrap_or("")
}

static DESCRIPTIONS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| DESCRIPTION_LIST.iter().copied().collect());

const DESCRIPTION_LIST: &[(&str, &str)] = &[
    (
        "Present",
        "The plain form, for now, habits and the future: 毎日食べる \"I eat every day\", 明日行く \"I'll go tomorrow\". Under it the polite form (ます, です).",
    ),
    (
        "Past",
        "Something that happened or was so: 食べた \"ate\", 高かった \"was expensive\".",
    ),
    (
        "て-form",
        "Joins it to what comes next (食べて寝る \"eat and sleep\") and is the base of ている, てください, てもいい… The negative ないで is \"without doing\" or \"please don't\"; なくて is \"not, and so\".",
    ),
    (
        "Volitional",
        "\"Let's\" or \"I'll\": 食べよう \"let's eat\"; with と思う, \"I'm thinking of doing\". Polite: ましょう.",
    ),
    (
        "Imperative",
        "A blunt order (食べろ \"eat!\"), and な for \"don't!\". Mostly in manga, signs and from superiors; under it てください, the polite request.",
    ),
    (
        "ば-conditional",
        "\"If\", as a condition for what follows: 食べれば分かる \"if you eat it you'll see\". なければ: \"if not\"; なければならない is \"must\".",
    ),
    (
        "たら-conditional",
        "\"If\" or \"when\", the commonest in speech, also \"once it's done\": 食べたら行こう \"let's go once we've eaten\".",
    ),
    (
        "Want to (たい)",
        "\"I want to\" (食べたい). It goes like an い-adjective (食べたくない, 食べたかった). For others' wishes Japanese uses たがる.",
    ),
    (
        "Potential",
        "\"Can\": 食べられる \"can eat\". It's an ichidan verb itself; what can be done takes が: 寿司が食べられる. For ichidan verbs it looks like the passive.",
    ),
    (
        "Passive",
        "Something is done to the subject (ケーキが食べられた \"the cake was eaten\"), often unwelcome (雨に降られた \"I got rained on\"). Also a polite way to speak of a superior's actions.",
    ),
    (
        "Causative",
        "\"Make\" or \"let\" someone do: 子供に野菜を食べさせる \"make the child eat vegetables\". With てください: \"let me\".",
    ),
    (
        "Causative-passive",
        "\"Be made to\", against one's will: 野菜を食べさせられた \"I was made to eat vegetables\".",
    ),
    (
        "ます-stem",
        "The base of ます, たい, ながら, そう, やすい… and of compound verbs (食べ始める). Some are nouns as they are (休み, 話).",
    ),
    (
        "Honorific",
        "Respectful (尊敬語), for what someone you look up to does: お客様が召し上がる. The regular form is お〜になる; some verbs have words of their own. Under it the polite form.",
    ),
    (
        "Humble",
        "Humble (謙譲語), for what you do for or toward someone you look up to: 私が伺います. The regular form is お〜する; some verbs have words of their own. Under it the polite form.",
    ),
    (
        "Adverb",
        "Says how something is done: 高く飛ぶ \"fly high\", 静かに話す \"speak quietly\". Also with なる and する: 高くなる \"get expensive\".",
    ),
    (
        "Seems (そう)",
        "\"Looks like\", from how it seems: 美味しそう \"looks tasty\". いい and ない are よさそう and なさそう.",
    ),
    ("Noun (さ)", "The noun of the quality: 高さ \"height\", 寒さ \"the cold\"."),
    (
        "Before a noun",
        "な joins a な-adjective to a noun: 静かな部屋 \"a quiet room\". い-adjectives go before nouns as they are.",
    ),
    (
        "Progressive (ている)",
        "Doing it now (食べている \"is eating\"), or a state that's resulted (結婚している \"is married\", 来ている \"has come\").",
    ),
    ("Progressive, casual (てる)", "ている in speech, without い: 食べてる, 何してるの."),
    (
        "Completed (てしまう)",
        "Done completely, or done to one's regret: 食べてしまった \"ate it all\" or \"ate it, oops\". ちゃう (じゃう) in speech, ちまう (じまう) rougher.",
    ),
    (
        "In advance (ておく)",
        "Done for later, or left as it is: ビールを冷やしておく \"chill the beer (for later)\". とく (どく) in speech.",
    ),
    ("Try (てみる)", "Do to see how it is: 食べてみる \"try eating it\"."),
    ("After (てから)", "\"After doing\": 食べてから寝る \"sleep after eating\"."),
    (
        "Ask someone to (てほしい)",
        "\"I want you (someone) to\": 来てほしい \"I want you to come\"; ないでほしい, \"I don't want you to\".",
    ),
    (
        "May (てもいい)",
        "\"May\", \"it's all right to\": 食べてもいい？ \"can I eat it?\"; てもかまわない is more formal. なくてもいい (なくていい): \"don't have to\".",
    ),
    (
        "Mustn't (てはいけない)",
        "\"Must not\": 食べてはいけない. てはならない is firmer, for rules; てはだめ and ちゃだめ (じゃだめ) in speech.",
    ),
    (
        "Must (なければならない)",
        "\"Must\", \"have to\": 行かなければならない. ならない for duties from outside (rules), いけない for what one feels one must; なくては is a little more casual. なきゃ and なくちゃ in speech, the rest left unsaid.",
    ),
    (
        "Without (ずに)",
        "\"Without doing\", more written than ないで: 何も食べずに寝た \"went to bed without eating anything\". する: せずに.",
    ),
    (
        "While (ながら)",
        "Doing two things at once, by the same person: 音楽を聴きながら勉強する \"study while listening to music\".",
    ),
    (
        "Listing (たり)",
        "Some things among others: 食べたり飲んだりする \"eat and drink and so on\".",
    ),
    (
        "About to (そう)",
        "\"Looks like it will\": 雨が降りそう \"looks like rain\". Not the そう of hearsay, which comes after the plain form (降るそう \"I hear it will\").",
    ),
    (
        "Easy to (やすい)",
        "\"Easy to\": 読みやすい \"easy to read\". Goes like an い-adjective.",
    ),
    (
        "Hard to (にくい)",
        "\"Hard to\": 読みにくい \"hard to read\". Goes like an い-adjective.",
    ),
    (
        "Too much (すぎる)",
        "\"Too much\": 食べすぎる \"overeat\". An ichidan verb itself (食べすぎた).",
    ),
    (
        "Wants to, of others (たがる)",
        "Someone else wants to, as it shows: 子供が外に出たがる \"the child wants to go out\". A godan verb itself.",
    ),
    (
        "Won't (まい)",
        "Written: \"won't\" or \"surely won't\": 二度と行くまい \"I'll never go again\".",
    ),
    (
        "Potential, casual (ら抜き)",
        "The potential without ら (食べれる, 来れる), common in speech, frowned on in writing.",
    ),
    (
        "Causative, short",
        "A shorter causative, in speech: 書かす, 食べさす. It's a godan verb itself.",
    ),
    (
        "Too (すぎる)",
        "\"Too\": 高すぎる \"too expensive\", 静かすぎる. An ichidan verb itself. いい: よすぎる.",
    ),
    (
        "Become (なる)",
        "\"Become\", \"get\": 高くなる \"get expensive\", 静かになる \"get quiet\".",
    ),
    (
        "Make (する)",
        "\"Make it so\": 部屋を暖かくする \"warm the room\", 静かにする \"be quiet\".",
    ),
    (
        "Even if (ても)",
        "\"Even if\", \"however\": 雨が降っても行く \"I'll go even if it rains\", 高くても買う \"buy it even if it's expensive\".",
    ),
    (
        "Done and so (てある)",
        "Done by someone, and left that way, for a transitive verb: 窓が開けてある \"the window has been opened (and is open)\". What was done takes が.",
    ),
    (
        "For someone (てあげる)",
        "Doing it for someone else: 友達に本を読んであげる \"read a book to a friend\". Polite: てさしあげる; to those below: てやる.",
    ),
    (
        "For me (てくれる)",
        "Someone does it for me or us: 母が作ってくれた \"Mom made it for me\". With ない as a request: 手伝ってくれない？ \"won't you help me?\". Polite: てくださる.",
    ),
    (
        "Get it done (てもらう)",
        "Having someone do it, or getting it done for one: 友達に手伝ってもらった \"I got a friend to help me\". Polite: ていただく.",
    ),
    (
        "Going on (ていく)",
        "Going away while doing it, or going on from now: 持っていく \"take it along\", 増えていく \"keep increasing\". Also ってく in speech.",
    ),
    (
        "Coming (てくる)",
        "Coming here while doing it, or doing it and coming back, or up to now: 持ってくる \"bring it\", 買ってくる \"go and buy it\", 寒くなってきた \"it's got cold\".",
    ),
    ("Just did (たばかり)", "\"Just did\": 来たばかり \"has just come\"."),
    (
        "Had better (たほうがいい)",
        "\"You'd better\": 休んだほうがいい \"you'd better rest\". ないほうがいい: \"you'd better not\".",
    ),
    (
        "Negative, classical (ず・ぬ)",
        "The written negative: 食べず \"without eating\", 知らぬ \"not knowing\". Common in set phrases (思わず, 知らぬ間に). する: せず, せぬ.",
    ),
    (
        "Negative, casual (ん)",
        "ない in speech, rougher and often older-sounding or western Japanese: 分からん \"don't get it\", 知らん. する: せん.",
    ),
    (
        "Probably not (なかろう)",
        "Written: \"probably not\", \"surely not\": そう簡単ではなかろう \"it's surely not that easy\".",
    ),
    (
        "Can (ことができる)",
        "\"Can\", \"be able to\", more formal than the potential: 泳ぐことができる.",
    ),
    ("Decide to (ことにする)", "\"Decide to\": 行くことにした \"I've decided to go\"."),
    (
        "It's decided (ことになる)",
        "\"It's been decided that\", \"it turns out that\", by others or circumstances: 転勤することになった \"I'm being transferred\".",
    ),
    (
        "Before (前に)",
        "\"Before doing\", always with the dictionary form, even for the past: 寝る前に歯を磨いた.",
    ),
    ("Should (べき)", "\"Should\", \"ought to\": 行くべきだ. する: するべき or すべき."),
    (
        "Command, polite (なさい)",
        "A firm but polite order, from parents or teachers: 早く寝なさい \"go to bed now\"; also in exam instructions.",
    ),
    (
        "Command, written (よ)",
        "The written imperative of ichidan verbs and する: 答えよ \"answer\", 注意せよ \"take care\" (exam questions, signs, old texts).",
    ),
    (
        "Glad (てよかった)",
        "\"I'm glad\", \"it's good that\": 来てよかった \"I'm glad I came\". なくてよかった: \"glad I didn't\" or \"glad it didn't\".",
    ),
    (
        "Sorry for (てすみません)",
        "Apologising for having done it: 遅れてすみません \"sorry I'm late\". Politer: て申し訳ありません.",
    ),
    (
        "Won't at all (はしない)",
        "A strong \"won't\", \"doesn't at all\": 誰も信じはしない \"no one will believe it\". やしない in speech.",
    ),
    (
        "Tends to (がち)",
        "\"Tends to\", \"prone to\", mostly of something unwelcome: 忘れがち \"forgetful\", 遅れがちだ. Goes like a な-adjective.",
    ),
    (
        "Way of (方)",
        "\"The way of doing\", a noun: 食べ方 \"how to eat\", 書き方 \"how to write\". Its object takes の: 漢字の書き方. する nouns: 勉強の仕方.",
    ),
    (
        "Go to (に行く)",
        "Going somewhere to do it: 昼ご飯を食べに行く \"go (out) to eat lunch\".",
    ),
    ("Come to (に来る)", "Coming here to do it: 遊びに来る \"come over (to hang out)\"."),
    (
        "Rude (やがる)",
        "Scorn for what someone does, very rude: 笑いやがって \"(the nerve,) laughing at me\". Mostly in manga, from villains and toughs.",
    ),
    (
        "Polite て-form (まして)",
        "The て-form in polite speech, mostly in set phrases and formal talk: 初めまして, 遅れまして申し訳ありません.",
    ),
    (
        "Polite conditional (ましたら)",
        "たら and ば in very polite speech, as from shop staff: ご不明な点がございましたら \"should you have any questions\". ますれば is old-fashioned.",
    ),
    (
        "How about (たらどう)",
        "A suggestion, \"why don't you\": 休んだらどう？ \"why don't you rest?\". ては(どう) is more formal, and often the どう is left unsaid.",
    ),
    (
        "Have done (たことがある)",
        "\"Have done it before\", by experience: 日本に行ったことがある \"I've been to Japan\". たことがない: \"have never\".",
    ),
    (
        "Nominalized (の・こと)",
        "Makes the verb a noun, \"doing\": 食べるのが好き \"I like eating\", 趣味は読むことです. の for what's seen, heard or felt, こと for abstract facts and in set phrases.",
    ),
    (
        "When (と)",
        "\"When\", \"whenever\", for what always or naturally follows: 春になると暖かくなる \"it gets warm when spring comes\". ないと: \"if not\", also \"I have to\" with the rest unsaid (行かないと).",
    ),
    (
        "If it's so (なら)",
        "\"If (that's the case)\", taking up what was said or a plan: 行くならお土産を買ってきて \"if you're going, bring me something back\".",
    ),
    (
        "Because (から)",
        "\"Because\", the reason first: 雨が降るから行かない \"it's going to rain, so I won't go\". ので is softer and more polite, for reasons as facts.",
    ),
    (
        "I hear (そうだ)",
        "Hearsay, \"I hear that\": 雨が降るそうだ \"I hear it'll rain\". After the plain form, unlike the そう of \"looks like\" (降りそう).",
    ),
    (
        "Seems like (みたい)",
        "\"Seems\", \"looks like\", from what one sees or hears, in speech: 雨が降るみたい. ようだ is the more formal one.",
    ),
    (
        "Apparently (らしい)",
        "\"Apparently\", from what one's heard or gathered: 彼は来ないらしい \"apparently he isn't coming\".",
    ),
    (
        "Sometimes (ことがある)",
        "\"Sometimes\", \"there are times when\": 朝ご飯を食べないことがある \"sometimes I skip breakfast\". After the past (たことがある) it's \"have done\".",
    ),
    (
        "As soon as (が早いか)",
        "Written: \"no sooner than\", \"the moment\": ベルが鳴るが早いか教室を飛び出した \"no sooner did the bell ring than he dashed out\".",
    ),
    (
        "Without meaning to (ともなく)",
        "Written: doing it idly, without meaning to: 見るともなく窓の外を見ていた \"was gazing out the window absently\".",
    ),
    (
        "Command, casual (な)",
        "Short for なさい, friendly, from parents or older people: 早く食べな \"eat up\". Not the な after the dictionary form, which is \"don't\" (食べるな).",
    ),
    (
        "Should have (ばよかった)",
        "Regret, \"I should have\": もっと勉強すればよかった \"I should have studied more\". なければよかった: \"I shouldn't have\".",
    ),
    (
        "Even if (でも)",
        "\"Even if\": 下手でもいい \"it's fine even if you're bad at it\".",
    ),
];

#[cfg(test)]
#[path = "conjugator_tests.rs"]
mod tests;
