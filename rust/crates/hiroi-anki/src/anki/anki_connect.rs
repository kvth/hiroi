//! Port of the Kotlin core's `anki/AnkiConnect.kt`.
//!
//! Kotlin's `transport: (String) -> String` is the async [Transport] trait; its HTTP POST is
//! [HttpTransport] with the `net` feature.

use std::future::Future;
use std::io;

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use super::anki_backend::{AnkiBackend, NewNote, Note};
use crate::org_json::{coerce_bool, coerce_int, opt_string};

/// AnkiConnect's own error (its answer's "error"), inside the `io::Error` it gives, as Kotlin's
/// `AnkiException : IOException`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnkiException(pub String);

impl std::fmt::Display for AnkiException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AnkiException {}

impl AnkiException {
    pub fn into_io(self) -> io::Error {
        io::Error::other(self)
    }

    /// Whether `error` is an AnkiException (Kotlin's `catch (e: AnkiException)`)
    pub fn is(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|e| e.is::<AnkiException>())
    }
}

/// Sends a request body to AnkiConnect and gives its answer's body; tests replace it.
pub trait Transport: Send + Sync {
    fn send(&self, body: String) -> impl Future<Output = io::Result<String>> + Send;
}

/// A function answering at once, as Kotlin's tests' lambdas
impl<F: Fn(&str) -> String + Send + Sync> Transport for F {
    async fn send(&self, body: String) -> io::Result<String> {
        Ok(self(&body))
    }
}

/// Syncs give AnkiDroid longer for big searches than a lookup waits: the default time to answer,
/// which is also the time to connect
pub const TIMEOUT: std::time::Duration = std::time::Duration::from_millis(3000);

/// POSTs each request as JSON to AnkiConnect's URL (http://localhost:8765 for desktop Anki)
#[cfg(feature = "net")]
#[derive(Debug, Clone)]
pub struct HttpTransport {
    client: reqwest::Client,
    url: String,
}

/// One request at a time: AnkiConnect Android hands each straight to AnkiDroid, and a sync of the
/// marks and a lookup may ask at once.
#[cfg(feature = "net")]
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(feature = "net")]
impl HttpTransport {
    /// `timeout`: how long an answer may take (Kotlin's `timeoutMs`, [TIMEOUT] by default)
    pub fn new(url: &str, timeout: std::time::Duration) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(TIMEOUT)
            .read_timeout(timeout)
            .build()
            .expect("an HTTP client");
        HttpTransport { client, url: url.into() }
    }
}

#[cfg(feature = "net")]
impl Transport for HttpTransport {
    async fn send(&self, body: String) -> io::Result<String> {
        let _one = LOCK.lock().await;
        let response = self
            .client
            .post(&self.url)
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(io::Error::other)?;
        // HttpURLConnection's inputStream throws for an error status
        let response = response.error_for_status().map_err(io::Error::other)?;
        response.text().await.map_err(io::Error::other)
    }
}

/// Minimal AnkiConnect client (https://foosoft.net/projects/anki-connect/), limited to actions
/// AnkiConnect Android supports as well (but the note type's Styling, which it lacks).
pub struct AnkiConnect<T> {
    api_key: Option<String>,
    transport: T,
}

#[cfg(feature = "net")]
impl AnkiConnect<HttpTransport> {
    /// AnkiConnect at `url`; `timeout` as [HttpTransport::new]
    pub fn new(url: &str, api_key: Option<&str>, timeout: std::time::Duration) -> Self {
        AnkiConnect {
            api_key: api_key.map(str::to_string),
            transport: HttpTransport::new(url, timeout),
        }
    }
}

fn invalid(what: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// A list of strings (org.json's `getString` of each)
fn strings(value: Option<Value>) -> io::Result<Vec<String>> {
    match value {
        Some(Value::Array(a)) => a
            .into_iter()
            .map(|v| v.as_str().map(str::to_string).ok_or_else(|| invalid(format!("{v} isn't text"))))
            .collect(),
        other => Err(invalid(format!("{other:?} isn't a list"))),
    }
}

/// org.json's `getLong`
fn long(value: &Value) -> io::Result<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or_else(|| invalid(format!("{value} isn't a number")))
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

impl<T: Transport> AnkiConnect<T> {
    pub fn with_transport(api_key: Option<&str>, transport: T) -> Self {
        AnkiConnect {
            api_key: api_key.map(str::to_string),
            transport,
        }
    }

    /// The answer's result, None if it has none
    async fn request(&self, action: &str, params: Value) -> io::Result<Option<Value>> {
        let mut body = Map::new();
        body.insert("action".into(), action.into());
        body.insert("version".into(), 6.into());
        body.insert("params".into(), params);
        if let Some(key) = self.api_key.as_deref().filter(|k| !k.is_empty()) {
            body.insert("key".into(), key.into());
        }
        let answer = self.transport.send(Value::Object(body).to_string()).await?;
        let mut response: Map<String, Value> = serde_json::from_str(&answer).map_err(invalid)?;
        match response.get("error") {
            None | Some(Value::Null) => Ok(response.remove("result")),
            Some(Value::String(error)) => Err(AnkiException(error.clone()).into_io()),
            Some(other) => Err(AnkiException(other.to_string()).into_io()),
        }
    }

    /// Desktop Anki's actions that AnkiConnect Android lacks: there, nothing happens
    fn unless_unsupported(result: io::Result<()>) -> io::Result<()> {
        match result {
            Err(e) if AnkiException::is(&e) => Ok(()),
            other => other,
        }
    }
}

/// addNote's note object.
fn note_json(note: &NewNote) -> Value {
    json!({
        "deckName": note.deck,
        "modelName": note.model,
        "fields": note.fields.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect::<Map<_, _>>(),
        "tags": note.tags,
        "options": {
            "allowDuplicate": note.allow_duplicate,
            "duplicateScope": note.duplicate_scope,
            "duplicateScopeOptions": {
                "deckName": note.scope_deck,
                "checkChildren": note.check_children,
                "checkAllModels": note.check_all_models,
            },
        },
    })
}

impl<T: Transport> AnkiBackend for AnkiConnect<T> {
    async fn deck_names(&self) -> io::Result<Vec<String>> {
        Ok(sorted(strings(self.request("deckNames", json!({})).await?)?))
    }

    async fn model_names(&self) -> io::Result<Vec<String>> {
        Ok(sorted(strings(self.request("modelNames", json!({})).await?)?))
    }

    async fn model_field_names(&self, model: &str) -> io::Result<Vec<String>> {
        strings(self.request("modelFieldNames", json!({"modelName": model})).await?)
    }

    async fn can_add_notes(&self, notes: &[NewNote]) -> io::Result<Vec<bool>> {
        if notes.is_empty() {
            return Ok(Vec::new());
        }
        let params = json!({"notes": notes.iter().map(note_json).collect::<Vec<_>>()});
        let Some(Value::Array(result)) = self.request("canAddNotes", params).await? else {
            return Err(invalid("canAddNotes didn't answer a list"));
        };
        Ok((0..notes.len()).map(|i| coerce_bool(result.get(i), false)).collect())
    }

    async fn update_note_fields(&self, id: i64, fields: &IndexMap<String, String>) -> io::Result<()> {
        let fields: Map<String, Value> = fields.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
        self.request("updateNoteFields", json!({"note": {"id": id, "fields": fields}}))
            .await?;
        Ok(())
    }

    async fn replace_note_tags(&self, id: i64, tags: &[String]) -> io::Result<()> {
        Self::unless_unsupported(self.request("updateNoteTags", json!({"note": id, "tags": tags})).await.map(|_| ()))
    }

    /// changeDeck makes the deck if it isn't there
    async fn change_deck(&self, id: i64, deck: &str) -> io::Result<()> {
        let result = async {
            if let Some(Value::Array(cards)) = self.request("findCards", json!({"query": format!("nid:{id}")})).await?
                && !cards.is_empty()
            {
                self.request("changeDeck", json!({"cards": cards, "deck": deck})).await?;
            }
            Ok(())
        };
        Self::unless_unsupported(result.await)
    }

    async fn add_note(&self, note: &NewNote) -> io::Result<i64> {
        match self.request("addNote", json!({"note": note_json(note)})).await? {
            Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).ok_or_else(|| invalid(&n)),
            other => Err(invalid(format!("addNote answered {other:?}"))),
        }
    }

    /// AnkiConnect Android appends a number to the name.
    async fn store_media_file(&self, name: &str, data: &[u8]) -> io::Result<String> {
        let result = self
            .request("storeMediaFile", json!({"filename": name, "data": base64(data)}))
            .await?;
        Ok(match result {
            None | Some(Value::Null) => name.to_string(),
            Some(Value::String(s)) if s == "null" => name.to_string(),
            Some(Value::String(s)) => s,
            Some(other) => other.to_string(),
        })
    }

    async fn find_notes(&self, query: &str) -> io::Result<Vec<i64>> {
        match self.request("findNotes", json!({"query": query})).await? {
            Some(Value::Array(ids)) => ids.iter().map(long).collect(),
            other => Err(invalid(format!("findNotes answered {other:?}"))),
        }
    }

    async fn notes_info_in_batches(&self, ids: &[i64], batch: usize) -> io::Result<Vec<Note>> {
        let mut all = Vec::new();
        for chunk in ids.chunks(batch.max(1)) {
            let Some(Value::Array(notes)) = self.request("notesInfo", json!({"notes": chunk})).await? else {
                return Err(invalid("notesInfo didn't answer a list"));
            };
            for note in &notes {
                let Some(Value::Object(fields)) = note.get("fields") else {
                    return Err(invalid("a note without fields"));
                };
                let mut names: Vec<(&String, &Value)> = fields.iter().collect();
                if names.iter().any(|(_, f)| !f.is_object()) {
                    return Err(invalid("a field isn't an object"));
                }
                names.sort_by_key(|(_, f)| coerce_int(f.get("order"), 0));
                all.push(Note {
                    id: long(note.get("noteId").ok_or_else(|| invalid("a note without noteId"))?)?,
                    fields: names.into_iter().map(|(name, f)| (name.clone(), opt_string(f, "value"))).collect(),
                    model_name: opt_string(note, "modelName"),
                    tags: match note.get("tags") {
                        Some(tags @ Value::Array(_)) => strings(Some(tags.clone()))?,
                        _ => Vec::new(),
                    },
                    mod_time: coerce_int(note.get("mod"), 0),
                });
            }
        }
        Ok(all)
    }

    /// None where AnkiConnect lacks notesModTime (AnkiConnect Android, old versions).
    async fn notes_mod_time(&self, ids: &[i64]) -> io::Result<Option<IndexMap<i64, i64>>> {
        let mut all = IndexMap::new();
        for chunk in ids.chunks(1000) {
            let mods = match self.request("notesModTime", json!({"notes": chunk})).await {
                Ok(Some(Value::Array(mods))) => mods,
                Ok(other) => return Err(invalid(format!("notesModTime answered {other:?}"))),
                Err(e) if AnkiException::is(&e) => return Ok(None),
                Err(e) => return Err(e),
            };
            for m in &mods {
                let get = |key: &str| m.get(key).ok_or_else(|| invalid(format!("no {key}"))).and_then(long);
                all.insert(get("noteId")?, get("mod")?);
            }
        }
        Ok(Some(all))
    }

    /// On the computer, for desktop Anki.
    async fn gui_browse(&self, query: &str) -> io::Result<()> {
        self.request("guiBrowse", json!({"query": query})).await?;
        Ok(())
    }

    async fn model_styling(&self, model: &str) -> io::Result<String> {
        match self.request("modelStyling", json!({"modelName": model})).await? {
            Some(o @ Value::Object(_)) => Ok(opt_string(&o, "css")),
            other => Err(invalid(format!("modelStyling answered {other:?}"))),
        }
    }

    async fn update_model_styling(&self, model: &str, css: &str) -> io::Result<()> {
        self.request("updateModelStyling", json!({"model": {"name": model, "css": css}}))
            .await?;
        Ok(())
    }
}

/// Standard Base64 with padding (Java's `Base64.getEncoder()`)
pub fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "anki_connect_tests.rs"]
mod tests;
