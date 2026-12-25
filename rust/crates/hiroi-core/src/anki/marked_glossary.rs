//! Port of the Kotlin core's `anki/MarkedGlossary.kt`.
//!
//! The definitions marked in the results, for {marked-glossary}: a tap on a definition's number
//! marks it, one on the number or bullet of a list item in a definition marks only that item. A
//! dictionary like Jitendex has one definition per word with all its senses (①, ②…) in it, so
//! marking ② marks that sense only.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use crate::dictionary::translator::TermGroup;
use crate::dictionary::yomitan::{TermEntry, write_json};
use crate::org_json::{coerce_int, opt_string};

/// {marked-glossary} and its kinds: Yomitan's {glossary}, {glossary-brief}… of only what's
/// marked, the marker without "marked-"; empty if nothing is.
pub const MARKERS: [&str; 5] = [
    "marked-glossary",
    "marked-glossary-brief",
    "marked-glossary-no-dictionary",
    "marked-glossary-plain",
    "marked-glossary-plain-no-dictionary",
];

/// The Yomitan marker `marker` (one of [MARKERS]) is made with
pub fn glossary_marker(marker: &str) -> String {
    format!("{{{}}}", marker.strip_prefix("marked-").unwrap_or(marker))
}

/// What's marked of a result: definition `definition` (in the results' order, the Full entry's
/// after the result's own), and in it glossary item `item` (-1: the whole definition), and in
/// that its `list_item`th list item, counting all its list items (li) in order (-1: the whole item).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mark {
    pub definition: i32,
    pub item: i32,
    pub list_item: i32,
}

impl Mark {
    pub fn new(definition: i32, item: i32, list_item: i32) -> Self {
        Mark { definition, item, list_item }
    }

    /// A whole definition
    pub fn definition(definition: i32) -> Self {
        Mark { definition, item: -1, list_item: -1 }
    }

    /// Marks as the results page sends them: [{definition, item, li}…]
    pub fn list(json: Option<&Value>) -> Vec<Mark> {
        let Some(Value::Array(a)) = json else { return Vec::new() };
        a.iter()
            .filter(|o| o.is_object())
            .map(|o| {
                let int = |key: &str| coerce_int(o.get(key), -1) as i32;
                Mark::new(int("definition"), int("item"), int("li"))
            })
            .filter(|m| m.definition >= 0)
            .collect()
    }
}

/// `term` with only its definitions that have a mark, and of those only what's marked; None
/// if nothing is. A list item kept keeps what leads to it (its lists, and what's before them in
/// those, such as Jitendex's part-of-speech tags), but not the other items of its lists, nor
/// what comes after them (Jitendex's forms).
pub fn term(term: &TermGroup, marks: &[Mark]) -> Option<TermGroup> {
    let mut definitions = term.definitions();
    definitions.extend(TermGroup { entries: term.more.clone(), more: Vec::new(), ..term.clone() }.definitions());
    let mut grouped: BTreeMap<i32, Vec<Mark>> = BTreeMap::new();
    for mark in marks {
        grouped.entry(mark.definition).or_default().push(*mark);
    }
    let mut glossaries: HashMap<(String, String, String), String> = HashMap::new();
    for (index, mine) in grouped {
        let Some(entry) = usize::try_from(index).ok().and_then(|i| definitions.get(i)).map(|d| &d.entry) else {
            continue;
        };
        if let Some(g) = glossary(&entry.glossary, &mine) {
            glossaries.entry(key(entry)).or_insert(g);
        }
    }
    if glossaries.is_empty() {
        return None;
    }
    let entries = term
        .full()
        .entries
        .into_iter()
        .filter_map(|entry| glossaries.get(&key(&entry)).map(|g| TermEntry { glossary: g.clone(), ..entry }))
        .collect();
    Some(TermGroup { entries, more: Vec::new(), ..term.clone() })
}

/// What makes entries one definition ([TermGroup::definitions])
fn key(entry: &TermEntry) -> (String, String, String) {
    (entry.dictionary.clone(), entry.definition_tags.clone(), entry.glossary.clone())
}

/// A definition's `glossary` (its JSON array of items) with only what `marks` mark; None if they mark nothing in it
fn glossary(glossary: &str, marks: &[Mark]) -> Option<String> {
    if marks.iter().any(|m| m.item < 0) {
        return Some(glossary.to_string());
    }
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(glossary) else {
        return None;
    };
    let mut out: Vec<Value> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let mine: Vec<&Mark> = marks.iter().filter(|m| m.item == i as i32).collect();
        if mine.is_empty() {
            continue;
        }
        if mine.iter().any(|m| m.list_item < 0) {
            out.push(item.clone());
        } else {
            let Value::Object(content) = item else { continue };
            if opt_string(item, "type") != "structured-content" {
                continue;
            }
            let mut pruner = Pruner { marked: mine.iter().map(|m| m.list_item).collect(), count: 0 };
            let Some(pruned) = pruner.prune(item.get("content")) else { continue };
            let mut copy = content.clone();
            copy.insert("content".to_string(), pruned);
            out.push(Value::Object(copy));
        }
    }
    if out.is_empty() {
        return None;
    }
    let mut text = String::new();
    write_json(&Value::Array(out), &mut text);
    Some(text)
}

/// Structured content with only the list items `marked` (by their place among its list items,
/// as the results page counts them) and what leads to them.
struct Pruner {
    marked: HashSet<i32>,
    count: i32,
}

impl Pruner {
    /// `node` with only the marked list items in it, and what leads to them; None if it has none
    fn prune(&mut self, node: Option<&Value>) -> Option<Value> {
        match node? {
            Value::Array(children) => {
                let pruned: Vec<Option<Value>> = children.iter().map(|c| self.prune(Some(c))).collect();
                let last = pruned.iter().rposition(Option::is_some)?;
                // What's before the list item kept, unless it's another list item; nothing after it
                let mut out = Vec::new();
                for (j, (child, kept)) in children.iter().zip(pruned).enumerate() {
                    match kept {
                        Some(kept) => out.push(kept),
                        None if j < last && !has_list_item(Some(child)) => out.push(child.clone()),
                        None => {}
                    }
                }
                Some(Value::Array(out))
            }
            node @ Value::Object(object) => {
                let index = if opt_string(node, "tag") == "li" {
                    self.count += 1;
                    self.count - 1
                } else {
                    -1
                };
                // Its own list items are counted all the same
                let content = self.prune(node.get("content"));
                if index >= 0 && self.marked.contains(&index) {
                    Some(node.clone())
                } else {
                    let content = content?;
                    let mut copy = object.clone();
                    copy.insert("content".to_string(), content);
                    Some(Value::Object(copy))
                }
            }
            _ => None,
        }
    }
}

fn has_list_item(node: Option<&Value>) -> bool {
    match node {
        Some(Value::Array(a)) => a.iter().any(|n| has_list_item(Some(n))),
        Some(n @ Value::Object(_)) => opt_string(n, "tag") == "li" || has_list_item(n.get("content")),
        _ => false,
    }
}

#[cfg(test)]
#[path = "marked_glossary_tests.rs"]
mod tests;
