//! Port of the Kotlin core's `marks/KnownWordsFile.kt`.
//!
//! Kotlin's `@Synchronized` methods lock a Mutex over the state; the matcher and the deck's kanji
//! come back as `Arc`s of the kept ones. [KnownWordsFile::sync] is async (it asks Anki) and holds
//! no lock while it waits.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use crate::anki::anki_backend::AnkiBackend;
use crate::japanese::japanese;
use crate::marks::deck_kanji::DeckKanji;
use crate::marks::mark_settings::{LOOKED_UP, MarkRule, MarkSettings};
#[cfg(test)]
use crate::marks::mark_sync::ScriptResult;
use crate::marks::mark_sync::{Config, Dict, MarkSync, NoteCache, RuleNote, ScriptRunner, SyncInfo};
use crate::marks::note_memory::{NoteMemory, get_int};
use crate::marks::word_matcher::{self, WordMatcher};
use crate::marks::word_notes::WordNotes;
use crate::stats::lookup_history::now_millis;

/// A word's rule ([KnownWordsFile::rule]): the note's `spelling`, how well the note is known as of
/// the last sync, if it was searched, and `form_of`, the note's own word when it has `spelling`
/// only as one of the field script's spellings (ほぐす of 解す)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleMatch {
    pub rule: MarkRule,
    pub spelling: String,
    pub memory: Option<NoteMemory>,
    pub form_of: Option<String>,
}

/// A sync's outcome: its `info`, whether the words `changed`, and `memory_ms`, how long asking how
/// well the notes are known took
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Synced {
    pub info: SyncInfo,
    pub changed: bool,
    pub memory_ms: i64,
}

#[derive(PartialEq)]
struct MatcherKey {
    version: u64,
    rules: Vec<String>,
    options: word_matcher::Options,
    not_in_anki: BTreeSet<String>,
}

#[derive(Default)]
struct State {
    loaded: bool,
    dict: Arc<Dict>,
    /// The words of `dict` in the notes' chosen fields, without the field script's ([crate::marks::mark_sync::SyncResult::field_dict])
    field_dict: Arc<Dict>,
    dict_version: u64,
    /// How well each note is known ([NoteMemory]), by note id
    memory: HashMap<i64, NoteMemory>,
    info: Option<SyncInfo>,
    matcher_key: Option<MatcherKey>,
    matcher: Option<Arc<WordMatcher<RuleNote>>>,
    deck_key: Option<(u64, Vec<String>)>,
    deck: Option<Arc<DeckKanji>>,
    word_notes_version: Option<u64>,
    word_notes: Option<WordNotes>,
}

/// A settings profile's words from Anki to mark, kept in `dict_file` between syncs (and the notes
/// read, in `cache_file`), and what's made from them: the matcher, the rules of words, the deck's
/// kanji. Each profile has its own rules and Anki settings, so its own words. The platform runs
/// the syncs ([Self::sync]) and tells its screens when the words changed. Reads the files the first
/// time it's asked, so call it off the main thread.
pub struct KnownWordsFile {
    dict_file: PathBuf,
    cache_file: PathBuf,
    state: Mutex<State>,
}

impl KnownWordsFile {
    pub fn new(dict_file: impl Into<PathBuf>, cache_file: impl Into<PathBuf>) -> Self {
        KnownWordsFile {
            dict_file: dict_file.into(),
            cache_file: cache_file.into(),
            state: Mutex::new(State::default()),
        }
    }

    /// The state, read from the file the first time
    fn state(&self) -> MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.loaded {
            state.loaded = true;
            // A file that can't be read is as none: the next sync writes it anew
            if let Ok(text) = fs::read_to_string(&self.dict_file) {
                Self::read(&mut state, &text);
            }
        }
        state
    }

    /// What the file holds, up to where Kotlin's reading would throw
    fn read(state: &mut State, text: &str) -> Option<()> {
        let json: Value = serde_json::from_str(text).ok()?;
        if let Some(info) = json.get("syncInfo").filter(|i| i.is_object()) {
            state.info = Some(SyncInfo::from_json(info)?);
        }
        let dict = Arc::new(parse_dict(json.get("dict")?)?);
        state.dict = dict.clone();
        // Synced before they were kept apart: all of them, until the next sync
        state.field_dict = match json.get("fieldDict").filter(|d| d.is_object()) {
            Some(d) => Arc::new(parse_dict(d)?),
            None => dict,
        };
        if let Some(memory) = json.get("memory").and_then(Value::as_object) {
            state.memory = parse_memory(memory);
        }
        Some(())
    }

    /// The last sync, None if it never synced
    pub fn sync_info(&self) -> Option<SyncInfo> {
        self.state().info.clone()
    }

    /// Whether `word` is among the words from Anki, in either kana for a kana word
    pub fn in_anki(&self, word: &str) -> bool {
        in_anki(&self.state().dict, word)
    }

    /// The first enabled rule (top to bottom) that one of `word`'s notes matches, and the note's
    /// spelling: `word`, or with [MarkSettings::kana_variants] a kana word in the other kana, as the
    /// marks match it. A note with the word in its fields before one with it as a form ([WordNotes]).
    /// None if none.
    pub fn rule(&self, settings: &MarkSettings, word: &str) -> Option<RuleMatch> {
        let rules: Vec<MarkRule> = settings.rules().into_iter().filter(|r| r.enabled).collect();
        let mut spellings = vec![word.to_string()];
        if settings.kana_variants() && japanese::is_kana_only(word) {
            for variant in [japanese::to_hiragana(word), japanese::to_katakana(word)] {
                if !spellings.contains(&variant) {
                    spellings.push(variant);
                }
            }
        }
        let mut state = self.state();
        let state = &mut *state;
        if state.word_notes_version != Some(state.dict_version) || state.word_notes.is_none() {
            state.word_notes = Some(WordNotes::new(state.dict.clone(), state.field_dict.clone()));
            state.word_notes_version = Some(state.dict_version);
        }
        let ids: Vec<String> = rules.iter().map(|r| r.id.clone()).collect();
        let found = state.word_notes.as_ref()?.find(&spellings, &ids)?;
        Some(RuleMatch {
            rule: rules.into_iter().find(|r| r.id == found.rule)?,
            spelling: found.spelling,
            memory: state.memory.get(&found.note).copied(),
            form_of: found.form_of,
        })
    }

    /// The matcher for the enabled rules, each word with the first of them (top to bottom) that
    /// one of its notes matched, and for the looked-up mark (rule [LOOKED_UP], note -1): those of
    /// `looked_up` (looked up often enough, as [MarkSettings::looked_up_min] says) not in Anki.
    /// None if there's nothing to mark.
    pub fn matcher(&self, settings: &MarkSettings, looked_up: &[impl AsRef<str>]) -> Option<Arc<WordMatcher<RuleNote>>> {
        let rules: Vec<String> = settings.rules().into_iter().filter(|r| r.enabled).map(|r| r.id).collect();
        let options = settings.matcher_options();
        let looked_up_on = settings.looked_up();
        let mut state = self.state();
        let not_in_anki: BTreeSet<String> = if looked_up_on {
            looked_up
                .iter()
                .map(AsRef::as_ref)
                .filter(|w| !in_anki(&state.dict, w))
                .map(str::to_string)
                .collect()
        } else {
            BTreeSet::new()
        };
        let key = MatcherKey {
            version: state.dict_version,
            rules,
            options,
            not_in_anki,
        };
        if state.matcher_key.as_ref() != Some(&key) {
            let rank: HashMap<&str, usize> = key.rules.iter().enumerate().map(|(i, id)| (id.as_str(), i)).collect();
            let mut entries: IndexMap<String, RuleNote> = IndexMap::new();
            for (word, matches) in state.dict.iter() {
                if let Some(best) = matches
                    .iter()
                    .filter(|m| rank.contains_key(m.rule_id.as_str()))
                    .min_by_key(|m| rank[m.rule_id.as_str()])
                {
                    entries.insert(word.clone(), best.clone());
                }
            }
            for word in &key.not_in_anki {
                entries.insert(word.clone(), RuleNote::new(LOOKED_UP, -1));
            }
            state.matcher = if entries.is_empty() {
                None
            } else {
                Some(Arc::new(WordMatcher::with_options(entries, options)))
            };
            state.matcher_key = Some(key);
        }
        state.matcher.clone()
    }

    /// The words you have in Anki by their kanji ([DeckKanji]), by the enabled rules, for the
    /// kanji page and the kanji cards' "In your deck"; None if the marks never synced.
    pub fn deck_kanji(&self, settings: &MarkSettings) -> Option<Arc<DeckKanji>> {
        let rules: Vec<String> = settings.rules().into_iter().filter(|r| r.enabled).map(|r| r.id).collect();
        let mut state = self.state();
        state.info.as_ref()?;
        let key = (state.dict_version, rules);
        if state.deck_key.as_ref() != Some(&key) {
            state.deck = Some(Arc::new(DeckKanji::new(&state.field_dict, &key.1)));
            state.deck_key = Some(key);
        }
        state.deck.clone()
    }

    /// Reads the words from Anki again with `sync` by `config`, and keeps them. Asks Anki, so it takes a while.
    pub async fn sync<B: AnkiBackend, S: ScriptRunner>(&self, sync: &MarkSync<'_, B, S>, config: &Config) -> io::Result<Synced> {
        drop(self.state());
        let cache = fs::read_to_string(&self.cache_file)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|json| NoteCache::from_json(&json));
        let result = sync.run(config, cache.as_ref(), now_millis()).await?;
        if let Some(parent) = self.cache_file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.cache_file, result.cache.to_json().to_string())?;
        let changed = {
            let mut state = self.state();
            let changed = result.dict != *state.dict || result.field_dict != *state.field_dict;
            if changed {
                state.dict = Arc::new(result.dict.clone());
                state.field_dict = Arc::new(result.field_dict.clone());
                state.dict_version += 1;
            }
            state.info = Some(result.info.clone());
            state.memory = result.memory.clone();
            changed
        };
        let mut ids: Vec<&i64> = result.memory.keys().collect();
        ids.sort();
        let memory: Map<String, Value> = ids.into_iter().map(|id| (id.to_string(), result.memory[id].to_json())).collect();
        let json = json!({
            "syncInfo": result.info.to_json(),
            "dict": dict_json(&result.dict),
            "fieldDict": dict_json(&result.field_dict),
            "memory": memory,
        });
        fs::write(&self.dict_file, json.to_string())?;
        Ok(Synced {
            info: result.info,
            changed,
            memory_ms: result.memory_ms,
        })
    }
}

fn in_anki(dict: &Dict, word: &str) -> bool {
    dict.contains_key(word)
        || japanese::is_kana_only(word)
            && (dict.contains_key(&japanese::to_hiragana(word)) || dict.contains_key(&japanese::to_katakana(word)))
}

fn dict_json(dict: &Dict) -> Value {
    Value::Object(
        dict.iter()
            .map(|(word, matches)| {
                (
                    word.clone(),
                    Value::Array(matches.iter().map(|m| json!([m.rule_id, m.note_id])).collect()),
                )
            })
            .collect(),
    )
}

/// Each note's memory; one that can't be read is left out
fn parse_memory(json: &Map<String, Value>) -> HashMap<i64, NoteMemory> {
    json.iter()
        .filter_map(|(id, m)| Some((id.parse().ok()?, NoteMemory::from_json(m)?)))
        .collect()
}

/// None where Kotlin's org.json throws
fn parse_dict(json: &Value) -> Option<Dict> {
    json.as_object()?
        .iter()
        .map(|(word, matches)| {
            let matches = matches
                .as_array()?
                .iter()
                .map(|m| {
                    let m = m.as_array()?;
                    Some(RuleNote {
                        rule_id: m.first()?.as_str()?.to_string(),
                        note_id: get_int(m.get(1)?)?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some((word.clone(), matches))
        })
        .collect()
}

#[cfg(test)]
#[path = "known_words_file_tests.rs"]
mod tests;
