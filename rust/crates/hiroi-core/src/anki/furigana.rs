//! Port of the Kotlin core's `anki/Furigana.kt`.
//!
//! Readings for the kanji parts of a word, like Yomitan's distributeFurigana. Kotlin's
//! `object Html` (in the same file) is the submodule [html]. Positions are char indices.

use regex::Regex;

use crate::japanese::japanese;
use crate::ruby::Ruby;

/// A run of text with its reading; `reading` is None for kana (no ruby needed).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Segment {
    pub text: String,
    pub reading: Option<String>,
}

impl Segment {
    pub fn new(text: impl Into<String>, reading: Option<&str>) -> Self {
        Segment { text: text.into(), reading: reading.map(str::to_string) }
    }

    /// A segment of kana, without a reading
    pub fn kana(text: impl Into<String>) -> Self {
        Segment { text: text.into(), reading: None }
    }

    /// A segment read `reading`
    pub fn read(text: impl Into<String>, reading: impl Into<String>) -> Self {
        Segment { text: text.into(), reading: Some(reading.into()) }
    }
}

/// 食べる + たべる -> 食(た) べる; falls back to one ruby over the whole word.
pub fn distribute(expression: &str, reading: &str) -> Vec<Segment> {
    if reading.is_empty() || reading == expression {
        return vec![Segment::kana(expression)];
    }
    let runs = runs(expression);
    if runs.iter().all(|r| r.1) {
        return vec![Segment::kana(expression)]; // kana only (e.g. katakana word)
    }
    let pattern: String = runs
        .iter()
        .map(|(text, kana)| if *kana { regex::escape(&japanese::to_hiragana(text)) } else { "(.+?)".to_string() })
        .collect();
    let Ok(regex) = Regex::new(&format!("^{pattern}$")) else {
        return vec![Segment::read(expression, reading)];
    };
    let hiragana = japanese::to_hiragana(reading);
    let Some(captures) = regex.captures(&hiragana) else {
        return vec![Segment::read(expression, reading)];
    };
    let mut group = 1;
    runs.into_iter()
        .map(|(text, kana)| {
            if kana {
                Segment::kana(text)
            } else {
                let value = captures.get(group).map_or("", |m| m.as_str()).to_string();
                group += 1;
                Segment::read(text, value)
            }
        })
        .collect()
}

/// Furigana for `source`, an inflected form of `expression` (食べた of 食べる): the part shared
/// with the dictionary form keeps its readings, the inflected tail is kana anyway.
pub fn for_source(source: &str, expression: &str, reading: &str) -> Vec<Segment> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut position = 0;
    for segment in distribute(expression, reading) {
        let text: Vec<char> = segment.text.chars().collect();
        if !chars[position.min(chars.len())..].starts_with(&text) {
            break;
        }
        position += text.len();
        out.push(segment);
    }
    if position < chars.len() {
        out.push(Segment::kana(chars[position..].iter().collect::<String>()));
    }
    out
}

/// The parts of a looked-up word [for_text] needs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TermGroupLike {
    pub source: String,
    pub expression: String,
    pub reading: String,
}

impl TermGroupLike {
    pub fn new(source: impl Into<String>, expression: impl Into<String>, reading: impl Into<String>) -> Self {
        TermGroupLike { source: source.into(), expression: expression.into(), reading: reading.into() }
    }
}

/// Running text (a sentence) split into words with readings, as Yomitan's scanning parser
/// splits it, for sentence furigana and the search page: `look_up` gives the dictionary word at a
/// position (a char index), as the overlay finds it. Words are looked up at every character, kana
/// too, so a word with a kana prefix is one word (ご飯, not ご + 飯 read めし). Text no word starts
/// in is one segment until the next word; a word of one character only counts if it's Japanese.
pub fn for_text(text: &str, look_up: impl Fn(&str, usize) -> Option<TermGroupLike>) -> Vec<Vec<Segment>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Vec<Segment>> = Vec::new();
    let mut unmatched = String::new();
    let flush = |out: &mut Vec<Vec<Segment>>, unmatched: &mut String| {
        if unmatched.is_empty() {
            return;
        }
        out.push(vec![Segment::kana(std::mem::take(unmatched))]);
    };
    let mut i = 0;
    while i < chars.len() {
        let term = look_up(text, i);
        let length = term.as_ref().map_or(0, |t| t.source.chars().count());
        match term {
            Some(term) if length > 0 && i + length <= chars.len() && (length > 1 || japanese::is_japanese(chars[i])) => {
                flush(&mut out, &mut unmatched);
                let source: String = chars[i..i + length].iter().collect();
                out.push(for_source(&source, &term.expression, &term.reading));
                i += length;
            }
            _ => {
                unmatched.push(chars[i]);
                i += 1;
            }
        }
    }
    flush(&mut out, &mut unmatched);
    out
}

/// `words` of `text` (as [for_text] splits it) with the furigana a web page wrote over the text
/// (`rubies`, over `text`) in place of the readings found: characters a ruby is over are read
/// as it says (one segment, as the page wrote it, so 出会 read でく stays so), a word's
/// segments no ruby is over keep their readings, and what's left of a segment a ruby cuts into
/// goes without one. Words a ruby runs across are one word. `words` as they are if they aren't
/// `text`'s.
pub fn with_rubies(text: &str, words: &[Vec<Segment>], rubies: &[Ruby]) -> Vec<Vec<Segment>> {
    let chars: Vec<char> = text.chars().collect();
    let mut over: Vec<&Ruby> = rubies
        .iter()
        .filter(|r| r.start < r.end && r.end <= chars.len() && !r.reading.trim().is_empty())
        .collect();
    over.sort_by_key(|r| r.start);
    let joined: String = words.iter().flat_map(|w| w.iter().map(|s| s.text.as_str())).collect();
    if over.is_empty() || joined != text {
        return words.to_vec();
    }
    let len = |s: &Segment| s.text.chars().count();
    let mut starts = vec![0usize];
    for word in words {
        starts.push(starts.last().unwrap() + word.iter().map(len).sum::<usize>());
    }
    // The words a ruby runs across, together
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, &start) in starts.iter().enumerate().take(words.len()) {
        if !groups.is_empty() && over.iter().any(|r| r.start < start && r.end > start) {
            groups.last_mut().unwrap().push(i);
        } else {
            groups.push(vec![i]);
        }
    }
    let substring = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    groups
        .into_iter()
        .map(|group| {
            let from = starts[group[0]];
            let to = starts[group[group.len() - 1] + 1];
            let rubies_here: Vec<&Ruby> = over.iter().copied().filter(|r| r.start < to && r.end > from).collect();
            if rubies_here.is_empty() {
                return group.iter().flat_map(|&i| words[i].iter().cloned()).collect();
            }
            // Each segment with where it starts and ends in the text
            let mut segments: Vec<(usize, usize, &Segment)> = Vec::new();
            for &i in &group {
                let mut at = starts[i];
                for segment in &words[i] {
                    let end = at + len(segment);
                    segments.push((at, end, segment));
                    at = end;
                }
            }
            let mut out: Vec<Segment> = Vec::new();
            let add = |out: &mut Vec<Segment>, segment: Segment| {
                if let Some(last) = out.last_mut()
                    && last.reading.is_none()
                    && segment.reading.is_none()
                {
                    last.text.push_str(&segment.text);
                } else {
                    out.push(segment);
                }
            };
            let mut i = from;
            while i < to {
                if let Some(ruby) = rubies_here.iter().find(|r| r.start == i) {
                    add(&mut out, Segment::read(substring(ruby.start, ruby.end), ruby.reading.clone()));
                    i = ruby.end;
                    continue;
                }
                let next = rubies_here.iter().filter(|r| r.start > i).map(|r| r.start).min().unwrap_or(to);
                let &(start, end, segment) = segments.iter().find(|s| i >= s.0 && i < s.1).unwrap();
                let until = end.min(next);
                add(
                    &mut out,
                    if start == i && end == until { segment.clone() } else { Segment::kana(substring(i, until)) },
                );
                i = until;
            }
            out
        })
        .collect()
}

/// <ruby>食<rt>た</rt></ruby>べる
pub fn html(segments: &[Segment]) -> String {
    segments
        .iter()
        .map(|s| match &s.reading {
            None => html::escape(&s.text),
            Some(reading) => format!("<ruby>{}<rt>{}</rt></ruby>", html::escape(&s.text), html::escape(reading)),
        })
        .collect()
}

/// Anki's furigana syntax: 食[た]べる, a space before each reading group but the first
pub fn plain(segments: &[Segment]) -> String {
    let mut out = String::new();
    for segment in segments {
        match &segment.reading {
            None => out.push_str(&segment.text),
            Some(reading) => {
                out.push(' ');
                out.push_str(&segment.text);
                out.push('[');
                out.push_str(reading);
                out.push(']');
            }
        }
    }
    out.trim_start().to_string()
}

pub fn kana(segments: &[Segment]) -> String {
    segments.iter().map(|s| s.reading.as_deref().unwrap_or(&s.text)).collect()
}

fn is_kana(c: char) -> bool {
    matches!(c, '぀'..='ヿ') && c != '・'
}

fn runs(text: &str) -> Vec<(String, bool)> {
    let mut runs: Vec<(String, bool)> = Vec::new();
    for c in text.chars() {
        let kana = is_kana(c);
        match runs.last_mut() {
            Some(last) if last.1 == kana => last.0.push(c),
            _ => runs.push((c.to_string(), kana)),
        }
    }
    runs
}

/// Kotlin's `object Html`.
pub mod html {
    use std::sync::LazyLock;

    use regex::Regex;

    pub fn escape(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(c),
            }
        }
        out
    }

    static BR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").unwrap());
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());

    /// Text from HTML: without its tags (a line break a space), the entities [escape] makes and Anki's &nbsp; decoded
    pub fn text(html: &str) -> String {
        let s = BR.replace_all(html, " ");
        let s = TAG.replace_all(&s, "");
        s.replace("&nbsp;", " ")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }
}

#[cfg(test)]
#[path = "furigana_tests.rs"]
mod tests;
