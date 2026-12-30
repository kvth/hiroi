//! The marks: each settings profile's words from Anki in a KnownWordsFile (files/marks*.json and
//! files/marks-notes*.json, as the Kotlin app kept them), the matcher made from them, their syncs
//! with Anki (through Kotlin's AnkiBridge, the field script in Kotlin's WebView), the results' rule
//! of a word or kanji (the session's host), and the kanji page, coloured by the deck's kanji.
//! Kotlin's side is marks/RustMarks.kt; it runs the syncs on a thread of its own and tells its
//! screens when the words changed.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use hiroi_core::anki::anki_backend::{AnkiBackend, Note};
use hiroi_core::anki::anki_settings::AnkiSettings;
use hiroi_core::japanese::kanji_lists::{kanji_levels, radicals};
use hiroi_core::japanese::kanji_strokes::KanjiStrokes;
use hiroi_core::kanji_page::{KanjiPage, Rules};
use hiroi_core::marks::field_script_runner;
use hiroi_core::marks::known_words_file::KnownWordsFile;
use hiroi_core::marks::mark_settings::MarkSettings;
use hiroi_core::marks::mark_sync::{Config, MarkSync, RuleNote, ScriptResult, ScriptRunner, note_words};
use hiroi_core::marks::word_matcher::{WordMatcher, note_words::extract_words};
use hiroi_core::results_html::{Colors, WordRule};
use hiroi_core::settings::kanji_page_settings::KanjiPageSettings;
use hiroi_core::settings::key_value_store::KeyValueStore;
use hiroi_core::settings::profiles;
use hiroi_core::stats::lookup_history::LookupHistory;
use hiroi_core::text_index::Utf16Indices;
use indexmap::{IndexMap, IndexSet};
use jni::objects::{JClass, JObject, JString};
use jni::sys::jint;
use jni::{Env, EnvUnowned};
use serde_json::{Value, json};

use crate::adapters::Store;
use crate::bridge::{Bridge, KotlinBridge};
use crate::cards::KotlinAnki;
use crate::{Error, Thrown};

fn failed(e: impl ToString) -> Error {
    Error::Failed(e.to_string())
}

/// A profile's marks and Anki settings (the stores MarkSettings reads)
#[derive(Clone)]
pub(crate) struct MarkStores {
    pub marks: Arc<dyn KeyValueStore>,
    pub anki: Arc<dyn KeyValueStore>,
}

impl MarkStores {
    pub fn settings(&self) -> MarkSettings<'_> {
        MarkSettings::new(&*self.marks, AnkiSettings::new(&*self.anki))
    }
}

/// Each profile's words, by the files' folder and the profile
static FILES: LazyLock<Mutex<HashMap<(PathBuf, i32), Arc<KnownWordsFile>>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Profile `profile`'s words, its files in `files` (the app's files folder)
pub(crate) fn file_of(files: &Path, profile: i32) -> Arc<KnownWordsFile> {
    lock(&FILES)
        .entry((files.to_path_buf(), profile))
        .or_insert_with(|| {
            Arc::new(KnownWordsFile::new(
                files.join(format!("{}.json", profiles::file("marks", profile))),
                files.join(format!("{}.json", profiles::file("marks-notes", profile))),
            ))
        })
        .clone()
}

/// Profile `to` given the words of profile `from` (a copy of it); `to`'s words read again
fn copy(files: &Path, from: i32, to: i32) -> io::Result<()> {
    for name in ["marks", "marks-notes"] {
        let source = files.join(format!("{}.json", profiles::file(name, from)));
        if source.exists() {
            std::fs::copy(&source, files.join(format!("{}.json", profiles::file(name, to))))?;
        }
    }
    lock(&FILES).remove(&(files.to_path_buf(), to));
    Ok(())
}

/// Profile `profile`'s words forgotten (it was removed)
fn remove(files: &Path, profile: i32) {
    lock(&FILES).remove(&(files.to_path_buf(), profile));
    for name in ["marks", "marks-notes"] {
        let _ = std::fs::remove_file(files.join(format!("{}.json", profiles::file(name, profile))));
    }
}

/// The matcher for the enabled rules and the looked-up mark (the words looked up often, from the
/// history); None if there's nothing to mark
pub(crate) fn matcher(file: &KnownWordsFile, settings: &MarkSettings<'_>, history: &LookupHistory) -> Option<Arc<WordMatcher<RuleNote>>> {
    let looked_up: Vec<String> = if settings.looked_up() {
        history.looked_up_at_least(settings.looked_up_min()).into_keys().collect()
    } else {
        Vec::new()
    };
    file.matcher(settings, &looked_up)
}

/// A word's rule for the results' Anki tag and the word in short; None with marking off
pub(crate) fn word_rule(file: &KnownWordsFile, settings: &MarkSettings<'_>, word: &str) -> Option<WordRule> {
    if !settings.enabled() {
        return None;
    }
    let found = file.rule(settings, word)?;
    Some(WordRule {
        note: Some(found.spelling.clone()).filter(|it| it != word && found.form_of.is_none()),
        memory: found.memory.filter(|_| settings.memory_levels()),
        form_of: found.form_of.clone(),
        ..WordRule::new(found.rule.name.clone(), found.rule.argb(), found.rule.query.clone())
    })
}

/// The rule (name and colour) of the first of your words with `kanji`, for its card
pub(crate) fn kanji_rule(file: &KnownWordsFile, settings: &MarkSettings<'_>, kanji: &str) -> Option<(String, i32)> {
    let rule = file.deck_kanji(settings)?.rule(kanji)?.to_owned();
    settings
        .rules()
        .into_iter()
        .find(|it| it.id == rule && it.enabled)
        .map(|it| (it.name.clone(), it.argb()))
}

/// Your words with `kanji`, each in its rule's colour, for its card
pub(crate) fn deck_words(file: &KnownWordsFile, settings: &MarkSettings<'_>, kanji: &str) -> Vec<(String, i32)> {
    let Some(deck) = file.deck_kanji(settings) else { return Vec::new() };
    let colors = settings.mark_colors();
    deck.words(kanji)
        .iter()
        .filter_map(|word| colors.get(&word.rule).map(|color| (word.word.clone(), *color)))
        .collect()
}

/// Does what `kind` says with `args`; its answer as JSON, None for none:
/// - "syncInfo": the last sync's (SyncInfo's JSON), or none if it never synced
/// - "inAnki" (`[word…]`): whether each is among the words from Anki (either kana for a kana word)
/// - "find" (`[text…]`): the marks in each, `[[start, end, word, ruleId, noteId]…]` (UTF-16), or
///   none if there's nothing to mark
/// - "signature": what the settings a sync reads come to now, to tell from the last sync's
///   whether they changed since (as the sync writes it, so the same text for the same settings)
/// - "copy" `[from, to]`, "remove" `profile`: the profiles' words copied, forgotten
pub(crate) fn run(
    files: &Path,
    profile: i32,
    stores: &MarkStores,
    history: &LookupHistory,
    kind: &str,
    args: &Value,
) -> Result<Option<Value>, Error> {
    let file = file_of(files, profile);
    let settings = stores.settings();
    Ok(match kind {
        "syncInfo" => file.sync_info().map(|info| info.to_json()),
        "signature" => Some(json!(settings.sync_signature())),
        "inAnki" => Some(Value::Array(
            args.as_array()
                .map(|words| {
                    words
                        .iter()
                        .map(|w| Value::Bool(file.in_anki(w.as_str().unwrap_or_default())))
                        .collect()
                })
                .unwrap_or_default(),
        )),
        "find" => matcher(&file, &settings, history).map(|matcher| {
            let texts = args.as_array().cloned().unwrap_or_default();
            Value::Array(
                texts
                    .iter()
                    .map(|text| {
                        let text = text.as_str().unwrap_or_default();
                        let at = Utf16Indices::new(text);
                        Value::Array(
                            matcher
                                .find(text)
                                .iter()
                                .map(|m| {
                                    let r = at.range_to_utf16(m.start..m.end);
                                    json!([r.start, r.end, m.word, m.entry.rule_id, m.entry.note_id])
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            )
        }),
        "copy" => {
            let (from, to) = (args[0].as_i64().unwrap_or(0) as i32, args[1].as_i64().unwrap_or(0) as i32);
            copy(files, from, to).map_err(failed)?;
            None
        }
        "remove" => {
            remove(files, args.as_i64().unwrap_or(0) as i32);
            None
        }
        _ => return Err(failed(format!("no such call: {kind}"))),
    })
}

/// The field script in Kotlin's WebView ("fieldScript": the script field_script_runner makes, its
/// answer as the WebView gives it); an error is each note's
struct KotlinScript(Arc<dyn Bridge>);

impl ScriptRunner for KotlinScript {
    async fn run(&self, code: &str, notes: &[Note]) -> Vec<ScriptResult> {
        let script = field_script_runner::script(code, notes);
        let bridge = self.0.clone();
        let answer = crate::runtime()
            .spawn_blocking(move || bridge.call("fieldScript", &script))
            .await
            .map_err(|e| e.to_string())
            .and_then(|it| it);
        let results = answer.and_then(|it| field_script_runner::results(it.as_deref()).map_err(|e| e.to_string()));
        match results {
            Ok(results) => results,
            Err(error) => notes.iter().map(|_| ScriptResult::error(&error)).collect(),
        }
    }
}

/// What `kind` asks of Anki (`kotlin` answering "anki.<method>" as AnkiBridge does, and
/// "fieldScript"), with `args`:
/// - "sync": the profile's words synced, `{info, changed, memoryMs}`
/// - "checkRules": how many notes each rule's search finds, `{ruleId: count or {error}}`
/// - "testNotes" `query`: up to 5 of its notes, `[{id, fields: [word…], script: {words} or {error} or null}]`
pub(crate) async fn ask(
    file: &KnownWordsFile,
    stores: &MarkStores,
    kotlin: Arc<dyn Bridge>,
    kind: &str,
    args: &Value,
) -> io::Result<Value> {
    let anki = KotlinAnki(kotlin.clone());
    let script = KotlinScript(kotlin);
    let settings = stores.settings();
    match kind {
        "sync" => {
            let anki_settings = AnkiSettings::new(&*stores.anki);
            let config = Config {
                notes_batch: settings.notes_batch().max(1) as usize,
                memory: settings.memory_levels(),
                ..Config::new(
                    &settings.base_query(),
                    settings.rules(),
                    settings.fields(),
                    &settings.field_script(),
                    &anki_settings.source(),
                )
            };
            let synced = file.sync(&MarkSync::new(&anki, script), &config).await?;
            Ok(json!({ "info": synced.info.to_json(), "changed": synced.changed, "memoryMs": synced.memory_ms }))
        }
        "checkRules" => {
            let results = MarkSync::new(&anki, script)
                .check_rules(&settings.base_query(), &settings.rules())
                .await;
            Ok(Value::Object(
                results
                    .into_iter()
                    .map(|(id, result)| (id, result.map_or_else(|e| json!({ "error": e.to_string() }), |n| json!(n))))
                    .collect(),
            ))
        }
        "testNotes" => {
            let query = args.as_str().unwrap_or_default();
            let ids: Vec<i64> = anki.find_notes(query).await?.into_iter().take(5).collect();
            let notes = anki.notes_info_in_batches(&ids, 100).await?;
            let code = settings.field_script();
            let code = code.trim();
            let scripted = if code.is_empty() {
                Vec::new()
            } else {
                script.run(code, &notes).await
            };
            let fields = settings.fields();
            Ok(Value::Array(
                notes
                    .iter()
                    .enumerate()
                    .map(|(i, note)| {
                        let script = scripted.get(i).map_or(Value::Null, |r| match &r.error {
                            Some(error) => json!({ "error": error }),
                            None => {
                                let words: IndexSet<String> = r.words.iter().flatten().flat_map(|w| extract_words(w)).collect();
                                json!({ "words": words.into_iter().collect::<Vec<_>>() })
                            }
                        });
                        json!({ "id": note.id, "fields": note_words(note, &fields, &[]), "script": script })
                    })
                    .collect(),
            ))
        }
        _ => Err(io::Error::other(format!("no such request: {kind}"))),
    }
}

/// The kanji page (KanjiActivity's), coloured by profile's deck: what `kind` makes with `args`:
/// - "pages" `{colors: [text, secondary, accent, background]}`: `{grid, radicals}`, the two pages' HTML
/// - "commonWords" `{colors, kanji, words: [[word, reading]…]}`: the script showing them
/// - "update" `{colors, chosen: [glyph…], query}`: the script showing the radicals chosen and the kanji they find
/// - "radicalNames" `glyph`: its names, `[name…]` (null if there's no such radical)
/// - "practiceRules": the enabled rules, `[{id, name, color, kanji}]`, with how many kanji (whose
///   strokes are known) each colours
/// - "practiceSet" `{source, rules, level, kanji}`: kanji to practise writing, whose strokes are
///   known, `[{kanji, words: [word…]}]` with your words with each, the best known first: those of
///   your words in Anki coloured by one of `rules` (source "deck"), of JLPT level `level` ("jlpt",
///   5 for N5), of Kanken level `level` ("kanken", "10" to "1"), or `kanji` as they are ("list"); the commonest first, but for a list
pub(crate) fn kanji_page(
    file: &KnownWordsFile,
    stores: &MarkStores,
    kanji: &dyn KeyValueStore,
    kind: &str,
    args: &Value,
) -> Result<Value, Error> {
    let settings = stores.settings();
    let colors = || {
        let c = |i: usize| args["colors"].get(i).and_then(Value::as_str).unwrap_or_default().to_string();
        Colors::with_background(c(0), c(1), c(2), c(3))
    };
    let deck = file.deck_kanji(&settings);
    let rules = || {
        let enabled: Vec<_> = settings.rules().into_iter().filter(|it| it.enabled).collect();
        let names: IndexMap<String, String> = enabled.iter().map(|it| (it.id.clone(), it.name.clone())).collect();
        let colors: HashMap<String, i32> = settings
            .mark_colors()
            .into_iter()
            .filter(|(id, _)| enabled.iter().any(|it| it.id == *id))
            .collect();
        Rules {
            opacity: settings.opacity(),
            ..Rules::new(names, colors)
        }
    };
    let page_settings = KanjiPageSettings::new(kanji);
    let nicknames = || -> HashMap<String, Vec<String>> { page_settings.nicknames().into_iter().collect() };
    Ok(match kind {
        "pages" => {
            let deck_list: Vec<String> = deck.as_ref().map(|it| it.kanji().map(str::to_owned).collect()).unwrap_or_default();
            let page = KanjiPage::new(colors());
            let kanken = page_settings.kanken();
            let sections = if kanken { kanji_levels::kanken_sections(&deck_list) } else { kanji_levels::sections(&deck_list) };
            json!({
                "grid": page.grid(&sections, deck.as_deref(), &rules(), page_settings.list(), kanken),
                "radicals": page.radicals(radicals::all(), &nicknames()),
            })
        }
        "commonWords" => {
            let words: Vec<(String, String)> = args["words"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|w| Some((w.get(0)?.as_str()?.to_string(), w.get(1)?.as_str().unwrap_or_default().to_string())))
                        .collect()
                })
                .unwrap_or_default();
            json!(KanjiPage::new(colors()).common_words(args["kanji"].as_str().unwrap_or_default(), &words, deck.as_deref()))
        }
        "update" => {
            let chosen: IndexSet<String> = args["chosen"]
                .as_array()
                .map(|a| a.iter().filter_map(|g| g.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let search = radicals::search(&chosen);
            let query = args["query"].as_str().unwrap_or_default();
            let named = Some(query)
                .filter(|q| !q.trim().is_empty())
                .map(|q| radicals::named(q, &nicknames()));
            json!(KanjiPage::new(colors()).update(&chosen, &search.possible, named.as_ref(), &search.kanji, deck.as_deref(), &rules()))
        }
        "practiceRules" => {
            let strokes = KanjiStrokes::app();
            settings
                .rules()
                .into_iter()
                .filter(|it| it.enabled)
                .map(|it| {
                    let count = deck.as_ref().map_or(0, |d| d.kanji().filter(|k| strokes.has(k) && d.rule(k) == Some(it.id.as_str())).count());
                    json!({"id": it.id, "name": it.name, "color": it.argb(), "kanji": count})
                })
                .collect::<Vec<_>>()
                .into()
        }
        "practiceSet" => {
            let strokes = KanjiStrokes::app();
            let wanted: IndexSet<String> = args["rules"]
                .as_array()
                .map(|a| a.iter().filter_map(|r| r.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let kanji: Vec<String> = match args["source"].as_str().unwrap_or_default() {
                "deck" => {
                    let deck_list: Vec<String> = deck
                        .as_ref()
                        .map(|d| d.kanji().filter(|k| d.rule(k).is_some_and(|r| wanted.contains(r))).map(str::to_owned).collect())
                        .unwrap_or_default();
                    kanji_levels::by_frequency(&deck_list)
                }
                "jlpt" => {
                    let name = format!("N{}", args["level"].as_i64().unwrap_or(5));
                    kanji_levels::sections(&[] as &[&str]).into_iter().find(|s| s.name == name).map(|s| s.kanji).unwrap_or_default()
                }
                "kanken" => {
                    let name = kanji_levels::kanken_name(args["level"].as_str().unwrap_or("10"));
                    kanji_levels::kanken_sections(&[] as &[&str]).into_iter().find(|s| s.name == name).map(|s| s.kanji).unwrap_or_default()
                }
                _ => args["kanji"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|k| k.as_str().map(str::to_string)).collect::<IndexSet<_>>().into_iter().collect())
                    .unwrap_or_default(),
            };
            kanji
                .into_iter()
                .filter(|k| strokes.has(k))
                .map(|k| {
                    let words: Vec<&str> = deck.as_ref().map(|d| d.words(&k).iter().map(|w| w.word.as_str()).collect()).unwrap_or_default();
                    json!({"kanji": k, "words": words})
                })
                .collect::<Vec<_>>()
                .into()
        }
        "radicalNames" => {
            let glyph = args.as_str().unwrap_or_default();
            radicals::all()
                .iter()
                .find(|it| it.glyph == glyph)
                .map_or(Value::Null, |it| json!(it.names))
        }
        _ => return Err(failed(format!("no such page: {kind}"))),
    })
}

// ---- JNI --------------------------------------------------------------------------------------------

fn stores(env: &Env, marks: &JObject, anki: &JObject) -> Result<MarkStores, Error> {
    let bridge = |object: &JObject| -> Result<Arc<dyn Bridge>, Error> {
        let b: Arc<dyn Bridge> = KotlinBridge::new(env, object)?.ok_or_else(|| failed("no store"))?;
        Ok(b)
    };
    Ok(MarkStores {
        marks: Arc::new(Store(bridge(marks)?)),
        anki: Arc::new(Store(bridge(anki)?)),
    })
}

/// `HiroiNative.marksRun(kind, profile, marks, anki, args)`: [run] with profile `profile`'s stores
/// (`StoreBridge`s); its JSON or null
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_marksRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    profile: jint,
    marks: JObject<'local>,
    anki: JObject<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let stores = stores(env, &marks, &anki)?;
        let app = crate::app::app()?;
        match run(&app.files, profile, &stores, &app.history, &kind, &args)? {
            Some(answer) => Ok(JString::from_str(env, answer.to_string())?),
            None => Ok(JString::null()),
        }
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.marksAsk(kind, profile, marks, anki, kotlin, args)`: [ask], `kotlin` answering for
/// Anki and the field script; its JSON. Blocks: call it off the main thread.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_marksAsk<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    profile: jint,
    marks: JObject<'local>,
    anki: JObject<'local>,
    kotlin: JObject<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let stores = stores(env, &marks, &anki)?;
        let kotlin: Arc<dyn Bridge> = KotlinBridge::new(env, &kotlin)?.ok_or_else(|| failed("no bridge"))?;
        let file = file_of(&crate::app::app()?.files, profile);
        let answer = crate::runtime()
            .block_on(ask(&file, &stores, kotlin, &kind, &args))
            .map_err(failed)?;
        Ok(JString::from_str(env, answer.to_string())?)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.kanjiPage(kind, profile, marks, anki, kanji, args)`: [kanji_page], `kanji` the
/// kanji page's settings; its JSON
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_kanjiPage<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    profile: jint,
    marks: JObject<'local>,
    anki: JObject<'local>,
    kanji: JObject<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let stores = stores(env, &marks, &anki)?;
        let kanji: Arc<dyn Bridge> = KotlinBridge::new(env, &kanji)?.ok_or_else(|| failed("no store"))?;
        let file = file_of(&crate::app::app()?.files, profile);
        let answer = kanji_page(&file, &stores, &Store(kanji), &kind, &args)?;
        Ok(JString::from_str(env, answer.to_string())?)
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "marks_tests.rs"]
mod tests;
