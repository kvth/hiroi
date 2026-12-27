//! Port of the Kotlin core's `marks/MarkSync.kt`.
//!
//! Kotlin's `runScript` lambda is the async [ScriptRunner] trait (the script runs in a web view,
//! which answers later); any `Fn(&str, &[Note]) -> Vec<ScriptResult>` is one. Kotlin's
//! `MarkSync.Result` is [SyncResult].

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::time::Instant;

use indexmap::{IndexMap, IndexSet};
use serde_json::{Map, Value, json};

use crate::anki::anki_backend::{AnkiBackend, Note};
use crate::anki::anki_connect::AnkiException;
use crate::dictionary::yomitan;
use crate::marks::mark_settings::{self, MarkRule, sorted_utf16};
use crate::marks::note_memory::{self, NoteMemory, get_int};
use crate::marks::word_matcher::note_words::extract_words;
use crate::org_json::coerce_int;

/// What a field script gave for one note: `words`, or the `error` it threw.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScriptResult {
    pub words: Option<Vec<String>>,
    pub error: Option<String>,
}

impl ScriptResult {
    pub fn words(words: Vec<String>) -> Self {
        ScriptResult {
            words: Some(words),
            error: None,
        }
    }

    pub fn error(error: &str) -> Self {
        ScriptResult {
            words: None,
            error: Some(error.to_string()),
        }
    }
}

/// The note id that a word got its colour from, by rule.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RuleNote {
    pub rule_id: String,
    pub note_id: i64,
}

impl RuleNote {
    pub fn new(rule_id: &str, note_id: i64) -> Self {
        RuleNote {
            rule_id: rule_id.to_string(),
            note_id,
        }
    }
}

/// Words with the rules their notes matched, in the order the sync found them
pub type Dict = IndexMap<String, Vec<RuleNote>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncInfo {
    pub notes: usize,
    pub words: usize,
    pub read: usize,
    pub time: i64,
    pub signature: String,
}

impl SyncInfo {
    pub fn to_json(&self) -> Value {
        json!({"notes": self.notes, "words": self.words, "read": self.read, "time": self.time, "signature": self.signature})
    }

    /// None where Kotlin's org.json throws
    pub fn from_json(o: &Value) -> Option<SyncInfo> {
        let count = |key: &str| get_int(o.get(key)?).and_then(|n| usize::try_from(n).ok());
        Some(SyncInfo {
            notes: count("notes")?,
            words: count("words")?,
            read: usize::try_from(coerce_int(o.get("read"), 0)).unwrap_or(0),
            time: get_int(o.get("time")?)?,
            signature: o.get("signature")?.as_str()?.to_string(),
        })
    }
}

/// Runs the field script on a batch of notes; one result per note.
pub trait ScriptRunner: Send + Sync {
    fn run(&self, code: &str, notes: &[Note]) -> impl Future<Output = Vec<ScriptResult>> + Send;
}

impl<F: Fn(&str, &[Note]) -> Vec<ScriptResult> + Send + Sync> ScriptRunner for F {
    async fn run(&self, code: &str, notes: &[Note]) -> Vec<ScriptResult> {
        self(code, notes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub base_query: String,
    pub rules: Vec<MarkRule>,
    pub fields: Vec<String>,
    pub field_script: String,
    /// Which Anki the notes come from ([crate::anki::anki_settings::AnkiSettings::source])
    pub anki_source: String,
    pub notes_batch: usize,
    /// Search how well each note is known too ([NoteMemory])
    pub memory: bool,
}

impl Config {
    /// With 100 notes per batch, without the memory
    pub fn new(base_query: &str, rules: Vec<MarkRule>, fields: Vec<String>, field_script: &str, anki_source: &str) -> Self {
        Config {
            base_query: base_query.into(),
            rules,
            fields,
            field_script: field_script.into(),
            anki_source: anki_source.into(),
            notes_batch: 100,
            memory: false,
        }
    }
}

/// A note's `words`: the first `fields` of them from its chosen fields, the rest the field
/// script's; -1 when not known (cached before it was kept)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedNote {
    pub mod_time: i64,
    pub words: Vec<String>,
    pub fields: i32,
}

impl CachedNote {
    pub fn new(mod_time: i64, words: Vec<String>) -> Self {
        let fields = words.len() as i32;
        CachedNote { mod_time, words, fields }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteCache {
    pub source: String,
    pub full_at: i64,
    pub notes: HashMap<i64, CachedNote>,
}

impl NoteCache {
    pub fn to_json(&self) -> Value {
        let mut ids: Vec<&i64> = self.notes.keys().collect();
        ids.sort();
        let mut notes = Map::new();
        for id in ids {
            let note = &self.notes[id];
            notes.insert(
                id.to_string(),
                json!({"mod": note.mod_time, "words": note.words, "fields": note.fields}),
            );
        }
        json!({"source": self.source, "fullAt": self.full_at, "notes": notes})
    }

    /// None where Kotlin's org.json throws
    pub fn from_json(o: &Value) -> Option<NoteCache> {
        let mut map = HashMap::new();
        for (id, n) in o.get("notes")?.as_object()? {
            let words = n
                .get("words")?
                .as_array()?
                .iter()
                .map(|w| w.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?;
            let fields = coerce_int(n.get("fields"), -1) as i32;
            map.insert(
                id.parse::<i64>().ok()?,
                CachedNote {
                    mod_time: get_int(n.get("mod")?)?,
                    words,
                    fields,
                },
            );
        }
        Some(NoteCache {
            source: o.get("source")?.as_str()?.to_string(),
            full_at: get_int(o.get("fullAt")?)?,
            notes: map,
        })
    }
}

/// `dict`: every word with one entry per rule it matched; all rules, so toggling and reordering
/// needs no sync. `field_dict`: the same for the words in the notes' chosen fields only, without
/// the field script's (a word's other spellings). `memory`: how well each note is known, with
/// [Config::memory], and how long its searches took.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncResult {
    pub dict: Dict,
    pub info: SyncInfo,
    pub cache: NoteCache,
    pub field_dict: Dict,
    pub memory: HashMap<i64, NoteMemory>,
    pub memory_ms: i64,
}

const FULL_REREAD_MS: i64 = 24 * 60 * 60 * 1000;

/// Reads the words to mark from Anki, as AnkiMark's sync does: every rule's search runs each time
/// (cards change state with every review), while note words are cached, so only notes that are new
/// or edited since the last sync are read. Without notesModTime (AnkiConnect Android) only new
/// notes are read, plus everything once a day.
pub struct MarkSync<'a, B, S> {
    client: &'a B,
    run_script: S,
}

impl<'a, B: AnkiBackend, S: ScriptRunner> MarkSync<'a, B, S> {
    pub fn new(client: &'a B, run_script: S) -> Self {
        MarkSync { client, run_script }
    }

    pub async fn run(&self, config: &Config, cache: Option<&NoteCache>, now: i64) -> io::Result<SyncResult> {
        let mut rules_by_note: IndexMap<i64, Vec<String>> = IndexMap::new();
        for rule in &config.rules {
            for id in self.find_rule_notes(&config.base_query, rule).await? {
                rules_by_note.entry(id).or_default().push(rule.id.clone());
            }
        }
        let ids: Vec<i64> = rules_by_note.keys().copied().collect();
        let memory_start = Instant::now();
        let memory = if config.memory {
            note_memory::search(self.client, &config.base_query, &ids.iter().copied().collect()).await
        } else {
            HashMap::new()
        };
        let memory_ms = memory_start.elapsed().as_millis() as i64;

        // A changed field list, field script or Anki invalidates every cached note.
        let script = config.field_script.trim();
        let mut source = vec![
            Value::from(config.anki_source.trim()),
            Value::Array(sorted_utf16(&config.fields).into_iter().map(Value::from).collect()),
        ];
        if !script.is_empty() {
            source.push(script.into());
        }
        let mut source_text = String::new();
        yomitan::write_json(&Value::Array(source), &mut source_text);
        let mods = self.client.notes_mod_time(&ids).await?;
        let fresh = cache.filter(|c| c.source == source_text && (mods.is_some() || now - c.full_at < FULL_REREAD_MS));
        let full_at = fresh.map_or(now, |c| c.full_at);
        let mut notes: HashMap<i64, CachedNote> = HashMap::new();
        let mut stale = Vec::new();
        for &id in &ids {
            match fresh.and_then(|c| c.notes.get(&id)) {
                Some(hit) if hit.fields >= 0 && mods.as_ref().is_none_or(|m| m.get(&id) == Some(&hit.mod_time)) => {
                    notes.insert(id, hit.clone());
                }
                _ => stale.push(id),
            }
        }
        let batch = config.notes_batch.clamp(10, 1000);
        for chunk in stale.chunks(batch) {
            let read = self.client.notes_info_in_batches(chunk, batch).await?;
            let scripted = if script.is_empty() {
                Vec::new()
            } else {
                self.run_script.run(script, &read).await
            };
            for (i, note) in read.iter().enumerate() {
                let r = scripted.get(i);
                if let Some(error) = r.and_then(|r| r.error.as_ref()) {
                    return Err(AnkiException(format!("Field script failed on note {}: {error}", note.id)).into_io());
                }
                // The fields' words come first in a note's words
                let script_words = r.and_then(|r| r.words.as_deref()).unwrap_or(&[]);
                notes.insert(
                    note.id,
                    CachedNote {
                        mod_time: mods.as_ref().and_then(|m| m.get(&note.id).copied()).unwrap_or(note.mod_time),
                        words: note_words(note, &config.fields, script_words),
                        fields: note_words(note, &config.fields, &[]).len() as i32,
                    },
                );
            }
        }

        let mut dict = Dict::new();
        let mut field_dict = Dict::new();
        for id in &ids {
            let Some(note) = notes.get(id) else { continue };
            for (i, word) in note.words.iter().enumerate() {
                let in_fields = (i as i64) < note.fields as i64;
                for into in [Some(&mut dict), in_fields.then_some(&mut field_dict)].into_iter().flatten() {
                    let entry = into.entry(word.clone()).or_default();
                    for rule in &rules_by_note[id] {
                        if !entry.iter().any(|e| &e.rule_id == rule) {
                            entry.push(RuleNote::new(rule, *id));
                        }
                    }
                }
            }
        }
        let info = SyncInfo {
            notes: ids.len(),
            words: dict.len(),
            read: stale.len(),
            time: now,
            signature: mark_settings::sync_signature(
                &config.base_query,
                &config.rules,
                &config.fields,
                &config.field_script,
                config.memory,
            ),
        };
        Ok(SyncResult {
            dict,
            info,
            cache: NoteCache {
                source: source_text,
                full_at,
                notes,
            },
            field_dict,
            memory,
            memory_ms,
        })
    }

    /// Note count per rule id, or the search's error, for the settings screen.
    pub async fn check_rules(&self, base: &str, rules: &[MarkRule]) -> IndexMap<String, io::Result<usize>> {
        let mut out = IndexMap::new();
        for rule in rules {
            out.insert(rule.id.clone(), self.find_rule_notes(base, rule).await.map(|ids| ids.len()));
        }
        out
    }

    async fn find_rule_notes(&self, base: &str, rule: &MarkRule) -> io::Result<Vec<i64>> {
        let Some(query) = mark_settings::rule_query(base, &rule.query) else {
            return Err(AnkiException(format!("Rule \"{}\" has no search and there is no base filter.", rule.name)).into_io());
        };
        match self.client.find_notes(&query).await {
            Err(e) if AnkiException::is(&e) => {
                // Anki wraps parts of its messages in invisible bidi isolate marks.
                let message: String = e.to_string().chars().filter(|c| !matches!(c, '\u{2066}'..='\u{2069}')).collect();
                Err(AnkiException(format!("Rule \"{}\": {message}", rule.name)).into_io())
            }
            other => other,
        }
    }
}

/// A note's words: its chosen fields (or, having none of them, its first field) plus the field script's.
pub fn note_words(note: &Note, fields: &[String], script_words: &[String]) -> Vec<String> {
    let mut values: Vec<&str> = fields.iter().filter_map(|f| note.fields.get(f).map(String::as_str)).collect();
    if values.is_empty() {
        values.extend(note.fields.values().next().map(String::as_str));
    }
    let words: IndexSet<String> = values
        .into_iter()
        .chain(script_words.iter().map(String::as_str))
        .flat_map(extract_words)
        .collect();
    words.into_iter().collect()
}

#[cfg(test)]
#[path = "mark_sync_tests.rs"]
mod tests;
