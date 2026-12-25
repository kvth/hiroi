//! Port of the Kotlin core's `japanese/LanguageTransformer.kt`.
//!
//! Port of Yomitan's ext/js/language/language-transformer.js
//! Copyright (C) 2024-2026 Yomitan Authors
//!
//! This program is free software: you can redistribute it and/or modify it under the terms of the
//! GNU General Public License as published by the Free Software Foundation, either version 3 of the
//! License, or (at your option) any later version.

use std::collections::HashMap;

use indexmap::IndexMap;
use serde::Deserialize;

#[derive(Debug, thiserror::Error)]
pub enum TransformerError {
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct Transform {
    pub id: String,
    pub name: String,
    pub description: String,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone)]
pub struct Rule {
    whole_word: bool,
    inflected: String,
    deinflected: String,
    pub conditions_in: u32,
    pub conditions_out: u32,
}

impl Rule {
    pub fn matches(&self, text: &str) -> bool {
        if self.whole_word {
            text == self.inflected
        } else {
            text.ends_with(&self.inflected)
        }
    }

    pub fn deinflect(&self, text: &str) -> String {
        if self.whole_word {
            self.deinflected.clone()
        } else {
            let stem = &text[..text.len() - self.inflected.len()];
            let mut out = String::with_capacity(stem.len() + self.deinflected.len());
            out.push_str(stem);
            out.push_str(&self.deinflected);
            out
        }
    }
}

/// One rule application; `text` is the form the rule was applied to. `transform` is the index of
/// the transform in [`LanguageTransformer::transforms`] (the Kotlin keeps its id: see
/// [`LanguageTransformer::id`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TraceFrame {
    pub transform: usize,
    pub rule_index: usize,
    pub text: String,
}

/// `trace` lists the applied rules, the one nearest the dictionary form first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TransformedText {
    pub text: String,
    pub conditions: u32,
    pub trace: Vec<TraceFrame>,
}

/// A result of [`LanguageTransformer::transform`] as it's found: the trace is the chain of
/// results it was made from (`parent`), so that none is copied.
#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub text: String,
    pub conditions: u32,
    /// The result the rule was applied to; None for the text as written
    pub parent: Option<usize>,
    pub transform: u16,
    pub rule: u16,
}

/// Undoes inflections breadth-first with Yomitan's rules (see scripts/update-yomitan-transforms.mjs).
/// Every result carries condition flags: which word types (v1, v5, adj-i, ...) or intermediate
/// forms (-て, -ます, ...) it can be. A dictionary entry fits a result if its part-of-speech rules
/// share a flag with it ([`conditions_match`]).
pub struct LanguageTransformer {
    pub transforms: Vec<Transform>,
    condition_flags: HashMap<String, u32>,
    part_of_speech_flags: IndexMap<String, u32>,
    /// The rules (transform, rule) a text ending in a character can match, in the transforms'
    /// order: those whose inflected text ends in it, and those with none ([always])
    by_last: HashMap<char, Vec<(u16, u16)>>,
    always: Vec<(u16, u16)>,
}

#[derive(Deserialize)]
struct DescriptorJson {
    conditions: Vec<ConditionJson>,
    transforms: Vec<TransformJson>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConditionJson {
    name: String,
    is_dictionary_form: bool,
    sub_conditions: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct TransformJson {
    id: String,
    name: String,
    description: Option<String>,
    rules: Vec<RuleJson>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleJson {
    #[serde(rename = "type")]
    kind: String,
    inflected: String,
    deinflected: String,
    conditions_in: Vec<String>,
    conditions_out: Vec<String>,
}

impl LanguageTransformer {
    pub fn new(descriptor_json: &str) -> Result<Self, TransformerError> {
        let descriptor: DescriptorJson = serde_json::from_str(descriptor_json)?;
        let condition_flags = condition_flags_map(&descriptor.conditions)?;
        let part_of_speech_flags = descriptor
            .conditions
            .iter()
            .filter(|c| c.is_dictionary_form)
            .map(|c| (c.name.clone(), condition_flags[&c.name]))
            .collect();
        let mut transforms = Vec::with_capacity(descriptor.transforms.len());
        for transform in descriptor.transforms {
            let mut rules = Vec::with_capacity(transform.rules.len());
            for (j, rule) in transform.rules.into_iter().enumerate() {
                let flags = |types: &[String], what: &str| {
                    strict_flags(types, &condition_flags)
                        .ok_or_else(|| TransformerError::Invalid(format!("Invalid {what} for transform {}.rules[{j}]", transform.id)))
                };
                rules.push(Rule {
                    whole_word: rule.kind == "wholeWord",
                    conditions_in: flags(&rule.conditions_in, "conditionsIn")?,
                    conditions_out: flags(&rule.conditions_out, "conditionsOut")?,
                    inflected: rule.inflected,
                    deinflected: rule.deinflected,
                });
            }
            transforms.push(Transform {
                id: transform.id,
                name: transform.name,
                description: transform.description.unwrap_or_default(),
                rules,
            });
        }
        let mut by_last: HashMap<char, Vec<(u16, u16)>> = HashMap::new();
        let mut always = Vec::new();
        for (t, transform) in transforms.iter().enumerate() {
            for (j, rule) in transform.rules.iter().enumerate() {
                let at = (t as u16, j as u16);
                match rule.inflected.chars().next_back() {
                    Some(c) => by_last.entry(c).or_default().push(at),
                    None => always.push(at),
                }
            }
        }
        // Rules without inflected text match any text: in every character's list, in order
        if !always.is_empty() {
            for list in by_last.values_mut() {
                list.extend(always.iter().copied());
                list.sort();
            }
        }
        Ok(LanguageTransformer {
            transforms,
            condition_flags,
            part_of_speech_flags,
            by_last,
            always,
        })
    }

    /// The id of transform `index` (a [`TraceFrame::transform`])
    pub fn id(&self, index: usize) -> &str {
        &self.transforms[index].id
    }

    pub fn transform(&self, source_text: &str) -> Vec<TransformedText> {
        let nodes = self.transform_nodes(source_text);
        nodes
            .iter()
            .map(|node| {
                let mut trace = Vec::new();
                let mut at = node;
                while let Some(parent) = at.parent {
                    trace.push(TraceFrame {
                        transform: at.transform as usize,
                        rule_index: at.rule as usize,
                        text: nodes[parent].text.clone(),
                    });
                    at = &nodes[parent];
                }
                TransformedText {
                    text: node.text.clone(),
                    conditions: node.conditions,
                    trace,
                }
            })
            .collect()
    }

    /// [`transform`](Self::transform)'s results as they're found
    pub(crate) fn transform_nodes(&self, source_text: &str) -> Vec<Node> {
        let mut results = vec![Node {
            text: source_text.to_string(),
            conditions: 0,
            parent: None,
            transform: 0,
            rule: 0,
        }];
        let mut found = Vec::new();
        let mut i = 0;
        while i < results.len() {
            let current = &results[i];
            let (text, conditions) = (current.text.as_str(), current.conditions);
            let candidates = text.chars().next_back().and_then(|c| self.by_last.get(&c)).unwrap_or(&self.always);
            for &(t, j) in candidates {
                let rule = &self.transforms[t as usize].rules[j as usize];
                if !conditions_match(conditions, rule.conditions_in) || !rule.matches(text) {
                    continue;
                }
                // A cycle: this rule was applied to this text before on the way here
                let mut cycle = false;
                let mut at = i;
                while let Some(parent) = results[at].parent {
                    if results[at].transform == t && results[at].rule == j && results[parent].text == text {
                        cycle = true;
                        break;
                    }
                    at = parent;
                }
                if cycle {
                    continue;
                }
                found.push(Node {
                    text: rule.deinflect(text),
                    conditions: rule.conditions_out,
                    parent: Some(i),
                    transform: t,
                    rule: j,
                });
            }
            results.append(&mut found);
            i += 1;
        }
        results
    }

    /// Flags of a dictionary entry's part-of-speech rules; unknown ones count for nothing.
    pub fn condition_flags_from_parts_of_speech<'a>(&self, parts_of_speech: impl IntoIterator<Item = &'a str>) -> u32 {
        parts_of_speech
            .into_iter()
            .fold(0, |flags, pos| flags | self.part_of_speech_flags.get(pos).copied().unwrap_or(0))
    }

    pub fn condition_flags_from_condition_type(&self, condition_type: &str) -> u32 {
        self.condition_flags.get(condition_type).copied().unwrap_or(0)
    }

    /// Flags of every dictionary form (v1, v5, adj-i, ...): a result with one of them can be a word as listed.
    pub fn dictionary_form_flags(&self) -> u32 {
        self.part_of_speech_flags.values().fold(0, |flags, flag| flags | flag)
    }
}

/// A result with no conditions (the text as written) fits anything; otherwise they must share a flag.
pub fn conditions_match(current_conditions: u32, next_conditions: u32) -> bool {
    current_conditions == 0 || (current_conditions & next_conditions) != 0
}

/// Conditions without sub-conditions get one bit each; the others combine their sub-conditions' bits.
fn condition_flags_map(conditions: &[ConditionJson]) -> Result<HashMap<String, u32>, TransformerError> {
    let mut flags = HashMap::new();
    let mut next_flag_index = 0;
    let mut targets: Vec<&ConditionJson> = conditions.iter().collect();
    while !targets.is_empty() {
        let mut next_targets = Vec::new();
        for condition in &targets {
            match &condition.sub_conditions {
                None => {
                    if next_flag_index >= 32 {
                        return Err(TransformerError::Invalid("Maximum number of conditions was exceeded".to_string()));
                    }
                    flags.insert(condition.name.clone(), 1u32 << next_flag_index);
                    next_flag_index += 1;
                }
                Some(sub) => match strict_flags(sub, &flags) {
                    None => next_targets.push(*condition),
                    Some(multi) => {
                        flags.insert(condition.name.clone(), multi);
                    }
                },
            }
        }
        if next_targets.len() >= targets.len() {
            return Err(TransformerError::Invalid("Cycle in subConditions".to_string()));
        }
        targets = next_targets;
    }
    Ok(flags)
}

fn strict_flags(condition_types: &[String], flags: &HashMap<String, u32>) -> Option<u32> {
    condition_types.iter().try_fold(0, |result, t| Some(result | flags.get(t)?))
}
