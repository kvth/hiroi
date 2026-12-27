//! Port of the Kotlin core's `dictionary/HeadwordMark.kt`.
//!
//! Text is handled as chars (code points) where the Kotlin indexes UTF-16 units: the same for
//! the BMP text dictionaries write.

use std::collections::HashSet;

use indexmap::IndexSet;
use serde_json::{Value as Json, json};

use crate::dictionary::translator::TermGroup;
use crate::dictionary::yomitan;
use crate::japanese::{deinflector, japanese};
use crate::org_json;

/// How a dictionary writes its own word in its definitions, to keep them short: 和独大辞典 has
/// ～義務 under 記帳 (記帳義務), 大辞泉 「―義務」 under 納税. Yomitan's index.json doesn't say, so
/// it's [detected](HeadwordMark::detect) from the title, and can be set by hand (`DictionarySettings.set_headword_mark`).
/// The results and cards show the word there, in bold ([HeadwordMark::fill]), so that it reads as written and
/// a lookup from it in the results finds the whole word (記帳義務, not 義務).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeadwordMark {
    None,
    /// ～ (or 〜) is the whole word, anywhere: 和独大辞典's ～義務 and 温かい's ～もの, 新和英's 〜する
    Word,
    /// ― in examples (in 「」) is the word, or the part of it before the kana written after it:
    /// 漢検漢字辞典's 「―い」 under 高い and 「―ていく」 under 食べる, 大辞泉's 「―・べてみる」
    /// (the ・ says where the kana start).
    Stem,
}

const WORD_TITLES: [&str; 2] = ["和独大辞典", "新和英"];
const STEM_TITLES: [&str; 2] = ["大辞泉", "漢検漢字辞典"];

/// Kana a word that conjugates can end in: 高い, 歩く, 食べる, and older Japanese's けがらふ
const ENDINGS: &str = "いうくぐすずつぬふぶむる";

/// How many characters before a mark a word with it can start at: 複式～
const BEFORE: usize = 3;

/// How many characters after a mark a word with it is looked for in
const AFTER: usize = 10;

/// Prefixes written in kana that go before a word: お～, ご～
const PREFIXES: &str = "おご";

/// Numerals on both sides of a ～ make it a range (二～三, 一五六二～一六一一)
const NUMERALS: &str = "0123456789０１２３４５６７８９〇一二三四五六七八九十百千万";

/// Which of some forms are a dictionary's words (`DictionaryStore::existing_forms`)
pub type Existing<'a> = &'a dyn Fn(&[&str]) -> HashSet<String>;

impl HeadwordMark {
    pub const ENTRIES: [HeadwordMark; 3] = [HeadwordMark::None, HeadwordMark::Word, HeadwordMark::Stem];

    pub fn id(self) -> &'static str {
        match self {
            HeadwordMark::None => "none",
            HeadwordMark::Word => "word",
            HeadwordMark::Stem => "stem",
        }
    }

    fn marks(self) -> &'static str {
        match self {
            HeadwordMark::None => "",
            HeadwordMark::Word => "～〜",
            HeadwordMark::Stem => "―",
        }
    }

    pub fn of(id: Option<&str>) -> Option<HeadwordMark> {
        let id = id?;
        Self::ENTRIES.into_iter().find(|m| m.id() == id)
    }

    /// How a dictionary titled `title` writes its word: those known by their title, else [HeadwordMark::None] (実用日本語表現辞典's ～ is any word)
    pub fn detect(title: &str) -> HeadwordMark {
        if WORD_TITLES.iter().any(|t| title.contains(t)) {
            HeadwordMark::Word
        } else if STEM_TITLES.iter().any(|t| title.contains(t)) {
            HeadwordMark::Stem
        } else {
            HeadwordMark::None
        }
    }

    /// Whether a word of these word classes (Yomitan's rules, as Jitendex's v5k, adj-i)
    /// conjugates by its last kana, so that 「―いて」 under 歩く is 歩いて.
    pub fn inflects<'s>(rules: impl IntoIterator<Item = &'s str>) -> bool {
        rules.into_iter().any(|r| r == "v1" || r.starts_with("v5") || r == "vk" || r == "vz" || r == "adj-i")
    }

    /// Whether `term`'s word `expression` conjugates by its last kana, as its entries' word classes say
    pub fn inflects_term(term: &TermGroup, expression: &str) -> bool {
        Self::inflects(term.entries.iter().chain(&term.more).filter(|e| e.expression == expression).flat_map(|e| e.rules.split(' ')))
    }

    /// `glossary` (a definition's JSON array of items) with each of its marks the `word` it
    /// stands for, or the part of it before the kana that follow ([HeadwordMark::Stem]; `inflects`: the word
    /// conjugates, [HeadwordMark::inflects]), in a bold span. An item of plain text that has one
    /// becomes structured content, its line breaks <br>. The glossary itself if it has none.
    ///
    /// With `existing`, where the word there and the Japanese written around it are a word of its
    /// own (和独大辞典's ～義務 under 記帳: 記帳義務, 複式～ 複式記帳), that is a link to it, as a
    /// dictionary's links to other words are, so the results show which have an entry. `existing`
    /// says which of some forms are a dictionary's words (`DictionaryStore::existing_forms`).
    pub fn fill(self, glossary: &str, word: &str, inflects: bool, existing: Option<Existing>) -> String {
        if self == HeadwordMark::None || word.is_empty() {
            return glossary.to_string();
        }
        let lower = glossary.to_lowercase();
        if !self.marks().chars().any(|m| glossary.contains(m) || lower.contains(&format!("\\u{:04x}", m as u32))) {
            return glossary.to_string();
        }
        let Ok(Json::Array(items)) = serde_json::from_str::<Json>(glossary) else { return glossary.to_string() };
        let mut filler = Filler {
            mark: self,
            word: word.chars().collect(),
            word_text: word,
            inflects,
            existing,
            filled: false,
            quotes: 0,
            brackets: 0,
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            filler.next();
            let text = match &item {
                Json::String(s) => Some(s.clone()),
                Json::Object(o) if org_json::text(o.get("type")) == "text" => Some(org_json::text(o.get("text"))),
                _ => None,
            };
            let new = if let Some(text) = text {
                filler.text(&text, true).map(|content| json!({"type": "structured-content", "content": content}))
            } else {
                match &item {
                    Json::Object(o) if org_json::text(o.get("type")) == "structured-content" => filler.node(o.get("content")).map(|content| {
                        let mut copy = o.clone();
                        copy.insert("content".to_string(), content);
                        Json::Object(copy)
                    }),
                    _ => None,
                }
            };
            out.push(new.unwrap_or(item));
        }
        if !filler.filled {
            return glossary.to_string();
        }
        let mut text = String::new();
        yomitan::write_json(&Json::Array(out), &mut text);
        text
    }
}

/// Java's `URLEncoder.encode(text, "UTF-8")` with "+" as "%20"
fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'*' | b'_') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn bold(shown: &str) -> Json {
    json!({"tag": "span", "style": {"fontWeight": "bold"}, "content": shown})
}

/// Fills a glossary's text in the order it reads, knowing whether it's in 「」 or 〔〕 so far
struct Filler<'a> {
    mark: HeadwordMark,
    word: Vec<char>,
    word_text: &'a str,
    inflects: bool,
    existing: Option<Existing<'a>>,
    filled: bool,
    quotes: usize,
    brackets: usize,
}

impl Filler<'_> {
    /// Starts a glossary item: what one leaves open doesn't go on into the next
    fn next(&mut self) {
        self.quotes = 0;
        self.brackets = 0;
    }

    fn is_mark(&self, c: char) -> bool {
        self.mark.marks().contains(c)
    }

    /// `node` (structured content) with its marks filled; None if it has none
    fn node(&mut self, node: Option<&Json>) -> Option<Json> {
        match node? {
            Json::String(s) => self.text(s, false),
            Json::Array(children) => {
                let changed: Vec<Option<Json>> = children.iter().map(|c| self.node(Some(c))).collect();
                if changed.iter().all(Option::is_none) {
                    return None;
                }
                let mut out = Vec::new();
                for (child, new) in children.iter().zip(changed) {
                    // A string that became several nodes goes in as they are, not as a list in the list
                    match (child, new) {
                        (Json::String(_), Some(Json::Array(nodes))) => out.extend(nodes),
                        (_, Some(new)) => out.push(new),
                        (child, None) => out.push(child.clone()),
                    }
                }
                Some(Json::Array(out))
            }
            Json::Object(o) => self.node(o.get("content")).map(|content| {
                let mut copy = o.clone();
                copy.insert("content".to_string(), content);
                Json::Object(copy)
            }),
            _ => None,
        }
    }

    /// `text`'s nodes, the marks in it replaced by bold spans, and with `lines` its line breaks
    /// <br> (it was plain text); None if it has no mark to fill.
    fn text(&mut self, text: &str, lines: bool) -> Option<Json> {
        let text: Vec<char> = text.chars().collect();
        let mut out: Vec<Json> = Vec::new();
        let mut plain: Vec<char> = Vec::new();
        let flush = |plain: &mut Vec<char>, out: &mut Vec<Json>| {
            if plain.is_empty() {
                return;
            }
            let s: String = plain.iter().collect();
            if lines {
                for (k, line) in s.split('\n').enumerate() {
                    if k > 0 {
                        out.push(json!({"tag": "br"}));
                    }
                    if !line.is_empty() {
                        out.push(Json::String(line.to_string()));
                    }
                }
            } else {
                out.push(Json::String(s));
            }
            plain.clear();
        };
        let mut any = false;
        let mut i = 0;
        // Where the text in plain starts
        let mut from = 0;
        while i < text.len() {
            let c = text[i];
            match c {
                '「' | '『' => self.quotes += 1,
                '」' | '』' => self.quotes = self.quotes.saturating_sub(1),
                '〔' => self.brackets += 1,
                '〕' => self.brackets = self.brackets.saturating_sub(1),
                _ => {}
            }
            let replaced = if self.is_mark(c) { self.replacement(&text, i) } else { None };
            let Some((shown, length)) = replaced else {
                plain.push(c);
                i += 1;
                continue;
            };
            let found = match self.existing {
                Some(existing) => self.compound(existing, &text, from, i, &shown, i + length),
                None => None,
            };
            match found {
                None => {
                    flush(&mut plain, &mut out);
                    out.push(bold(&shown));
                    i += length;
                }
                Some((before, after)) => {
                    // The word's characters before the mark come out of plain, into the link
                    let before_len = before.chars().count();
                    plain.truncate(plain.len() - before_len);
                    flush(&mut plain, &mut out);
                    let mut content = Vec::new();
                    if !before.is_empty() {
                        content.push(Json::String(before.clone()));
                    }
                    content.push(bold(&shown));
                    if !after.is_empty() {
                        content.push(Json::String(after.clone()));
                    }
                    let query = url_encode(&format!("{before}{shown}{after}"));
                    out.push(json!({"tag": "a", "href": format!("?query={query}&wildcards=off"), "content": content}));
                    i += length + after.chars().count();
                }
            }
            any = true;
            from = i;
        }
        if !any {
            return None;
        }
        flush(&mut plain, &mut out);
        self.filled = true;
        Some(Json::Array(out))
    }

    /// The Japanese around the mark at `at` in `text` (from `from` on, up to `end`), `shown`
    /// in its place, that is a word with an entry of its own, as `existing` says: what of it
    /// comes before the mark and after it; None if there's no such word, or only the word
    /// itself (歩いて under 歩く). The one that starts farthest back, the longest from there.
    /// Kana before the mark aren't part of it (の～, を～), but for a prefix (お～).
    fn compound(&self, existing: Existing, text: &[char], from: usize, at: usize, shown: &str, end: usize) -> Option<(String, String)> {
        let mut start = at;
        while start > from && at - start < BEFORE && (prefixes(text[start - 1]) || start == at && PREFIXES.contains(text[start - 1])) {
            start -= 1;
        }
        let mut stop = end;
        while stop < text.len() && stop - end < AFTER && japanese::is_japanese(text[stop]) && !self.is_mark(text[stop]) {
            stop += 1;
        }
        let before = &text[start..at];
        let mut filled: Vec<char> = before.to_vec();
        filled.extend(shown.chars());
        filled.extend(&text[end..stop]);
        let marked = before.len() + shown.chars().count();
        for s in 0..=before.len() {
            // From the mark on, it has to take more than the word; from before it, all of it
            let lowest = marked + usize::from(s == before.len());
            if lowest > filled.len() {
                continue;
            }
            let sources: Vec<String> = (lowest..=filled.len()).rev().map(|e| filled[s..e].iter().collect()).collect();
            // Text that can be the word conjugated is that (食べてみる 食べて, 歩き), not another word
            let forms: Vec<Vec<String>> = sources
                .iter()
                .map(|source| {
                    let forms: Vec<String> = deinflector::deinflect(source).into_iter().map(|d| d.text).collect();
                    if forms.iter().any(|f| f == self.word_text) { Vec::new() } else { forms }
                })
                .collect();
            let asked: IndexSet<&str> = forms.iter().flatten().map(String::as_str).collect();
            let asked: Vec<&str> = asked.into_iter().collect();
            let found = existing(&asked);
            let Some(k) = (0..sources.len()).find(|&k| forms[k].iter().any(|f| found.contains(f))) else { continue };
            let length = sources[k].chars().count();
            return Some((before[s..].iter().collect(), filled[marked..s + length].iter().collect()));
        }
        None
    }

    /// What the mark at `at` in `text` stands for, and how many characters it takes there (with 大辞泉's ・); None if it isn't the word
    fn replacement(&self, text: &[char], at: usize) -> Option<(String, usize)> {
        let before = at.checked_sub(1).map(|b| text[b]);
        let after = text.get(at + 1).copied();
        // ―― and ～～ are dashes, a mark in 〔〕 part of a reading (大辞泉's 〔しづ―〕), one between numbers a range
        if before.is_some_and(|c| self.is_mark(c)) || after.is_some_and(|c| self.is_mark(c)) {
            return None;
        }
        if self.brackets > 0 {
            return None;
        }
        if let (Some(b), Some(a)) = (before, after)
            && NUMERALS.contains(b)
            && NUMERALS.contains(a)
        {
            return None;
        }
        if self.mark == HeadwordMark::Word {
            // 新和英's 《pl. 〜s》 is the English word
            return if after.is_some_and(|a| a.is_ascii_alphabetic()) { None } else { Some((self.word_text.to_string(), 1)) };
        }
        // ― is a dash outside examples (大辞泉's titles: 白さと想像力―アメリカ文学の黒人像)
        if self.quotes == 0 {
            return None;
        }
        let dotted = after == Some('・');
        let start = at + if dotted { 2 } else { 1 };
        let from = start.min(text.len());
        let to = (start + self.word.len() + 1).min(text.len());
        let after_text: String = text[from..to].iter().collect();
        Some((self.stem(&after_text, dotted), start - at))
    }

    /// The part of the word ― stands for before `after`, the text after it (as long as the word): all of it (孤立 「―無援」,
    /// 静か 「―な宿」), or, for a word that conjugates, what comes before the kana written after
    /// it: 高い 「―い」, 食べる 「―・べてみる」 (its ending changed in 鄙びる 「―びた」), 歩く 「―いて」.
    fn stem(&self, after: &str, dotted: bool) -> String {
        let word = &self.word;
        let whole = || self.word_text.to_string();
        let drop_last = |k: usize| word[..word.len() - k].iter().collect::<String>();
        // 大辞泉's older Japanese is in katakana: 「―・シウ果テタ」
        let rest: Vec<char> = japanese::to_hiragana(after).chars().collect();
        let Some(&first) = rest.first() else { return whole() };
        if !matches!(first, 'ぁ'..='ゖ') {
            return whole();
        }
        let last = *word.last().expect("a word");
        // Kana after a word that doesn't end like one that conjugates are another word (かに 「―に挟まれる」)
        if !dotted && !self.inflects && !ENDINGS.contains(last) {
            return whole();
        }
        let kana = word.iter().rev().take_while(|c| matches!(c, 'ぁ'..='ゖ')).count().min(word.len() - 1);
        // The kana of its dictionary form (高い 「―い」, 亜ぐ 「―ぐ」), else with their last changed (企てる 「―てている」)
        for k in (1..=kana).rev() {
            if rest.starts_with(&word[word.len() - k..]) {
                return drop_last(k);
            }
        }
        for k in (2..=kana).rev() {
            if rest.starts_with(&word[word.len() - k..word.len() - 1]) {
                return drop_last(k);
            }
        }
        // Only its last changed: 歩く 「―いて」, 美しい 「―・く響く」
        if (dotted || self.inflects) && word.len() > 1 && ENDINGS.contains(last) {
            return drop_last(1);
        }
        whole()
    }
}

/// Whether `c` can start a word with the word before its mark: kanji or katakana (複式～, オフィス～)
fn prefixes(c: char) -> bool {
    japanese::is_kanji(c) || matches!(c, 'ァ'..='ヺ') || c == 'ー' || c == '々'
}

// Its tests are hiroi-anki's headword_mark_tests.rs: they show the marks as the structured content's HTML
