//! Fields filled for a test word, as a card would get them but without media, to try out markers
//! and templates (Kotlin's FieldPreview, anki/FieldPreview.kt, asks): the first word of a text
//! looked up in the app's dictionaries, rendered with Yomitan's templates in Kotlin's hidden WebView.

use std::io;
use std::sync::Arc;

use hiroi_core::anki::anki_settings::AnkiSettings;
use hiroi_core::anki::card_creator::{CardData, Examples, LocalDateTime, NoteRenderer};
use hiroi_core::anki::card_format::CardFormat;
use hiroi_core::anki::furigana::{self, TermGroupLike};
use hiroi_core::anki::marked_glossary::{self, Mark};
use hiroi_core::anki::yomitan_renderer::YomitanRenderer;
use hiroi_core::dictionary::dictionary_db::DictionaryDb;
use hiroi_core::dictionary::dictionary_settings::DictionarySettings;
use hiroi_core::dictionary::translator::Translator;
use hiroi_core::japanese::japanese;
use hiroi_core::japanese::kanji_parts::KanjiParts;
use hiroi_core::japanese::kanji_strokes::KanjiStrokes;
use hiroi_core::settings::key_value_store::KeyValueStore;
use hiroi_core::stats::lookup_history::{Zone, now_millis};
use hiroi_core::stats::word_comments::WordComments;
use indexmap::IndexMap;
use jni::objects::{JClass, JObject, JString};
use jni::{Env, EnvUnowned};
use serde_json::{Value, json};

use crate::adapters::Store;
use crate::bridge::KotlinBridge;
use crate::cards::KotlinTemplates;
use crate::{Error, Thrown};

/// What a preview reads: the app's dictionaries, comments and examples, the profile's settings
pub(crate) struct Preview<'a> {
    pub db: &'a Arc<DictionaryDb>,
    pub comments: &'a WordComments,
    pub examples: Arc<dyn Examples>,
    pub settings: Arc<dyn KeyValueStore>,
    pub anki: Arc<dyn KeyValueStore>,
    pub zone: Zone,
}

/// A translator over the dictionaries with the settings' sorting, grouping, kinds and options, as lookups have
fn translator(db: &Arc<DictionaryDb>, settings: &Arc<dyn KeyValueStore>) -> Translator<Arc<DictionaryDb>> {
    let (d, s) = (db.clone(), settings.clone());
    let frequency_sort = move || DictionarySettings::new(&*s).frequency_sort(&d);
    let s = settings.clone();
    let grouping = move || DictionarySettings::new(&*s).grouping();
    let (d, s) = (db.clone(), settings.clone());
    let kinds = move || DictionarySettings::new(&*s).kinds(&d, true).into_iter().collect();
    let s = settings.clone();
    let options = move || DictionarySettings::new(&*s).options();
    Translator::new(db.clone())
        .with_frequency_sort(frequency_sort)
        .with_grouping(grouping)
        .with_kinds(kinds)
        .with_options(options)
}

impl Preview<'_> {
    /// `args` `{text, fields, templates, documentTitle, commentSample, hiroiVersion}`: `fields`
    /// (names to values with markers) filled for the first word of `text` with `templates` (null:
    /// Yomitan's default ones), `commentSample` the {comment} of a word without one. The answer:
    /// `{word, fields, errors, media}` (the media they'd need, left empty), or null if there's no
    /// dictionary entry for it.
    pub(crate) async fn fill(&self, args: &Value, templates: KotlinTemplates) -> io::Result<Value> {
        let text_of = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let text = text_of("text");
        let settings = DictionarySettings::new(&*self.settings);
        let translator = Arc::new(translator(self.db, &self.settings));
        let Some(start) = text.chars().position(japanese::is_japanese) else {
            return Ok(Value::Null);
        };
        let Some(term) = translator.look_up(&text, start).and_then(|r| r.terms.into_iter().next()) else {
            return Ok(Value::Null);
        };
        let anki = AnkiSettings::new(&*self.anki);
        let words = translator.clone();
        let comment = self
            .comments
            .get(&term.expression, &term.reading)
            .unwrap_or_else(|| text_of("commentSample"));
        let zone = self.zone.clone();
        let data = CardData {
            document_title: text_of("documentTitle"),
            parse: Arc::new(move |sentence: &str| {
                furigana::for_text(sentence, |t, i| {
                    let found = words.look_up_with(t, i, false, usize::MAX)?;
                    let first = found.terms.first()?;
                    Some(TermGroupLike::new(
                        first.source.clone(),
                        first.expression.clone(),
                        first.reading.clone(),
                    ))
                })
            }),
            frequency_sort: settings.frequency_sort(self.db),
            kanji_parts: Some(KanjiParts::app()),
            kanji_strokes: Some(KanjiStrokes::app()),
            aliases: settings.aliases(),
            hiroi_version: text_of("hiroiVersion"),
            now: Arc::new(move || LocalDateTime::of_millis(now_millis(), &zone)),
            examples: self.examples.clone(),
            example_sources: anki.example_sources(),
            examples_per_source: usize::try_from(anki.examples_per_source()).unwrap_or(0),
            sentence_parsing: settings.sentence_parsing(),
            conjugation_rows: anki.conjugation_card_rows(),
            // As if its first definition were marked, so {marked-glossary} shows something
            marked: marked_glossary::term(&term, &[Mark::definition(0)]),
            // The word's comment, else one as an example, so {comment} shows something
            comment,
            ..CardData::new(term.clone(), text.clone(), start, start + term.source.chars().count())
        };
        let fields: IndexMap<String, String> = args["fields"]
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let renderer = YomitanRenderer::new(&**self.db, &settings, &anki, templates)
            .with_format(CardFormat::new("Test", "Test", fields))
            .with_templates(args.get("templates").and_then(Value::as_str).map(str::to_string));
        let note = renderer.render(&data, None, None).await?;
        let mut media: Vec<String> = Vec::new();
        for requirement in &note.requirements {
            let kind = requirement.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
            if !media.contains(&kind) {
                media.push(kind);
            }
        }
        let fields: serde_json::Map<String, Value> = note.fields.into_iter().map(|(k, v)| (k, Value::String(v))).collect();
        Ok(json!({ "word": term.source, "fields": fields, "errors": note.errors, "media": media }))
    }
}

/// `HiroiNative.fieldPreview(args, settings, anki, templates)`: [Preview::fill] with the profile's
/// dictionary and Anki settings (`StoreBridge`s), `templates` answering "templates" (as a
/// session's host does); its JSON. Blocks: call it off the main thread.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_fieldPreview<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    args: JString<'local>,
    settings: JObject<'local>,
    anki: JObject<'local>,
    templates: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let app = crate::app::app()?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(|e| Error::Failed(e.to_string()))?;
        let bridge = |object: &JObject| -> Result<Arc<KotlinBridge>, Error> {
            KotlinBridge::new(env, object)?.ok_or_else(|| Error::Failed("no bridge".into()))
        };
        let preview = Preview {
            db: &app.db,
            comments: &app.comments,
            examples: app.examples.clone(),
            settings: Arc::new(Store(bridge(&settings)?)),
            anki: Arc::new(Store(bridge(&anki)?)),
            zone: crate::zone(),
        };
        let templates = KotlinTemplates(bridge(&templates)?);
        let answer = crate::runtime()
            .block_on(preview.fill(&args, templates))
            .map_err(|e| Error::Failed(e.to_string()))?;
        Ok(JString::from_str(env, answer.to_string())?)
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
