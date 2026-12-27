//! What crosses to Kotlin about lookups and dictionaries, as JSON: positions in text are UTF-16
//! units there (Kotlin's `String` indices) and chars here, converted both ways (crate::text_index).
//! Kotlin's side is app/.../LookupOutcome.kt.

use std::collections::HashSet;

use hiroi_core::anki::furigana::Segment;
use hiroi_core::dictionary::dictionary_info::DictionaryInfo;
use hiroi_core::lookup_session::Found;
use hiroi_core::page_markup::{PageLink, PageMarkup};
use hiroi_core::result_brief::ResultBrief;
use hiroi_core::results_html::WordRule;
use hiroi_core::ruby::Ruby;
use hiroi_core::text_index::Utf16Indices;
use serde_json::{Value, json};

/// Results found, for Kotlin's `LookupOutcome.Found`: `handle` (what Kotlin hands back to show
/// them), where the word is in the text (`start`, `end`), the first result's word (`term`), the
/// kanji with a card (`cardKanji`), its mark's rule (`rule`) and the word in short (`brief`)
pub(crate) fn found_json(handle: i64, found: &Found, brief: Option<&ResultBrief>) -> Value {
    let at = Utf16Indices::new(&found.text);
    let range = at.range_to_utf16(found.result.start..found.result.end);
    let term = found
        .result
        .terms
        .first()
        .map(|t| json!({ "expression": t.expression, "reading": t.reading, "source": t.source, "inflections": t.inflections }));
    json!({
        "type": "found",
        "handle": handle,
        "start": range.start,
        "end": range.end,
        "term": term,
        "cardKanji": found.card_kanji,
        "rule": found.rule.as_ref().map(rule_json),
        "brief": brief.map(brief_json),
    })
}

pub(crate) fn message_json(text: &str) -> Value {
    json!({ "type": "message", "text": text })
}

fn rule_json(rule: &WordRule) -> Value {
    json!({ "color": rule.color, "shortName": rule.short_name() })
}

/// Kotlin's `ResultBrief(headword, reading, meanings, rank, kanaRank)`, a meaning `[text, language]`
fn brief_json(brief: &ResultBrief) -> Value {
    let meanings: Vec<Value> = brief.meanings.iter().map(|m| json!([m.text, m.language])).collect();
    json!({ "headword": brief.headword, "reading": brief.reading, "meanings": meanings, "rank": brief.rank, "kanaRank": brief.kana_rank })
}

/// The occurrence-based frequency lists of `dictionaries`, which aren't ranks (ResultBrief's)
pub(crate) fn occurrence_based(dictionaries: &[DictionaryInfo]) -> HashSet<String> {
    dictionaries
        .iter()
        .filter(|d| d.frequency_mode.as_deref() == Some("occurrence-based"))
        .map(|d| d.title.clone())
        .collect()
}

/// What Kotlin's `TextBlock.pageMarkup()` says, `{rubies: [[start, end, reading]], links: [[start,
/// end, url]], anchor}` in UTF-16 units of `text`, in chars
pub(crate) fn page_markup(text: &str, v: &Value) -> PageMarkup {
    let at = Utf16Indices::new(text);
    let range = |item: &Value| -> Option<(usize, usize, String)> {
        let start = item.get(0)?.as_u64()? as usize;
        let end = item.get(1)?.as_u64()? as usize;
        let r = at.range_to_char(start..end);
        Some((r.start, r.end, item.get(2)?.as_str()?.to_string()))
    };
    let items = |key: &str| {
        v.get(key)
            .and_then(Value::as_array)
            .map(|all| all.iter().filter_map(range).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    PageMarkup {
        rubies: items("rubies")
            .into_iter()
            .map(|(start, end, reading)| Ruby { start, end, reading })
            .collect(),
        links: items("links")
            .into_iter()
            .map(|(start, end, url)| PageLink { start, end, url })
            .collect(),
        anchor: v.get("anchor").and_then(Value::as_str).map(str::to_string),
    }
}

/// Text in words with their readings (Kotlin's `Furigana.Segment`s): `[[[text, reading]…]…]`
pub(crate) fn segments_json(lines: &[Vec<Segment>]) -> Value {
    Value::Array(
        lines
            .iter()
            .map(|line| Value::Array(line.iter().map(|s| json!([s.text, s.reading])).collect()))
            .collect(),
    )
}

/// Kotlin's `DictionaryInfo`, by its fields' names
pub(crate) fn dictionary_info_json(info: &DictionaryInfo) -> Value {
    json!({
        "id": info.id,
        "title": info.title,
        "revision": info.revision,
        "terms": info.terms,
        "meta": info.meta,
        "kanji": info.kanji,
        "frequencies": info.frequencies,
        "frequencyMode": info.frequency_mode,
        "enabled": info.enabled,
        "images": info.images,
        "forms": info.forms,
    })
}

/// A JSON array of strings, or null, as a set (a lookup's scope)
pub(crate) fn string_set(v: &Value) -> Option<HashSet<String>> {
    v.as_array()
        .map(|items| items.iter().filter_map(|it| it.as_str().map(str::to_string)).collect())
}

#[cfg(test)]
#[path = "outcome_tests.rs"]
mod tests;
