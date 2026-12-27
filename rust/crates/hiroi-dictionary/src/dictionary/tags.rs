//! Port of the Kotlin core's `dictionary/Tags.kt`.
//!
//! Tags as Yomitan's translator expands them (_expandTagGroups, _groupTags): each name looked up
//! in its dictionary's tag bank by the part before a colon ("name:place" → "name"), a name the bank
//! doesn't have in the "default" category; the same name and category from several dictionaries
//! merged into one, then all sorted by order and name.

use indexmap::{IndexMap, IndexSet};

use super::yomitan::TagInfo;

/// A tag as Yomitan's results and Anki templates have it: `notes` from each of its
/// `dictionaries` that has some; `redundant` if it repeats the previous definition's ([`flag_redundant`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Tag {
    pub name: String,
    pub category: String,
    pub order: i32,
    pub score: i32,
    pub notes: Vec<String>,
    pub dictionaries: Vec<String>,
    pub redundant: bool,
}

impl Tag {
    pub fn new(
        name: impl Into<String>,
        category: impl Into<String>,
        order: i32,
        score: i32,
        notes: Vec<String>,
        dictionaries: Vec<String>,
    ) -> Self {
        Tag {
            name: name.into(),
            category: category.into(),
            order,
            score,
            notes,
            dictionaries,
            redundant: false,
        }
    }
}

/// The tags `names` of `dictionary`; `find` is `DictionaryStore.findTags`
pub fn expand<S: AsRef<str>>(find: impl Fn(&str, &[String]) -> Vec<TagInfo>, dictionary: &str, names: &[S]) -> Vec<Tag> {
    let mut all = IndexMap::new();
    all.insert(
        dictionary.to_string(),
        names.iter().map(|n| n.as_ref().to_string()).collect::<Vec<_>>(),
    );
    expand_all(find, &all)
}

/// The tags named by each dictionary of `names`, merged and sorted
pub fn expand_all(find: impl Fn(&str, &[String]) -> Vec<TagInfo>, names: &IndexMap<String, Vec<String>>) -> Vec<Tag> {
    let mut tags: Vec<Tag> = Vec::new();
    for (dictionary, list) in names {
        let wanted: IndexSet<&str> = list.iter().map(String::as_str).filter(|n| !n.trim().is_empty()).collect();
        if wanted.is_empty() {
            continue;
        }
        let bases: IndexSet<&str> = wanted.iter().map(|n| base(n)).collect();
        let bases: Vec<String> = bases.into_iter().map(str::to_string).collect();
        let mut known: IndexMap<String, TagInfo> = IndexMap::new();
        for info in find(dictionary, &bases) {
            known.entry(info.name.clone()).or_insert(info);
        }
        for name in wanted {
            let info = known.get(base(name));
            let tag = Tag::new(
                name,
                info.map(|i| i.category.as_str()).filter(|c| !c.is_empty()).unwrap_or("default"),
                info.map_or(0, |i| i.order),
                info.map_or(0, |i| i.score),
                info.map(|i| &i.notes).filter(|n| !n.is_empty()).cloned().into_iter().collect(),
                vec![dictionary.clone()],
            );
            match tags.iter_mut().find(|t| t.name == tag.name && t.category == tag.category) {
                None => tags.push(tag),
                Some(other) => {
                    other.order = other.order.min(tag.order);
                    other.score = other.score.max(tag.score);
                    for note in tag.notes {
                        if !other.notes.contains(&note) {
                            other.notes.push(note);
                        }
                    }
                    other.dictionaries.push(dictionary.clone());
                }
            }
        }
    }
    tags.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
    tags
}

/// The tags of each definition (its dictionary and tags, in their order) with those that repeat
/// the previous definition's marked [`Tag::redundant`], as Yomitan's translator marks them
/// (_flagRedundantDefinitionTags): its part-of-speech tags if they're the previous
/// definition's of the same dictionary. "Compact tags" leaves those out.
pub fn flag_redundant(definitions: &[(String, Vec<Tag>)]) -> Vec<Vec<Tag>> {
    let mut last_dictionary: Option<&str> = None;
    let mut last_part_of_speech: Option<Vec<&str>> = None;
    definitions
        .iter()
        .map(|(dictionary, tags)| {
            let mut part_of_speech: Vec<&str> = tags
                .iter()
                .filter(|t| t.category == PART_OF_SPEECH)
                .map(|t| t.name.as_str())
                .collect();
            part_of_speech.sort();
            if last_dictionary != Some(dictionary.as_str()) {
                last_dictionary = Some(dictionary);
                last_part_of_speech = None;
            }
            if last_part_of_speech.as_ref() == Some(&part_of_speech) {
                tags.iter()
                    .map(|t| Tag {
                        redundant: t.redundant || t.category == PART_OF_SPEECH,
                        ..t.clone()
                    })
                    .collect()
            } else {
                last_part_of_speech = Some(part_of_speech);
                tags.clone()
            }
        })
        .collect()
}

const PART_OF_SPEECH: &str = "partOfSpeech";

/// What Yomitan looks a tag up by: its name up to a colon
fn base(name: &str) -> &str {
    name.split_once(':').map_or(name, |(b, _)| b)
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tests;
