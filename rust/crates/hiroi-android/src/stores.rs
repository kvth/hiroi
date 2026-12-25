//! The lookup history and the comments on words (core's LookupHistory and WordComments,
//! crate::app's) as the stats page, the marks and settings files use them. Kotlin's side is
//! stats/RustHistory.kt.

use hiroi_core::stats::lookup_history::{self, LocalDate, LookupHistory, PeriodStats, WordStats, Zone, now_millis};
use hiroi_core::stats::word_comments::{self, WordComments};
use jni::objects::{JClass, JString};
use jni::{Env, EnvUnowned};
use serde_json::{Value, json};

use crate::{Error, Thrown};

fn failed(e: impl ToString) -> Error {
    Error::Failed(e.to_string())
}

fn period_json(p: &PeriodStats) -> Value {
    json!({ "lookups": p.lookups, "words": p.words, "cards": p.cards })
}

/// Kotlin's `WordStats`, by its fields' names
fn word_json(w: &WordStats) -> Value {
    json!({ "word": w.word, "reading": w.reading, "lookups": w.lookups, "first": w.first, "last": w.last, "cards": w.cards })
}

/// Does what `kind` says with `args`; its answer as text (JSON for most), None for none. `zone`
/// is the phone's, for the periods.
/// - "period" `days` ("" for all): `{lookups, words, cards}` up to today
/// - "words": every word's stats, most looked up first; "lookedUpAtLeast" `min`: the words (no cards) looked up that often
/// - "clear"; "text": the history's file; "merge" `text`: how many lookups and cards were new
/// - "comments": the comments' file; "mergeComments" `json` (a file's): how many were new or changed
/// - "summary" `{comments, lookups}` (a settings file's): `{comments, lookups, words, cards}` in them; an error if its comments aren't JSON
pub(crate) fn run(history: &LookupHistory, comments: &WordComments, zone: &Zone, kind: &str, args: &str) -> Result<Option<String>, Error> {
    Ok(Some(match kind {
        "period" => {
            let days = if args.is_empty() {
                None
            } else {
                Some(args.parse::<i32>().map_err(failed)?)
            };
            period_json(&history.period(days, LocalDate::of_millis(now_millis(), zone), zone)).to_string()
        }
        "words" => Value::Array(history.words().iter().map(word_json).collect()).to_string(),
        "lookedUpAtLeast" => {
            let words: Vec<String> = history.looked_up_at_least(args.parse().map_err(failed)?).into_keys().collect();
            json!(words).to_string()
        }
        "clear" => {
            history.clear();
            return Ok(None);
        }
        "text" => history.text(),
        "merge" => history.merge(args).to_string(),
        "comments" => comments.json(),
        "mergeComments" => comments.merge(&word_comments::parse(args).map_err(failed)?).to_string(),
        "summary" => {
            let v: Value = serde_json::from_str(args).map_err(failed)?;
            // Comments that aren't JSON make the file unreadable, as Kotlin's WordComments.parse
            let count = match v["comments"].as_str() {
                Some(json) => word_comments::parse(json).map_err(failed)?.len(),
                None => 0,
            };
            let p = lookup_history::summary(v["lookups"].as_str().unwrap_or_default());
            json!({ "comments": count, "lookups": p.lookups, "words": p.words, "cards": p.cards }).to_string()
        }
        _ => return Err(failed(format!("no such call: {kind}"))),
    }))
}

/// `HiroiNative.storeRun(kind, args)`: [run] on the app's history and comments; its answer or null
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_storeRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args = args.try_to_string(env)?;
        let app = crate::app::app()?;
        match run(&app.history, &app.comments, &crate::zone(), &kind, &args)? {
            Some(answer) => Ok(JString::from_str(env, answer)?),
            None => Ok(JString::null()),
        }
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "stores_tests.rs"]
mod tests;
