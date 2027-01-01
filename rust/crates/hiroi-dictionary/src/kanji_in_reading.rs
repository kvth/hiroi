//! Which part of a word's reading is a kanji's: べん of べんきょう for 勉 in 勉強. From the readings
//! the kanji dictionaries have for the word's kanji, as its reading doesn't say.

use crate::dictionary::yomitan::KanjiEntry;
use crate::japanese::japanese;
use crate::kanji_cards::{self, USAGE};

/// The share of the words a reading found in words needs: the rarer ones are often only a word
/// taken apart wrongly (した of 日, from 明日)
const MIN_SHARE: f64 = 5.0;

/// How the digits are read in words (２人, ３日), from 0
const DIGITS: [&str; 10] = ["れい ぜろ", "いち いっ ひと", "に ふた ふつ", "さん みっ", "よん よ し よっ", "ご いつ", "ろく ろっ むい", "なな しち なの", "はち はっ よう", "きゅう く ここの"];

/// A reading changed by the kana beside it (がく as がっ), and one no dictionary has
const CHANGED: u32 = 1;
const UNKNOWN: u32 = 100;

/// The readings of `kanji` in words, in hiragana: the on and kun ones, those with okurigana
/// without them and as a noun has them (ひ.く: ひ, ひく, ひき); where no dictionary has any, those
/// found in words.
pub fn readings(kanji: &[KanjiEntry]) -> Vec<String> {
    let all: Vec<_> = kanji.iter().flat_map(|k| kanji_cards::info(k).readings).collect();
    let mut out: Vec<String> = Vec::new();
    for reading in all.iter().filter(|r| r.kind != USAGE) {
        let text = japanese::to_hiragana(reading.text.trim_matches(['-', '－', '～']));
        let Some((stem, okurigana)) = text.split_once('.') else {
            out.push(text);
            continue;
        };
        let whole = format!("{stem}{okurigana}");
        if let Some(last) = okurigana.chars().last() {
            let start = &whole[..whole.len() - last.len_utf8()];
            if last == 'る' {
                out.push(start.to_string());
            }
            if let Some(i) = "うくぐすつぬぶむる".chars().position(|c| c == last) {
                out.extend("いきぎしちにびみり".chars().nth(i).map(|c| format!("{start}{c}")));
            }
        }
        out.extend([stem.to_string(), whole]);
    }
    if out.is_empty() {
        out.extend(all.iter().filter(|r| r.share.is_some_and(|s| s >= MIN_SHARE)).map(|r| japanese::to_hiragana(&r.text)));
    }
    out.retain(|r| !r.is_empty());
    out.sort();
    out.dedup();
    out
}

/// Where in `reading`, the reading of `word`, `kanji` is read, as char indices from and to, one
/// for each time it's in the word (and for a 々 after it). None where it can't be told: in a word
/// read as a whole (今日, きょう), or where its dictionaries' readings fit in two ways.
/// `readings_of` gives a kanji's [readings].
pub fn find(word: &str, reading: &str, kanji: char, readings_of: impl Fn(char) -> Vec<String>) -> Vec<(usize, usize)> {
    let read: Vec<char> = japanese::to_hiragana(reading).chars().collect();
    let mut parts: Vec<Part> = Vec::new();
    for c in word.chars() {
        let part = match c {
            '々' if !parts.is_empty() => parts[parts.len() - 1].clone(),
            'ヶ' | 'ヵ' | 'ケ' if !parts.is_empty() && !reading.contains(c) => Part::new(c, vec!["か".into(), "が".into(), "こ".into(), "け".into()]),
            _ if japanese::is_kana_only(&c.to_string()) => Part { kana: japanese::to_hiragana(&c.to_string()).chars().next(), ..Part::new(c, Vec::new()) },
            _ => match c.to_digit(10).or_else(|| "０１２３４５６７８９".chars().position(|d| d == c).map(|d| d as u32)) {
                Some(digit) => Part::new(c, DIGITS[digit as usize].split(' ').map(str::to_string).collect()),
                None => Part::new(c, readings_of(c)),
            },
        };
        parts.push(part);
    }
    if read.is_empty() || !parts.iter().any(|p| p.character == kanji) {
        return Vec::new();
    }
    // With a reading no dictionary has only if need be (時計, とけい), and then not beside one of a
    // single kana, which may fit by chance (あ of 明 in 明日, あした)
    [false, true].into_iter().find_map(|unknown| fit(&parts, &read, kanji, unknown)).unwrap_or_default()
}

/// A character of a word: kana, or what has readings
#[derive(Clone)]
struct Part {
    character: char,
    kana: Option<char>,
    readings: Vec<Vec<char>>,
}

impl Part {
    fn new(character: char, readings: Vec<String>) -> Part {
        Part { character, kana: None, readings: readings.iter().map(|r| r.chars().collect()).collect() }
    }

    /// What it costs to read it as `read[from..to]`; None if it can't be
    fn cost(&self, read: &[char], from: usize, to: usize, first: bool, unknown: bool) -> Option<u32> {
        let part = &read[from..to];
        if let Some(kana) = self.kana {
            return (part == [kana]).then_some(0);
        }
        let before = if first { None } else { Some(read[from.checked_sub(1)?]) };
        let known = self.readings.iter().filter_map(|r| fits(r, part, before, read.get(to).copied())).min();
        match known {
            Some(cost) if !unknown || part.len() > 1 => Some(cost),
            _ => unknown.then_some(UNKNOWN),
        }
    }
}

/// What it costs to read a kanji read `reading` as `part`, between the kana `before` and `after`:
/// the first kana voiced (ひと: びと), は after っ or ん as ぱ, a vowel after ん as な (おう: のう),
/// the last one a っ (がく: がっ)
fn fits(reading: &[char], part: &[char], before: Option<char>, after: Option<char>) -> Option<u32> {
    if reading.len() != part.len() {
        return None;
    }
    let last = reading.len() - 1;
    let mut cost = 0;
    for (i, (&r, &p)) in reading.iter().zip(part).enumerate() {
        if r == p {
            continue;
        }
        let first = i == 0
            && before.is_some_and(|b| {
                voiced(r, '\u{3099}') == Some(p)
                    || (matches!(b, 'っ' | 'ん') && voiced(r, '\u{309A}') == Some(p))
                    || (b == 'ん' && "あいうえお".chars().zip("なにぬねの".chars()).any(|pair| pair == (r, p)))
            });
        let end = i == last && i > 0 && p == 'っ' && matches!(r, 'つ' | 'く' | 'ち' | 'き') && after.is_some();
        if !first && !end {
            return None;
        }
        cost = CHANGED;
    }
    Some(cost)
}

/// `c` with `mark`, a dakuten or handakuten, if it takes one
fn voiced(c: char, mark: char) -> Option<char> {
    unicode_normalization::char::compose(c, mark)
}

/// Where `kanji` is read if `parts` are read as all of `read`, at the least cost; None if they
/// can't be, or if it may be in two places at that cost
fn fit(parts: &[Part], read: &[char], kanji: char, unknown: bool) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (parts.len(), read.len());
    let edge = |i: usize, from: usize, to: usize| parts[i].cost(read, from, to, i == 0, unknown);
    // The least cost of the first i parts as the first j kana, and of the others as the others
    let mut start = vec![vec![None::<u32>; m + 1]; n + 1];
    let mut end = start.clone();
    start[0][0] = Some(0);
    end[n][m] = Some(0);
    let less = |at: &mut Option<u32>, cost: u32| *at = Some(at.map_or(cost, |c| c.min(cost)));
    for i in 0..n {
        for from in 0..m {
            let Some(so_far) = start[i][from] else { continue };
            for (to, at) in start[i + 1].iter_mut().enumerate().skip(from + 1) {
                if let Some(cost) = edge(i, from, to) {
                    less(at, so_far + cost);
                }
            }
        }
    }
    // Two unknown readings would only be a guess (風邪, かぜ)
    let best = start[n][m].filter(|&cost| cost < 2 * UNKNOWN)?;
    for i in (0..n).rev() {
        for from in 0..m {
            for to in from + 1..=m {
                if let (Some(rest), Some(cost)) = (end[i + 1][to], edge(i, from, to)) {
                    less(&mut end[i][from], rest + cost);
                }
            }
        }
    }
    let mut found = Vec::new();
    for i in (0..n).filter(|&i| parts[i].character == kanji) {
        let mut places = (0..m).flat_map(|from| (from + 1..=m).map(move |to| (from, to))).filter(|&(from, to)| {
            matches!((start[i][from], edge(i, from, to), end[i + 1][to]), (Some(a), Some(b), Some(c)) if a + b + c == best)
        });
        found.push(places.next()?);
        if places.next().is_some() {
            return None;
        }
    }
    Some(found)
}

#[cfg(test)]
#[path = "kanji_in_reading_tests.rs"]
mod tests;
