//! Port of the Kotlin core's `marks/FieldScriptRunner.kt`.
//!
//! The user's field script (the body of a JavaScript function taking `note` and returning words)
//! as AnkiMark's sandbox runs it, for the platform's page with no network, file access or bridge
//! (a WebView on the phone, WebKitGTK on the desktop). The script's text is Kotlin's, with
//! org.json's escaping; the notes' keys are in insertion order (Android's org.json; the JVM's
//! orders them by hash).

use std::io;

use serde_json::{Map, Value, json};

use crate::anki::anki_backend::Note;
use crate::anki::anki_connect::AnkiException;
use crate::org_json::quote;
use crate::dictionary::yomitan;
use crate::marks::mark_sync::ScriptResult;

/// A script running `code` on each of `notes` that ends in its answer, for [results]
pub fn script(code: &str, notes: &[Note]) -> String {
    format!(
        "(function () {{\n\"use strict\";\n{RUNNER}\nreturn run({}, {});\n}})()",
        quote(code),
        notes_json(notes)
    )
}

fn invalid(what: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

fn string(v: Option<&Value>, what: &str) -> io::Result<String> {
    v.and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid(format!("{what} is not a string")))
}

/// One result per note from [script]'s answer as JSON; an error if the code didn't compile
/// ([AnkiException]) or there's no answer
pub fn results(answer: Option<&str>) -> io::Result<Vec<ScriptResult>> {
    let Some(answer) = answer.filter(|a| *a != "null") else {
        return Err(AnkiException("No answer from the field script.".into()).into_io());
    };
    let reply: Value = serde_json::from_str(answer).map_err(invalid)?;
    let reply = reply.as_object().ok_or_else(|| invalid("the answer is not a JSONObject"))?;
    if reply.contains_key("error") {
        return Err(AnkiException(string(reply.get("error"), "error")?).into_io());
    }
    let results = reply
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("no results"))?;
    results
        .iter()
        .map(|r| {
            let r = r.as_object().ok_or_else(|| invalid("a result is not a JSONObject"))?;
            if r.contains_key("error") {
                Ok(ScriptResult::error(&string(r.get("error"), "error")?))
            } else {
                let words = r.get("words").and_then(Value::as_array).ok_or_else(|| invalid("no words"))?;
                Ok(ScriptResult::words(
                    words.iter().map(|w| string(Some(w), "a word")).collect::<io::Result<_>>()?,
                ))
            }
        })
        .collect()
}

// As ankimark/sandbox.js: one { words } or { error } per note, or { error } if the code doesn't compile.
const RUNNER: &str = r#"
function wordList(value) {
  if (value == null) return [];
  if (typeof value === "string") return [value];
  if (Array.isArray(value) && value.every((v) => typeof v === "string")) return value;
  throw new TypeError("must return an array of strings");
}
function run(code, notes) {
  let fn;
  try {
    fn = new Function("note", code);
  } catch (err) {
    return { error: (err && err.name || "Error") + ": " + (err && err.message || err) };
  }
  return {
    results: notes.map((note) => {
      try {
        return { words: wordList(fn(note)) };
      } catch (err) {
        return { error: String(err && err.message !== undefined ? err.message : err) };
      }
    }),
  };
}"#;

/// The notes as the script sees them: { noteId, modelName, tags, fields: { name: html } }.
pub fn notes_json(notes: &[Note]) -> String {
    let notes: Vec<Value> = notes
        .iter()
        .map(|note| {
            let fields: Map<String, Value> = note.fields.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect();
            json!({"noteId": note.id, "modelName": note.model_name, "tags": note.tags, "fields": fields})
        })
        .collect();
    let mut out = String::new();
    yomitan::write_json(&Value::Array(notes), &mut out);
    out
}

#[cfg(test)]
#[path = "field_script_runner_tests.rs"]
mod tests;
