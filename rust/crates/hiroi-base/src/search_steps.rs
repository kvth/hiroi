//! Port of the Kotlin core's `SearchSteps.kt`.
//!
//! A step's `at` is a char index; the saved steps have Kotlin's UTF-16 index ([crate::text_index]).

use serde_json::{Value, json};

use crate::org_json::{coerce_bool, opt_bool, opt_int, opt_string};
use crate::text_index;

/// A step's `at` as the saved steps have it: Kotlin's UTF-16 index into the query (-1 stays)
fn at_to_utf16(query: &str, at: i32) -> i32 {
    if at < 0 { at } else { text_index::char_to_utf16(query, at as usize) as i32 }
}

/// A search: `query` as the search box had it; `word` and `reading` if a tile's word was
/// searched (or a link's), which shows only that word; `handed`: the text wasn't typed, so its
/// question marks are no wildcards; `at`: the character of the query tapped, whose word it
/// looked up, or -1; `scroll`: how far its results were scrolled when it was left.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Step {
    pub query: String,
    pub word: String,
    pub reading: String,
    pub handed: bool,
    pub at: i32,
    pub scroll: i32,
}

impl Step {
    pub fn new(query: impl Into<String>) -> Self {
        Step {
            query: query.into(),
            word: String::new(),
            reading: String::new(),
            handed: false,
            at: -1,
            scroll: 0,
        }
    }

    /// A tile's (or a link's) word searched
    pub fn of_word(query: impl Into<String>, word: impl Into<String>, reading: impl Into<String>) -> Self {
        Step {
            word: word.into(),
            reading: reading.into(),
            ..Step::new(query)
        }
    }

    pub fn with_handed(self, handed: bool) -> Self {
        Step { handed, ..self }
    }

    pub fn with_at(self, at: i32) -> Self {
        Step { at, ..self }
    }

    pub fn with_scroll(self, scroll: i32) -> Self {
        Step { scroll, ..self }
    }
}

impl Default for Step {
    fn default() -> Self {
        Step::new("")
    }
}

/// The searches the search page went through, which Back goes back to one by one: a search is a
/// step of its own unless it's the one before typed on or back (たべ, たべさせ, たべ), as the
/// search history has it. The empty page is no step to go back to, but leaving a search for it
/// (✕) keeps that search. At most `max` steps are kept, the oldest forgotten.
#[derive(Debug, Clone)]
pub struct SearchSteps {
    max: usize,
    before: Vec<Step>,
    /// The search shown now; None before the first
    current: Option<Step>,
}

impl Default for SearchSteps {
    fn default() -> Self {
        Self::new(Self::MAX)
    }
}

impl SearchSteps {
    /// How many searches Back can go back through
    pub const MAX: usize = 30;

    pub fn new(max: usize) -> Self {
        SearchSteps {
            max,
            before: Vec::new(),
            current: None,
        }
    }

    /// The search shown now; None before the first
    pub fn current(&self) -> Option<&Step> {
        self.current.as_ref()
    }

    /// `step` is shown now; the one shown so far, scrolled to `scroll`, is kept to go back to
    /// unless `step` is it typed on or back. From the empty page, the search kept last typed
    /// again (✕, then the same word) is that one again, not another step.
    pub fn show(&mut self, step: Step, scroll: i32) {
        if let Some(now) = &self.current {
            if !now.query.is_empty() && !Self::same_search(now, &step) {
                self.before.push(Step { scroll, ..now.clone() });
                if self.before.len() > self.max {
                    self.before.remove(0);
                }
            } else if now.query.is_empty() && self.before.last().is_some_and(|last| Self::same_search(last, &step)) {
                self.before.pop();
            }
        }
        self.current = Some(step);
    }

    /// The search before the one shown, which is shown now; None if there's none
    pub fn back(&mut self) -> Option<Step> {
        let step = self.before.pop()?;
        self.current = Some(step.clone());
        Some(step)
    }

    /// Forgets the search shown, as if it wasn't searched (the clipboard's, undone): the one before is shown again
    pub fn forget_current(&mut self) {
        self.current = self.before.pop();
    }

    /// Whether `b` is `a` typed on or back, or `a` again: neither a tile's word nor a character tapped, or the same
    fn same_search(a: &Step, b: &Step) -> bool {
        !b.query.is_empty()
            && a.word == b.word
            && a.reading == b.reading
            && a.at == b.at
            && if a.word.is_empty() && a.at < 0 {
                b.query.starts_with(&a.query) || a.query.starts_with(&b.query)
            } else {
                a.query == b.query
            }
    }

    /// As text, to `restore` when the page is made again (turning the phone); the search shown is
    /// scrolled to `scroll` (Kotlin's default: its own scroll, [save_default])
    pub fn save(&self, scroll: i32) -> String {
        let mut array: Vec<Value> = self.before.iter().map(Self::json).collect();
        if let Some(current) = &self.current {
            array.push(Self::json(&Step { scroll, ..current.clone() }));
        }
        array.push(Value::Bool(self.current.is_some()));
        Value::Array(array).to_string()
    }

    /// [save] with the search shown scrolled as it was
    pub fn save_default(&self) -> String {
        self.save(self.current.as_ref().map_or(0, |c| c.scroll))
    }

    /// What `save` made
    pub fn restore(&mut self, saved: &str) {
        let Ok(Value::Array(array)) = serde_json::from_str::<Value>(saved) else {
            return;
        };
        let n = array.len();
        let steps: Vec<Step> = array
            .iter()
            .take(n.saturating_sub(1))
            .filter(|v| v.is_object())
            .map(Self::step)
            .collect();
        let has_current = n > 0 && coerce_bool(array.get(n - 1), false);
        self.before.clear();
        if has_current {
            self.before.extend(steps.iter().take(steps.len().saturating_sub(1)).cloned());
            self.current = steps.last().cloned();
        } else {
            self.before.extend(steps);
            self.current = None;
        }
    }

    fn json(step: &Step) -> Value {
        json!({
            "query": step.query, "word": step.word, "reading": step.reading,
            "handed": step.handed, "at": at_to_utf16(&step.query, step.at), "scroll": step.scroll,
        })
    }

    fn step(o: &Value) -> Step {
        let query = opt_string(o, "query");
        let at = opt_int(o, "at", -1);
        Step {
            at: if at < 0 { at as i32 } else { text_index::utf16_to_char(&query, at as usize) as i32 },
            query,
            word: opt_string(o, "word"),
            reading: opt_string(o, "reading"),
            handed: opt_bool(o, "handed", false),
            scroll: opt_int(o, "scroll", 0) as i32,
        }
    }
}

#[cfg(test)]
#[path = "search_steps_tests.rs"]
mod tests;
