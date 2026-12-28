//! Cards: core's CardCreator with Anki through Kotlin ([KotlinAnki]: AnkiDroid's API or
//! AnkiConnect, whichever the Anki settings choose, the app's AnkiBackend), Yomitan's templates in
//! Kotlin's hidden WebView ([KotlinTemplates]: AnkiTemplates.call), the screenshots as Kotlin has
//! them ([screenshots]) and the card's dialog (CardEditDialog: [card_editing_json], [card_edits]).
//! All of it goes through the session's host bridge: Anki's methods as "anki.<name>".

use std::io;
use std::sync::Arc;

use hiroi_core::anki::anki_backend::{AnkiBackend, NewNote, Note};
use hiroi_core::anki::anki_settings::AnkiSettings;
use hiroi_core::anki::card_creator::{CardCreator, CardSentence, Screenshot, ScreenshotBox, Screenshots};
use hiroi_core::anki::card_edits::{CardEditing, CardEdits, Duplicate, Picture, WordNote};
use hiroi_core::anki::yomitan_renderer::{TemplateCall, YomitanRenderer};
use hiroi_core::audio::audio_settings::AudioSettings;
use hiroi_core::dictionary::dictionary_settings::DictionarySettings;
use hiroi_core::dictionary::translator::DictionaryStore;
use hiroi_core::lookup_session::{AnkiAsk, Cards};
use hiroi_core::text_index::Utf16Indices;
use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use crate::bridge::{Bridge, ask};
use crate::session::Host;

fn invalid(e: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

/// `method` of the bridge with `args`, on a blocking thread (Kotlin's Anki and templates block);
/// its JSON answer (null for none)
async fn blocking(bridge: Arc<dyn Bridge>, method: String, args: Value) -> io::Result<Value> {
    let answer = crate::runtime()
        .spawn_blocking(move || bridge.call(&method, &args.to_string()))
        .await
        .map_err(io::Error::other)?
        .map_err(io::Error::other)?;
    match answer {
        None => Ok(Value::Null),
        Some(text) => serde_json::from_str(&text).map_err(invalid),
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|all| all.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn ids(v: &Value) -> Vec<i64> {
    v.as_array()
        .map(|all| all.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn fields_json(fields: &IndexMap<String, String>) -> Value {
    Value::Object(
        fields
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect::<Map<_, _>>(),
    )
}

fn fields_of(v: &Value) -> IndexMap<String, String> {
    v.as_object()
        .map(|o| {
            o.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Kotlin's `AnkiBackend.NewNote`, by its fields' names
pub(crate) fn new_note_json(note: &NewNote) -> Value {
    json!({
        "deck": note.deck,
        "model": note.model,
        "fields": fields_json(&note.fields),
        "tags": note.tags,
        "allowDuplicate": note.allow_duplicate,
        "duplicateScope": note.duplicate_scope,
        "scopeDeck": note.scope_deck,
        "checkChildren": note.check_children,
        "checkAllModels": note.check_all_models,
    })
}

/// Kotlin's `AnkiBackend.Note`: `{id, fields, modelName, tags, mod}`
pub(crate) fn note(v: &Value) -> Option<Note> {
    Some(Note {
        id: v.get("id")?.as_i64()?,
        fields: fields_of(&v["fields"]),
        model_name: v["modelName"].as_str().unwrap_or_default().to_string(),
        tags: strings(&v["tags"]),
        mod_time: v["mod"].as_i64().unwrap_or(0),
    })
}

/// The app's Anki (Kotlin's `AnkiSettings.client()`: AnkiDroid's API or AnkiConnect), its
/// methods asked as "anki.<name>" with their arguments in an array; what Kotlin throws is the error
#[derive(Clone)]
pub(crate) struct KotlinAnki(pub Arc<dyn Bridge>);

impl KotlinAnki {
    fn ask(&self, method: &str, args: Value) -> impl Future<Output = io::Result<Value>> + Send + 'static {
        blocking(self.0.clone(), format!("anki.{method}"), args)
    }
}

impl AnkiBackend for KotlinAnki {
    fn deck_names(&self) -> impl Future<Output = io::Result<Vec<String>>> + Send {
        let answer = self.ask("deckNames", json!([]));
        async move { Ok(strings(&answer.await?)) }
    }

    fn model_names(&self) -> impl Future<Output = io::Result<Vec<String>>> + Send {
        let answer = self.ask("modelNames", json!([]));
        async move { Ok(strings(&answer.await?)) }
    }

    fn model_field_names(&self, model: &str) -> impl Future<Output = io::Result<Vec<String>>> + Send {
        let answer = self.ask("modelFieldNames", json!([model]));
        async move { Ok(strings(&answer.await?)) }
    }

    fn can_add_notes(&self, notes: &[NewNote]) -> impl Future<Output = io::Result<Vec<bool>>> + Send {
        let answer = self.ask("canAddNotes", json!([notes.iter().map(new_note_json).collect::<Vec<_>>()]));
        async move {
            Ok(answer
                .await?
                .as_array()
                .map(|all| all.iter().map(|b| b.as_bool() == Some(true)).collect())
                .unwrap_or_default())
        }
    }

    /// Kotlin's own, which for AnkiDroid finds the notes in the same search: each note's search
    /// worked out here and handed over
    fn duplicate_notes(
        &self,
        notes: &[NewNote],
        search: impl Fn(&NewNote) -> String + Send + Sync,
    ) -> impl Future<Output = io::Result<Vec<Vec<i64>>>> + Send {
        let searches: Vec<String> = notes.iter().map(&search).collect();
        let answer = self.ask(
            "duplicateNotes",
            json!([notes.iter().map(new_note_json).collect::<Vec<_>>(), searches]),
        );
        async move {
            Ok(answer
                .await?
                .as_array()
                .map(|all| all.iter().map(ids).collect())
                .unwrap_or_default())
        }
    }

    fn add_note(&self, note: &NewNote) -> impl Future<Output = io::Result<i64>> + Send {
        let answer = self.ask("addNote", json!([new_note_json(note)]));
        async move { answer.await?.as_i64().ok_or_else(|| invalid("no note id")) }
    }

    fn update_note_fields(&self, id: i64, fields: &IndexMap<String, String>) -> impl Future<Output = io::Result<()>> + Send {
        let answer = self.ask("updateNoteFields", json!([id, fields_json(fields)]));
        async move { answer.await.map(|_| ()) }
    }

    fn replace_note_tags(&self, id: i64, tags: &[String]) -> impl Future<Output = io::Result<()>> + Send {
        let answer = self.ask("replaceNoteTags", json!([id, tags]));
        async move { answer.await.map(|_| ()) }
    }

    fn change_deck(&self, id: i64, deck: &str) -> impl Future<Output = io::Result<()>> + Send {
        let answer = self.ask("changeDeck", json!([id, deck]));
        async move { answer.await.map(|_| ()) }
    }

    /// The bytes go along ([Bridge::send])
    fn store_media_file(&self, name: &str, data: &[u8]) -> impl Future<Output = io::Result<String>> + Send {
        let bridge = self.0.clone();
        let (name, data) = (name.to_string(), data.to_vec());
        async move {
            crate::runtime()
                .spawn_blocking(move || bridge.send("anki.storeMediaFile", &name, &data))
                .await
                .map_err(io::Error::other)?
                .map_err(io::Error::other)?
                .ok_or_else(|| invalid("no media file name"))
        }
    }

    fn find_notes(&self, query: &str) -> impl Future<Output = io::Result<Vec<i64>>> + Send {
        let answer = self.ask("findNotes", json!([query]));
        async move { Ok(ids(&answer.await?)) }
    }

    /// A call for each batch: the answer to one is in Java's heap as a whole, more than once, and
    /// a deck's thousands of notes don't fit in it
    async fn notes_info_in_batches(&self, ids: &[i64], batch: usize) -> io::Result<Vec<Note>> {
        let mut notes = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(batch.max(1)) {
            let answer = self.ask("notesInfo", json!([chunk, batch])).await?;
            notes.extend(answer.as_array().into_iter().flatten().filter_map(note));
        }
        Ok(notes)
    }

    /// `[[id, mod]…]`, or null where Anki can't tell
    fn notes_mod_time(&self, ids: &[i64]) -> impl Future<Output = io::Result<Option<IndexMap<i64, i64>>>> + Send {
        let answer = self.ask("notesModTime", json!([ids]));
        async move {
            Ok(answer.await?.as_array().map(|all| {
                all.iter()
                    .filter_map(|pair| Some((pair.get(0)?.as_i64()?, pair.get(1)?.as_i64()?)))
                    .collect()
            }))
        }
    }

    fn gui_browse(&self, query: &str) -> impl Future<Output = io::Result<()>> + Send {
        let answer = self.ask("guiBrowse", json!([query]));
        async move { answer.await.map(|_| ()) }
    }

    fn model_styling(&self, model: &str) -> impl Future<Output = io::Result<String>> + Send {
        let answer = self.ask("modelStyling", json!([model]));
        async move { Ok(answer.await?.as_str().unwrap_or_default().to_string()) }
    }

    fn update_model_styling(&self, model: &str, css: &str) -> impl Future<Output = io::Result<()>> + Send {
        let answer = self.ask("updateModelStyling", json!([model, css]));
        async move { answer.await.map(|_| ()) }
    }
}

/// Yomitan's hiroi-anki.js in Kotlin's hidden WebView (AnkiTemplates.call): "templates",
/// `{method, args}`, answered as a one-item array
pub(crate) struct KotlinTemplates(pub Arc<dyn Bridge>);

impl TemplateCall for KotlinTemplates {
    fn call(&self, method: &str, args: Value) -> impl Future<Output = io::Result<Value>> + Send {
        let answer = blocking(self.0.clone(), "templates".to_string(), json!({ "method": method, "args": args }));
        async move { Ok(answer.await?.get(0).cloned().unwrap_or(Value::Null)) }
    }
}

/// The card creator with the user's settings now, as Kotlin's `CardCreator(context, anki)`
pub(crate) fn card_creator(host: &Host, clipboard: Option<String>) -> io::Result<Box<dyn Cards + '_>> {
    let settings = AnkiSettings::new(&*host.anki);
    let renderer = YomitanRenderer::new(
        &*host.db,
        &DictionarySettings::new(&*host.settings),
        &settings,
        KotlinTemplates(host.kotlin.clone()),
    );
    let audio = AudioSettings::new(&*host.audio);
    let local = host.local_audio.clone();
    let db = host.db.clone();
    let creator = CardCreator::new(
        settings.card_format(),
        &host.anki_backend,
        renderer,
        audio.word_audio(host.http.clone(), move || local.clone()),
    )
    .with_word_audio(settings.word_audio())
    .with_clipboard(move || clipboard.clone())
    .with_dictionary_media(move |dictionary, path| db.find_media(dictionary, path))
    .with_audio_sources(audio.sources())
    .with_screenshot_format(&settings.screenshot_format(), settings.screenshot_quality())
    .with_styles(settings.dedup_styles().then(|| host.styles.clone()), settings.update_note_type_css());
    Ok(Box::new(creator))
}

pub(crate) fn anki_client(host: &Host) -> io::Result<Box<dyn AnkiAsk + '_>> {
    Ok(Box::new(host.anki_backend.clone()))
}

/// What Kotlin keeps of a card's screenshots ("screenshots" made them, under `id`), let go once
/// the Rust no longer needs them ("forgetScreenshots")
struct Kept {
    bridge: Arc<dyn Bridge>,
    id: i64,
}

impl Drop for Kept {
    fn drop(&mut self) {
        ask(&*self.bridge, "forgetScreenshots", &self.id.to_string());
    }
}

/// One of them (`which`: full, region or picture), encoded by Kotlin (Bitmap.compress) when a card asks for it
struct KotlinScreenshot {
    kept: Arc<Kept>,
    which: &'static str,
}

impl Screenshot for KotlinScreenshot {
    /// Kotlin's Bitmap.compress takes a second or two for a WebP: the runtime's other tasks go on
    /// meanwhile (block_in_place on its worker); what Kotlin threw, or no picture, fails the card
    fn encode(&self, format: &str, quality: i32) -> io::Result<Vec<u8>> {
        let args = json!({ "id": self.kept.id, "which": self.which, "format": format, "quality": quality });
        let encode = || self.kept.bridge.bytes("screenshot", &args.to_string());
        let bytes = if tokio::runtime::Handle::try_current().is_ok_and(|h| h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread) {
            tokio::task::block_in_place(encode)
        } else {
            encode()
        };
        match bytes {
            Ok(Some(bytes)) if !bytes.is_empty() => Ok(bytes),
            Ok(_) => Err(io::Error::other("The screenshot is gone")),
            Err(e) => Err(io::Error::other(format!("Couldn't save the screenshot: {e}"))),
        }
    }
}

/// The screenshots a card gets, as Kotlin has them now (DictionaryLookup's: the screen, the box
/// cut out of it, the picture under the text): `{id, full, region, picture, box, pictureBox}`,
/// the three whether there's one, a box `[left, top, right, bottom, width, height]` or null
pub(crate) fn screenshots(kotlin: &Arc<dyn Bridge>) -> Screenshots {
    let Some(v) = ask(&**kotlin, "screenshots", "").and_then(|it| serde_json::from_str::<Value>(&it).ok()) else {
        return Screenshots::default();
    };
    let Some(id) = v["id"].as_i64() else {
        return Screenshots::default();
    };
    let kept = Arc::new(Kept {
        bridge: kotlin.clone(),
        id,
    });
    let shot = |which: &'static str| -> Option<Arc<dyn Screenshot>> {
        (v[which].as_bool() == Some(true)).then(|| Arc::new(KotlinScreenshot { kept: kept.clone(), which }) as Arc<dyn Screenshot>)
    };
    let screenshot_box = |key: &str| -> Option<ScreenshotBox> {
        let b: Vec<i32> = v[key].as_array()?.iter().filter_map(|n| n.as_i64().map(|n| n as i32)).collect();
        (b.len() == 6).then(|| ScreenshotBox::new(b[0], b[1], b[2], b[3], b[4], b[5]))
    };
    Screenshots::new(
        shot("full"),
        shot("region"),
        shot("picture"),
        screenshot_box("box"),
        screenshot_box("pictureBox"),
    )
}

/// What the card's dialog starts from, for Kotlin's `CardEditing`: `{text, sentence, word,
/// format}`, the positions UTF-16 units of the text, the format as CardFormat's JSON
pub(crate) fn card_editing_json(editing: &CardEditing) -> Value {
    let at = Utf16Indices::new(&editing.text);
    let pair = |(start, end): (usize, usize)| json!([at.to_utf16(start), at.to_utf16(end)]);
    json!({
        "text": editing.text,
        "sentence": pair(editing.sentence),
        "word": pair(editing.word),
        "format": editing.format.to_json(),
    })
}

/// What the dialog chose (Kotlin's `CardEdits`): `{sentence: {text, offset}, translation, hint,
/// picture, tags, deck, fields, context, duplicate}`, the enums by their Kotlin names, the
/// sentence's offset a UTF-16 unit of its text
pub(crate) fn card_edits(v: &Value) -> CardEdits {
    let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let sentence = v.get("sentence").filter(|s| !s.is_null()).map(|s| {
        let t = s["text"].as_str().unwrap_or_default();
        CardSentence::new(t, Utf16Indices::new(t).to_char(s["offset"].as_u64().unwrap_or(0) as usize))
    });
    CardEdits {
        sentence,
        translation: text("translation"),
        hint: text("hint").unwrap_or_default(),
        picture: match v["picture"].as_str() {
            Some("SCREEN") => Picture::Screen,
            Some("REGION") => Picture::Region,
            Some("PICTURE") => Picture::Picture,
            Some("NONE") => Picture::None,
            _ => Picture::Format,
        },
        tags: strings(&v["tags"]),
        deck: text("deck"),
        fields: fields_of(&v["fields"]),
        context: text("context").unwrap_or_default(),
        duplicate: match v["duplicate"].as_str() {
            Some("REPLACE") => Some(Duplicate::Replace),
            Some("NEW") => Some(Duplicate::New),
            Some("OVERWRITE") => Some(Duplicate::Overwrite),
            _ => None,
        },
    }
}

/// A note of the word as the dialog shows it (Kotlin's `WordNote`): `{id, context, studied}`
pub(crate) fn word_note_json(note: &WordNote) -> Value {
    json!({ "id": note.id, "context": note.context, "studied": note.studied })
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
