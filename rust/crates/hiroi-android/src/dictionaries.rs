//! The dictionaries' list as the dictionary page, profiles and settings files change it (core's
//! DictionaryDb, crate::app's): switches, order, delete, details, each profile's order, and
//! collections. Kotlin's side is dictionary/RustDictionaries.kt.

use std::io::{self, Read, Write};

use hiroi_core::dictionary::dictionary_db::DictionaryDb;
use hiroi_core::dictionary::dictionary_file::DictionaryFacts;
use hiroi_core::settings::settings_backup::DictionaryState;
use jni::objects::{JClass, JObject, JString};
use jni::{Env, EnvUnowned};
use serde_json::{Value, json};

use crate::bridge::{Bridge, KotlinBridge, ask};
use crate::outcome::dictionary_info_json;
use crate::{Error, Thrown};

fn failed(e: impl ToString) -> Error {
    Error::Failed(e.to_string())
}

fn parse(args: &str) -> Result<Value, Error> {
    serde_json::from_str(args).map_err(failed)
}

fn number(args: &str) -> Result<i64, Error> {
    args.trim().parse().map_err(failed)
}

/// Does what `kind` says with `args` (a number, a title, or JSON); its answer as text (JSON for
/// most), None for none:
/// - "list": the dictionaries (as [dictionary_info_json]) in the order of profile `args`, or of
///   the profile in use for ""; "enabled": those turned on
/// - "setEnabled" `[id, enabled]`, "move" `[id, by]`, "moveTo" `[id, to]`, "delete" `id`
/// - "problems": the dictionaries that can't be used, wholly or in part ([problems_json]): their files
///   opened if they weren't yet
/// - "facts" `id`: what its file says ([facts_json]) or null; "summary" `id`: its index.json as stored, or none
/// - "detectedKinds", "languageTabs" `enabledOnly`: `{title: kind's id}`, `{title: tab}`
/// - "frequencyAscending" `title`: true, false, or none if it can't tell
/// - "copyProfile" `[from, to]`, "removeProfile" `id`
/// - "applyOrder" `{profile, states: [[title, enabled]…]}`: the titles it names that aren't here
pub(crate) fn run(db: &DictionaryDb, kind: &str, args: &str) -> Result<Option<String>, Error> {
    let list = |all: Vec<_>| Some(Value::Array(all.iter().map(dictionary_info_json).collect()).to_string());
    let pair = || -> Result<(i64, Value), Error> {
        let v = parse(args)?;
        let id = v.get(0).and_then(Value::as_i64).ok_or_else(|| failed(format!("{kind}: no id")))?;
        Ok((id, v.get(1).cloned().unwrap_or_default()))
    };
    let int = |v: &Value| v.as_i64().map(|n| n as i32).ok_or_else(|| failed(format!("{kind}: not a number")));
    Ok(match kind {
        "list" if args.is_empty() => list(db.dictionaries()),
        "list" => list(db.dictionaries_of(number(args)? as i32)),
        "enabled" => list(db.enabled_dictionaries()),
        "setEnabled" => {
            let (id, enabled) = pair()?;
            db.set_enabled(id, enabled.as_bool().unwrap_or(true)).map_err(failed)?;
            None
        }
        "move" => {
            let (id, by) = pair()?;
            db.move_by(id, int(&by)?).map_err(failed)?;
            None
        }
        "moveTo" => {
            let (id, to) = pair()?;
            db.move_to(id, int(&to)?).map_err(failed)?;
            None
        }
        "delete" => {
            db.delete(number(args)?).map_err(failed)?;
            None
        }
        "problems" => Some(problems_json(db).to_string()),
        "facts" => Some(db.facts(number(args)?).as_ref().map_or(Value::Null, facts_json).to_string()),
        "summary" => db.summary(number(args)?),
        "detectedKinds" => {
            let kinds = db.detected_kinds(args != "false");
            Some(Value::Object(kinds.into_iter().map(|(title, kind)| (title, json!(kind.id()))).collect()).to_string())
        }
        "languageTabs" => {
            let tabs = db.language_tabs(args != "false");
            Some(Value::Object(tabs.into_iter().map(|(title, tab)| (title, json!(tab))).collect()).to_string())
        }
        "frequencyAscending" => db.frequency_ascending(args).map(|it| it.to_string()),
        "copyProfile" => {
            let (from, to) = pair()?;
            db.copy_profile(from as i32, int(&to)?).map_err(failed)?;
            None
        }
        "removeProfile" => {
            db.remove_profile(number(args)? as i32).map_err(failed)?;
            None
        }
        "applyOrder" => {
            let v = parse(args)?;
            let states: Vec<DictionaryState> = v["states"]
                .as_array()
                .map(|all| {
                    all.iter()
                        .filter_map(|s| {
                            Some(DictionaryState {
                                title: s.get(0)?.as_str()?.to_string(),
                                enabled: s.get(1)?.as_bool()?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let missing = db.apply_order(&states, int(&v["profile"])?).map_err(failed)?;
            Some(json!(missing).to_string())
        }
        _ => return Err(failed(format!("no such call: {kind}"))),
    })
}

/// DictionaryDb::problems as `[{id, kind, reason}…]` in the list's order: kind "unopenable" (its file
/// can't be opened, so lookups leave it out) or "damaged" (a lookup found it so; what doesn't read
/// is left out), reason the file's error
pub(crate) fn problems_json(db: &DictionaryDb) -> Value {
    Value::Array(db.problems().iter().map(|(id, problem)| json!({"id": id, "kind": problem.kind(), "reason": problem.reason()})).collect())
}

/// Kotlin's `DictionaryFacts`, by its fields' names
pub(crate) fn facts_json(facts: &DictionaryFacts) -> Value {
    json!({
        "title": facts.title,
        "revision": facts.revision,
        "frequencyMode": facts.frequency_mode,
        "index": facts.index,
        "styles": facts.styles,
        "terms": facts.terms,
        "meta": facts.meta,
        "kanji": facts.kanji,
        "frequencies": facts.frequencies,
        "images": facts.images,
        "forms": facts.forms,
        "kanjiMeta": facts.kanji_meta,
        "tags": facts.tags,
    })
}

/// What a collection is written to, Kotlin's OutputStream: "write" gets each piece
struct BridgeWriter<'a>(&'a dyn Bridge);

impl Write for BridgeWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.send("write", "", buf).map_err(io::Error::other)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What a collection is read from, Kotlin's InputStream: "read" `n` answers up to n bytes, none at its end
pub(crate) struct BridgeReader<'a>(pub &'a dyn Bridge);

impl Read for BridgeReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let piece = self
            .0
            .bytes("read", &buf.len().to_string())
            .map_err(io::Error::other)?
            .unwrap_or_default();
        let n = piece.len().min(buf.len());
        buf[..n].copy_from_slice(&piece[..n]);
        Ok(n)
    }
}

/// How much of a collection crosses to or from Kotlin at a time
const PIECE: usize = 1 << 20;

/// A collection written ("export") to or read ("import") from `stream`, which is told "progress"
/// (`[done, total]` dictionaries written; `[read]` bytes read); how many were written, or
/// `{added, skipped}` (titles)
pub(crate) fn collection(db: &DictionaryDb, kind: &str, stream: &dyn Bridge) -> Result<String, Error> {
    match kind {
        "export" => {
            let mut out = io::BufWriter::with_capacity(PIECE, BridgeWriter(stream));
            let count = db
                .export_collection(&mut out, &mut |done, total| {
                    ask(stream, "progress", &json!([done, total]).to_string());
                })
                .map_err(failed)?;
            out.flush().map_err(failed)?;
            Ok(count.to_string())
        }
        "import" => {
            let input = io::BufReader::with_capacity(PIECE, BridgeReader(stream));
            let result = db
                .import_collection(input, &mut |read| {
                    ask(stream, "progress", &json!([read]).to_string());
                })
                .map_err(failed)?;
            Ok(json!({ "added": result.added, "skipped": result.skipped }).to_string())
        }
        _ => Err(failed(format!("no such collection work: {kind}"))),
    }
}

/// `HiroiNative.dictionaryRun(kind, args)`: [run] on the app's dictionaries; its answer or null
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_dictionaryRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args = args.try_to_string(env)?;
        match run(&crate::app::app()?.db, &kind, &args)? {
            Some(answer) => Ok(JString::from_str(env, answer)?),
            None => Ok(JString::null()),
        }
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.dictionaryCollection(kind, stream)`: [collection]. Blocks: call it off the main thread.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_dictionaryCollection<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    stream: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let stream = KotlinBridge::new(env, &stream)?.ok_or_else(|| failed("no stream"))?;
        let answer = collection(&crate::app::app()?.db, &kind, &*stream)?;
        Ok(JString::from_str(env, answer)?)
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "dictionaries_tests.rs"]
mod tests;
