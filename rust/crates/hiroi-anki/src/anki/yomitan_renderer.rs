//! Port of the Kotlin core's `anki/YomitanRenderer.kt`.
//!
//! Yomitan's hiroi-anki.js runs in a hidden web view the platform owns (Android's WebView,
//! WebKitGTK on the desktop): Kotlin's `call` is the async [TemplateCall], as the web view answers
//! later. What Kotlin reads lazily (the dictionaries turned on, their names and styles, the
//! settings) is read when the renderer is made, which is once per card.

use std::borrow::Borrow;
use std::collections::HashSet;
use std::future::Future;
use std::io;

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use crate::anki::anki_settings::AnkiSettings;
use crate::anki::card_creator::{CardData, NoteRenderer, RenderedNote, hiroi_markers_with};
use crate::anki::card_format::CardFormat;
use crate::anki::marked_glossary;
use crate::anki::yomitan_note_data::{self, YomitanNoteData};
use crate::dictionary::dictionary_db::DictionaryDb;
use crate::dictionary::dictionary_settings::DictionarySettings;
use crate::dictionary::translator::{DictionaryStore, TermGroup};
use crate::result_brief;
use crate::org_json::opt_string;

/// Runs a method of Yomitan's hiroi-anki.js with its arguments and gives its result (the
/// platform's AnkiTemplates.call). Any `Fn(&str, Value) -> io::Result<Value>` is one.
pub trait TemplateCall: Send + Sync {
    fn call(&self, method: &str, args: Value) -> impl Future<Output = io::Result<Value>> + Send;
}

impl<F: Fn(&str, Value) -> io::Result<Value> + Send + Sync> TemplateCall for F {
    fn call(&self, method: &str, args: Value) -> impl Future<Output = io::Result<Value>> + Send {
        std::future::ready(self(method, args))
    }
}

/// What a [YomitanRenderer] renders with besides the dictionaries: the card `format`, the
/// user's `templates` (None: Yomitan's default ones), and the settings Yomitan's note builder reads
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererOptions {
    pub format: CardFormat,
    pub templates: Option<String>,
    pub compact_glossaries: bool,
    pub compact_tags: bool,
    /// The dictionary settings' result grouping, Yomitan's resultOutputMode
    pub result_grouping: String,
}

impl RendererOptions {
    /// As the settings say now
    pub fn of(settings: &AnkiSettings<'_>, dictionary_settings: &DictionarySettings<'_>) -> Self {
        RendererOptions {
            format: settings.card_format(),
            templates: settings.field_templates(),
            compact_glossaries: settings.compact_glossaries(),
            compact_tags: settings.compact_tags(),
            result_grouping: dictionary_settings.result_grouping(),
        }
    }
}

/// Renders with Yomitan's own note builder and the user's templates (or Yomitan's default ones);
/// the format and templates can be others ([YomitanRenderer::with_format],
/// [YomitanRenderer::with_templates]), to try them out.
pub struct YomitanRenderer<S, C> {
    note_data: YomitanNoteData<S>,
    dictionaries: Value,
    options: RendererOptions,
    /// The dictionaries' languages, for {glossary-summary} ([result_brief::languages])
    languages: IndexMap<String, String>,
    call: C,
}

/// {marked-glossary} and its kinds that the fields have, filled (`values`, by "{marker}"), and the media they need
struct Marked {
    values: IndexMap<String, String>,
    requirements: Vec<Value>,
}

impl<D: Borrow<DictionaryDb> + DictionaryStore + Send + Sync, C: TemplateCall> YomitanRenderer<D, C> {
    /// The dictionaries turned on in `db` (borrowed, or an `Arc` for a renderer the app keeps), with
    /// their names, headword marks and styles, and the settings as they are now
    pub fn new(db: D, dictionary_settings: &DictionarySettings<'_>, settings: &AnkiSettings<'_>, call: C) -> Self {
        let dictionaries = db.borrow().enabled_dictionaries();
        let marks = dictionary_settings.headword_marks(dictionaries.iter().map(|d| d.title.as_str()));
        let styles = db.borrow().styles();
        let languages = result_brief::languages(db.borrow(), dictionary_settings);
        let note_data = YomitanNoteData::with(db, dictionaries, dictionary_settings.aliases(), marks);
        let json = note_data.dictionaries_json(&styles);
        Self::of(note_data, json, RendererOptions::of(settings, dictionary_settings), call).with_languages(languages)
    }
}

impl<S: DictionaryStore + Send + Sync, C: TemplateCall> YomitanRenderer<S, C> {
    /// From its parts: the note data, the dictionaries as hiroi-anki.js wants them ([YomitanNoteData::dictionaries_json])
    pub fn of(note_data: YomitanNoteData<S>, dictionaries: Value, options: RendererOptions, call: C) -> Self {
        YomitanRenderer {
            note_data,
            dictionaries,
            options,
            languages: IndexMap::new(),
            call,
        }
    }

    /// The dictionaries' languages, for {glossary-summary} ([result_brief::languages]); none given, all count as English
    pub fn with_languages(mut self, languages: IndexMap<String, String>) -> Self {
        self.languages = languages;
        self
    }

    pub fn with_format(mut self, format: CardFormat) -> Self {
        self.options.format = format;
        self
    }

    pub fn with_templates(mut self, templates: Option<String>) -> Self {
        self.options.templates = templates;
        self
    }

    /// {marked-glossary} and its kinds: Yomitan's {glossary}… of the result with only what's
    /// marked ([CardData::marked]), empty if nothing is.
    async fn marked_glossaries(
        &self,
        fields: &IndexMap<String, String>,
        data: &CardData<'_>,
        requirements: Option<&[Value]>,
        media: Option<&Value>,
    ) -> io::Result<Marked> {
        let used: Vec<&str> = marked_glossary::MARKERS
            .iter()
            .copied()
            .filter(|marker| {
                let braced = format!("{{{marker}}}");
                fields.values().any(|v| v.contains(&braced))
            })
            .collect();
        let Some(marked) = data.marked.as_ref().filter(|_| !used.is_empty()) else {
            return Ok(Marked {
                values: used.iter().map(|m| (format!("{{{m}}}"), String::new())).collect(),
                requirements: Vec::new(),
            });
        };
        let markers: IndexMap<String, String> = used.iter().map(|m| (m.to_string(), marked_glossary::glossary_marker(m))).collect();
        let result = self.create_note(marked, &markers, data, requirements, media).await?;
        let out = object(&result, "fields")?;
        Ok(Marked {
            values: used.iter().map(|m| (format!("{{{m}}}"), opt_string(out, m))).collect(),
            requirements: array(&result, "requirements")?.clone(),
        })
    }

    /// Yomitan's note builder's note for `term` with `fields` (names to values with markers)
    async fn create_note(
        &self,
        term: &TermGroup,
        fields: &IndexMap<String, String>,
        data: &CardData<'_>,
        requirements: Option<&[Value]>,
        media: Option<&Value>,
    ) -> io::Result<Value> {
        let format = &self.options.format;
        let mut json_fields = Map::new();
        for (name, value) in fields {
            json_fields.insert(name.clone(), json!({"value": value, "overwriteMode": format.overwrite_mode(name)}));
        }
        let request = json!({
            "dictionaryEntry": self.note_data.dictionary_entry(term),
            "cardFormat": {"type": "term", "name": "Hiroi", "deck": format.deck, "model": format.model, "fields": json_fields, "icon": "big-circle"},
            "context": yomitan_note_data::context(data),
            "templates": self.options.templates,
            "tags": format.tags,
            "duplicateScope": format.duplicate_scope,
            "checkAllModels": format.check_all_models,
            "glossaryLayoutMode": if self.options.compact_glossaries { "compact-popup-anki" } else { "default" },
            "compactTags": self.options.compact_tags,
            "resultOutputMode": self.options.result_grouping,
            "requirements": requirements.unwrap_or_default(),
            "media": media.cloned().unwrap_or(Value::Null),
            "dictionaries": self.dictionaries,
        });
        let result = self.call.call("createNote", request).await?;
        if result.is_object() {
            Ok(result)
        } else {
            Err(invalid("createNote's result is not an object"))
        }
    }
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// org.json's `getJSONObject`
fn object<'v>(result: &'v Value, key: &str) -> io::Result<&'v Value> {
    result
        .get(key)
        .filter(|v| v.is_object())
        .ok_or_else(|| invalid(&format!("no {key}")))
}

/// org.json's `getJSONArray`
fn array<'v>(result: &'v Value, key: &str) -> io::Result<&'v Vec<Value>> {
    result
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| invalid(&format!("no {key}")))
}

fn replace(text: &str, values: &[(String, String)]) -> String {
    values.iter().fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

impl<S: DictionaryStore + Send + Sync, C: TemplateCall> NoteRenderer for YomitanRenderer<S, C> {
    async fn render(&self, data: &CardData<'_>, requirements: Option<&[Value]>, media: Option<&Value>) -> io::Result<RenderedNote> {
        let format = &self.options.format;
        let (filled, translation_error) = hiroi_markers_with(&format.fields, data, &self.languages).await;
        let marked = self.marked_glossaries(&filled, data, requirements, media).await?;
        // {marked-glossary} goes in after Yomitan's markers are filled, so that its HTML (its styles' {) isn't read for markers
        let placeholders: Vec<(String, String)> = marked
            .values
            .keys()
            .map(|marker| {
                (
                    marker.clone(),
                    format!("\u{E000}{}\u{E000}", marker.trim_matches(|c| c == '{' || c == '}')),
                )
            })
            .collect();
        let with_placeholders: IndexMap<String, String> = filled
            .iter()
            .map(|(name, value)| (name.clone(), replace(value, &placeholders)))
            .collect();
        let result = self.create_note(&data.term, &with_placeholders, data, requirements, media).await?;
        let out = object(&result, "fields")?;
        let mut errors: Vec<String> = array(&result, "errors")?
            .iter()
            .map(|e| e.as_str().map(str::to_string).ok_or_else(|| invalid("an error is not a string")))
            .collect::<io::Result<_>>()?;
        let mut needed = array(&result, "requirements")?.clone();
        // Those of {marked-glossary} too (its images), once
        let mut known: HashSet<String> = needed.iter().map(Value::to_string).collect();
        for requirement in marked.requirements {
            if known.insert(requirement.to_string()) {
                needed.push(requirement);
            }
        }
        let values: Vec<(String, String)> = placeholders
            .iter()
            .map(|(marker, placeholder)| (placeholder.clone(), marked.values.get(marker).cloned().unwrap_or_default()))
            .collect();
        errors.extend(translation_error);
        Ok(RenderedNote::new(
            format
                .fields
                .keys()
                .map(|name| (name.clone(), replace(&opt_string(out, name), &values)))
                .collect(),
            errors,
            needed,
        ))
    }
}

#[cfg(test)]
#[path = "yomitan_renderer_tests.rs"]
mod tests;
