//! Port of the Kotlin core's `anki/Pronunciations.kt`.
//!
//! Pronunciations for the results page, as Yomitan shows them: IPA as it is, and pitch accents in
//! its three forms (pronunciation-generator.js), the reading with a line over its high morae that
//! drops where the pitch does (downstep notation), the downstep position in brackets, and a graph
//! of high and low dots.

use std::collections::BTreeSet;
use std::fmt::Write;

use indexmap::{IndexMap, IndexSet};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::anki::furigana::html as html_text;
use crate::dictionary::translator::TermGroup;
use crate::dictionary::yomitan::{MetaData, TermMeta};
use crate::org_json::opt_string;

/// A pitch accent or a phonetic transcription, with its tags
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Pronunciation {
    /// A phonetic transcription in IPA
    Transcription { ipa: String, tags: Vec<String> },
    Pitch(Pitch),
}

impl Pronunciation {
    pub fn tags(&self) -> &[String] {
        match self {
            Pronunciation::Transcription { tags, .. } => tags,
            Pronunciation::Pitch(p) => &p.tags,
        }
    }
}

/// A pitch accent: its downstep `position` (0: none), or Yomitan's `pattern` of H and L per
/// mora instead; its nasal and devoiced morae, counted from 1; and its tags.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pitch {
    pub position: i32,
    pub pattern: Option<String>,
    pub nasal: BTreeSet<i32>,
    pub devoice: BTreeSet<i32>,
    pub tags: Vec<String>,
}

impl Pitch {
    pub fn new(position: i32, pattern: Option<&str>, nasal: &[i32], devoice: &[i32], tags: &[&str]) -> Self {
        Pitch {
            position,
            pattern: pattern.map(str::to_string),
            nasal: nasal.iter().copied().collect(),
            devoice: devoice.iter().copied().collect(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
        }
    }

    /// Whether mora `index` (from 0) is high, as Yomitan's isMoraPitchHigh
    pub fn is_high(&self, index: usize) -> bool {
        if let Some(pattern) = &self.pattern {
            return pattern.chars().nth(index) == Some('H');
        }
        let index = index as i64;
        match self.position {
            0 => index > 0,
            1 => index < 1,
            p => (1..p as i64).contains(&index),
        }
    }

    /// The downstep position as Yomitan writes it: a pattern's downsteps, comma-separated
    pub fn position_text(&self) -> String {
        let Some(p) = &self.pattern else { return self.position.to_string() };
        let p: Vec<char> = p.chars().collect();
        let mut downsteps: Vec<i32> = (1..p.len()).filter(|&i| p[i - 1] == 'H' && p[i] == 'L').map(|i| i as i32).collect();
        if downsteps.is_empty() {
            downsteps.push(if p.first() == Some(&'L') { 0 } else { -1 });
        }
        downsteps.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(",")
    }
}

/// A dictionary's pronunciations of a reading
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub dictionary: String,
    pub pronunciations: Vec<Pronunciation>,
}

/// The forms pitch accents show in, as Yomitan's "Pitch accent" options (and their defaults)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PitchForms {
    pub text: bool,
    pub position: bool,
    pub graph: bool,
}

impl Default for PitchForms {
    fn default() -> Self {
        PitchForms { text: true, position: true, graph: false }
    }
}

impl PitchForms {
    pub fn any(&self) -> bool {
        self.text || self.position || self.graph
    }
}

/// The term's pronunciations of its reading, a group per dictionary as Yomitan shows them;
/// without its pitch accents unless `pitches` (Kotlin's default: true).
pub fn groups(term: &TermGroup, pitches: bool) -> Vec<Group> {
    let mut by_dictionary: IndexMap<&str, Vec<Pronunciation>> = IndexMap::new();
    for meta in &term.meta {
        if !((meta.mode == "ipa" || meta.mode == "pitch" && pitches) && meta.expression == term.expression) {
            continue;
        }
        let list = pronunciations(meta, &term.reading);
        if list.is_empty() {
            continue;
        }
        by_dictionary.entry(meta.dictionary.as_str()).or_default().extend(list);
    }
    by_dictionary
        .into_iter()
        .map(|(dictionary, list)| Group {
            dictionary: dictionary.to_string(),
            pronunciations: list.into_iter().collect::<IndexSet<_>>().into_iter().collect(),
        })
        .collect()
}

/// `meta`'s pitch accents or transcriptions if they're `reading`'s
fn pronunciations(meta: &TermMeta, reading: &str) -> Vec<Pronunciation> {
    if let Some(MetaData::Pitch { reading: r, .. }) = &meta.parsed
        && r != reading
    {
        return Vec::new();
    }
    let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&meta.data) else { return Vec::new() };
    let Some(data @ Value::Object(_)) = a.first() else { return Vec::new() };
    if opt_string(data, "reading") != reading {
        return Vec::new();
    }
    let key = if meta.mode == "pitch" { "pitches" } else { "transcriptions" };
    let Some(Value::Array(list)) = data.get(key) else { return Vec::new() };
    list.iter()
        .filter(|item| item.is_object())
        .filter_map(|item| {
            if meta.mode == "ipa" {
                let ipa = opt_string(item, "ipa");
                return (!ipa.is_empty()).then(|| Pronunciation::Transcription { ipa, tags: tags(item) });
            }
            let (position, pattern) = match item.get("position") {
                Some(Value::Number(n)) => (number_to_int(n), None),
                Some(Value::String(s)) => (0, Some(s.clone())),
                _ => return None,
            };
            Some(Pronunciation::Pitch(Pitch {
                position,
                pattern,
                nasal: morae_of(item, "nasal"),
                devoice: morae_of(item, "devoice"),
                tags: tags(item),
            }))
        })
        .collect()
}

/// Kotlin's `Number.toInt()`
fn number_to_int(n: &serde_json::Number) -> i32 {
    match n.as_i64() {
        Some(i) => i as i32,
        None => n.as_f64().map_or(0, |d| d as i32),
    }
}

/// A number or a list of them
fn morae_of(pitch: &Value, key: &str) -> BTreeSet<i32> {
    match pitch.get(key) {
        Some(Value::Number(n)) => BTreeSet::from([number_to_int(n)]),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| match v {
                Value::Number(n) => Some(number_to_int(n)),
                _ => None,
            })
            .collect(),
        _ => BTreeSet::new(),
    }
}

fn tags(item: &Value) -> Vec<String> {
    let Some(Value::Array(a)) = item.get("tags") else { return Vec::new() };
    a.iter()
        .map(|v| match v {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .filter(|t| !t.trim().is_empty())
        .collect()
}

/// `reading` with a line over its high morae that drops after the last one, as Yomitan's
/// createPronunciationText; a nasal mora's kana without its dakuten and a circle, a devoiced
/// one's in a dotted circle.
pub fn text(reading: &str, pitch: &Pitch) -> String {
    let mut s = String::from("<span class=\"pronunciation-text\">");
    for (i, mora) in morae(reading).iter().enumerate() {
        let nasal = pitch.nasal.contains(&(i as i32 + 1));
        let devoice = pitch.devoice.contains(&(i as i32 + 1));
        let _ = write!(
            s,
            "<span class=\"pronunciation-mora\" data-position=\"{i}\" data-pitch=\"{}\" data-pitch-next=\"{}\"",
            level(pitch.is_high(i)),
            level(pitch.is_high(i + 1))
        );
        if devoice {
            s.push_str(" data-devoice=\"true\"");
        }
        if nasal {
            s.push_str(" data-nasal=\"true\"");
        }
        s.push('>');
        for (k, c) in mora.chars().enumerate() {
            if nasal && k == 0 {
                s.push_str("<span class=\"pronunciation-character-group\"><span class=\"pronunciation-character\">");
                s.push_str(&html_text::escape(&without_dakuten(c).to_string()));
                s.push_str("</span><span class=\"pronunciation-nasal-diacritic\">゚</span>");
                s.push_str("<span class=\"pronunciation-nasal-indicator\"></span></span>");
            } else {
                let _ = write!(s, "<span class=\"pronunciation-character\">{}</span>", html_text::escape(&c.to_string()));
            }
        }
        if devoice {
            s.push_str("<span class=\"pronunciation-devoice-indicator\"></span>");
        }
        s.push_str("<span class=\"pronunciation-mora-line\"></span></span>");
    }
    s.push_str("</span>");
    s
}

/// The downstep position in brackets, as Yomitan's createPronunciationDownstepPosition
pub fn position(pitch: &Pitch) -> String {
    let n = html_text::escape(&pitch.position_text());
    format!(
        "<span class=\"pronunciation-downstep-notation\" data-downstep-position=\"{n}\">\
         <span class=\"pronunciation-downstep-notation-prefix\">[</span>\
         <span class=\"pronunciation-downstep-notation-number\">{n}</span>\
         <span class=\"pronunciation-downstep-notation-suffix\">]</span></span>"
    )
}

/// A dot per mora, high or low, joined by a line, and a triangle for the particle after the
/// word on a dashed line; the last high mora before a drop is a ringed dot. As Yomitan's
/// createPronunciationGraph.
pub fn graph(reading: &str, pitch: &Pitch) -> String {
    let count = morae(reading).len();
    let mut s = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"pronunciation-graph\" focusable=\"false\" viewBox=\"0 0 ");
    let _ = write!(s, "{} 100\">", 50 * (count + 1));
    if count > 0 {
        let y = |i: usize| if pitch.is_high(i) { 25 } else { 75 };
        let points: Vec<(usize, i32)> = (0..count).map(|i| (i * 50 + 25, y(i))).collect();
        let particle = (count * 50 + 25, y(count));
        let line: Vec<String> = points.iter().map(|(x, y)| format!("{x} {y}")).collect();
        let _ = write!(s, "<path class=\"pronunciation-graph-line\" d=\"M{}\"/>", line.join(" L"));
        let last = points[points.len() - 1];
        let _ = write!(
            s,
            "<path class=\"pronunciation-graph-line-tail\" d=\"M{} {} L{} {}\"/>",
            last.0, last.1, particle.0, particle.1
        );
        for (i, (x, y)) in points.iter().enumerate() {
            if pitch.is_high(i) && !pitch.is_high(i + 1) {
                let _ = write!(s, "<circle class=\"pronunciation-graph-dot-downstep1\" cx=\"{x}\" cy=\"{y}\" r=\"15\"/>");
                let _ = write!(s, "<circle class=\"pronunciation-graph-dot-downstep2\" cx=\"{x}\" cy=\"{y}\" r=\"5\"/>");
            } else {
                let _ = write!(s, "<circle class=\"pronunciation-graph-dot\" cx=\"{x}\" cy=\"{y}\" r=\"15\"/>");
            }
        }
        let _ = write!(
            s,
            "<path class=\"pronunciation-graph-triangle\" d=\"M0 13 L15 -13 L-15 -13 Z\" transform=\"translate({},{})\"/>",
            particle.0, particle.1
        );
    }
    s.push_str("</svg>");
    s
}

/// The forms `forms` asks for of `pitch`, in Yomitan's order
pub fn html(reading: &str, pitch: &Pitch, forms: PitchForms) -> String {
    let mut out = String::new();
    if forms.text {
        out.push_str(&text(reading, pitch));
    }
    if forms.position {
        out.push_str(&position(pitch));
    }
    if forms.graph {
        out.push_str(&graph(reading, pitch));
    }
    out
}

/// Yomitan's pronunciation styles (anki-template-renderer's), for the results page
pub const CSS: &str = ".pronunciation-downstep-notation, .pronunciation-text, .pronunciation-character { display: inline; }
.pronunciation-mora { display: inline-block; position: relative; }
.pronunciation-mora-line { border-color: currentColor; }
.pronunciation-mora[data-pitch=high] > .pronunciation-mora-line { display: block; user-select: none; pointer-events: none;
    position: absolute; top: 0.1em; left: 0; right: 0; height: 0; border-top-width: 0.1em; border-top-style: solid; }
.pronunciation-mora[data-pitch=high][data-pitch-next=low] > .pronunciation-mora-line { right: -0.1em; height: 0.4em;
    border-right-width: 0.1em; border-right-style: solid; }
.pronunciation-mora[data-pitch=high][data-pitch-next=low] { padding-right: 0.1em; margin-right: 0.1em; }
.pronunciation-devoice-indicator { display: block; position: absolute; left: 50%; top: 50%; width: 1.125em; height: 1.125em;
    border-radius: 50%; box-sizing: border-box; z-index: 1; transform: translate(-50%, -50%); border: 1.5px dotted #c83c28; }
.pronunciation-nasal-indicator { display: block; position: absolute; right: -0.125em; top: 0.125em; width: 0.375em; height: 0.375em;
    border-radius: 50%; box-sizing: border-box; z-index: 1; border: 1.5px solid #c83c28; }
.pronunciation-nasal-diacritic { position: absolute; width: 0; height: 0; opacity: 0; }
.pronunciation-character-group { display: inline-block; position: relative; }
.pronunciation-graph { display: inline-block; vertical-align: middle; height: 1.5em; }
.pronunciation-graph-line, .pronunciation-graph-line-tail { fill: none; stroke-width: 5; stroke: currentColor; }
.pronunciation-graph-line-tail { stroke-dasharray: 5 5; }
.pronunciation-graph-dot { stroke-width: 5; fill: currentColor; stroke: currentColor; }
.pronunciation-graph-dot-downstep1 { fill: none; stroke-width: 5; stroke: currentColor; }
.pronunciation-graph-dot-downstep2 { fill: currentColor; }
.pronunciation-graph-triangle { fill: none; stroke-width: 5; stroke: currentColor; }";

fn level(high: bool) -> &'static str {
    if high { "high" } else { "low" }
}

/// `c` without its dakuten or handakuten (が → か), as Yomitan shows a nasal mora
fn without_dakuten(c: char) -> char {
    let parts: Vec<char> = c.to_string().nfd().collect();
    if parts.len() == 2 && matches!(parts[1], '\u{3099}' | '\u{309A}') { parts[0] } else { c }
}

/// Kana split into morae: small ゃゅょ etc. belong to the kana before them.
pub fn morae(reading: &str) -> Vec<String> {
    const SMALL: &str = "ゃゅょぁぃぅぇぉゎャュョァィゥェォヮ";
    let mut out: Vec<String> = Vec::new();
    for c in reading.chars() {
        match out.last_mut() {
            Some(last) if SMALL.contains(c) => last.push(c),
            _ => out.push(c.to_string()),
        }
    }
    out
}

#[cfg(test)]
#[path = "pronunciations_tests.rs"]
mod tests;
