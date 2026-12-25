//! Port of the Kotlin core's `stats/WordComments.kt`.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use indexmap::IndexMap;
use serde_json::{Map, Value};

use super::lookup_history::write_replacing;
use crate::org_json::opt_string;

#[derive(Default)]
struct State {
    loaded: bool,
    comments: IndexMap<String, String>,
}

/// Comments written on words in the results, each word (its dictionary form and reading) with
/// one, shown on every lookup of it and put in a card's {comment}. Kept in a JSON file of
/// "word\treading" to the comment, written whole on each change. Read the first time it's
/// asked; safe to use from any thread.
pub struct WordComments {
    file: PathBuf,
    state: Mutex<State>,
}

fn key(word: &str, reading: &str) -> String {
    format!("{word}\t{reading}")
}

fn json_of(comments: &IndexMap<String, String>) -> String {
    Value::Object(
        comments
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect::<Map<_, _>>(),
    )
    .to_string()
}

impl WordComments {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        WordComments {
            file: file.into(),
            state: Mutex::new(State::default()),
        }
    }

    /// `word`'s comment (read as `reading`), None if it has none
    pub fn get(&self, word: &str, reading: &str) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        state.comments.get(&key(word, reading)).cloned()
    }

    /// Gives `word` (read as `reading`) `comment`, or takes its comment away if it's blank
    pub fn set(&self, word: &str, reading: &str, comment: &str) {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        let key = key(word, reading);
        let text = comment.trim();
        if text.is_empty() {
            state.comments.shift_remove(&key);
        } else {
            state.comments.insert(key, text.to_string());
        }
        self.save(&state);
    }

    /// Every comment, as the file keeps them
    pub fn json(&self) -> String {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        json_of(&state.comments)
    }

    /// `imported` (as [parse] reads them) added, a word's comment there replacing the one here;
    /// how many were new or changed.
    pub fn merge(&self, imported: &IndexMap<String, String>) -> usize {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        let mut changed = 0;
        for (key, comment) in imported {
            if state.comments.insert(key.clone(), comment.clone()).as_ref() != Some(comment) {
                changed += 1;
            }
        }
        if changed > 0 {
            self.save(&state);
        }
        changed
    }

    fn load(&self, state: &mut State) {
        if state.loaded {
            return;
        }
        state.loaded = true;
        if let Ok(text) = fs::read_to_string(&self.file)
            && let Ok(comments) = parse(&text)
        {
            state.comments.extend(comments);
        }
    }

    /// The file written next to it first, then put in its place, so a crash midway doesn't lose the others
    fn save(&self, state: &State) {
        let _ = write_replacing(&self.file, &json_of(&state.comments));
    }
}

/// The comments in `json`, as [WordComments::json] writes them; an error if it isn't a JSON object
pub fn parse(json: &str) -> Result<IndexMap<String, String>, serde_json::Error> {
    let o: Map<String, Value> = serde_json::from_str(json)?;
    let o = Value::Object(o);
    Ok(o.as_object()
        .unwrap()
        .keys()
        .filter_map(|key| {
            let comment = opt_string(&o, key);
            (!comment.is_empty()).then(|| (key.clone(), comment))
        })
        .collect())
}

#[cfg(test)]
#[path = "word_comments_tests.rs"]
mod tests;
