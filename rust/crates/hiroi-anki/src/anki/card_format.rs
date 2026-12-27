//! Port of the Kotlin core's `anki/CardFormat.kt`.
//!
//! Kotlin's `object YomitanSettings` (in the same file) is the submodule [yomitan_settings].
//! Reading JSON returns [Error] where org.json throws.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value};

use crate::anki::anki_markers;
use crate::anki::card_edits::Duplicate;
use crate::dictionary::yomitan::write_json;
use crate::org_json::{opt_bool, opt_string};

/// JSON that isn't a card format (or Yomitan settings): org.json's exception
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// {hint}: Hiroi's own marker, the hint written for the card in the long-pressed ＋ Anki's dialog
pub const HINT: &str = "{hint}";

pub const EDIT_TRANSLATION: &str = "translation";
pub const EDIT_HINT: &str = "hint";
pub const EDIT_PICTURE: &str = "picture";
pub const EDIT_TAGS: &str = "tags";
pub const EDIT_DECK: &str = "deck";

/// What More can offer besides fields, in the order it offers them
pub const EDITS: [&str; 5] = [EDIT_TRANSLATION, EDIT_HINT, EDIT_PICTURE, EDIT_TAGS, EDIT_DECK];

/// Before a field's name: More offers that field
pub const FIELD_EDIT: &str = "field:";

/// The tag buttons a format starts with: jp-mining-note blurs the picture of a card tagged
/// nsfw, and a note type of your own can do so with blur; a spoiler, a grammar point rather
/// than a word, something to check later (the OCR, the reading), a name.
pub const DEFAULT_TAG_CHOICES: [&str; 6] = ["nsfw", "blur", "spoiler", "grammar", "check", "name"];

const SCREENSHOT_MARKERS: [&str; 3] = ["{screenshot}", anki_markers::SCREENSHOT_REGION, anki_markers::SCREENSHOT_PICTURE];

pub const DUPLICATE_BEHAVIORS: [&str; 3] = ["new", "prevent", "overwrite"];
pub const DUPLICATE_SCOPES: [&str; 3] = ["collection", "deck", "deck-root"];

/// Yomitan's overwrite modes (display-anki.js, _getOverwrittenField), in the order of its
/// settings: keep the old value, new + old, old + new, the new value only if the field is
/// empty (Yomitan's default), the new value unless it's empty, the new value always.
pub const OVERWRITE_MODES: [&str; 6] = ["skip", "prepend", "append", "coalesce", "coalesce-new", "overwrite"];

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// How Hiroi makes Anki cards, modelled on a Yomitan card format: which deck and note type, a
/// template with markers for each field, tags, and what to do about duplicates, with Yomitan's
/// options: `check_for_duplicates`; `duplicate_behavior` "prevent" (don't add), "overwrite" (update the
/// existing note, each field by its `overwrite_modes` entry) or "new" (add another); `duplicate_scope`
/// "collection", "deck" or "deck-root" (the top deck and its subdecks); `check_all_models` to count
/// notes of other note types too. A duplicate is a note with the same first field, as in Anki.
/// Hiroi's own `replace_new`: a card replaces a duplicate none of whose cards is studied yet,
/// whatever `duplicate_behavior` says (but overwrite, which overwrites it anyway). And its
/// `context_field`: a note's context, typed in the long-pressed ＋ Anki's dialog, so a word can have
/// a note per sense; a duplicate then also has the same context.
/// A long-pressed ＋ Anki's dialog offers `long_press_edits` under More ([CardFormat::edits]), with `tag_choices`
/// as buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardFormat {
    pub deck: String,
    pub model: String,
    pub fields: IndexMap<String, String>,
    pub tags: Vec<String>,
    pub check_for_duplicates: bool,
    pub duplicate_behavior: String,
    pub duplicate_scope: String,
    pub check_all_models: bool,
    pub overwrite_modes: IndexMap<String, String>,
    /// A card replaces the note it duplicates, each field with its own unless that's empty, while that note's cards are all new
    pub replace_new: bool,
    /// A field that holds the note's context ("hang", "multiply"), typed in a long-pressed ＋ Anki's
    /// dialog: a note with the same first field but another context isn't a duplicate. "" for none.
    pub context_field: String,
    /// What More offers ([EDITS], and [FIELD_EDIT] + a field's name), in this order; None for [CardFormat::default_edits]
    pub long_press_edits: Option<Vec<String>>,
    /// The tags More offers as buttons
    pub tag_choices: Vec<String>,
}

impl Default for CardFormat {
    fn default() -> Self {
        CardFormat {
            deck: String::new(),
            model: String::new(),
            fields: IndexMap::new(),
            tags: vec!["hiroi".to_string()],
            check_for_duplicates: true,
            duplicate_behavior: "new".to_string(),
            duplicate_scope: "collection".to_string(),
            check_all_models: false,
            overwrite_modes: IndexMap::new(),
            replace_new: true,
            context_field: String::new(),
            long_press_edits: None,
            tag_choices: strings(&DEFAULT_TAG_CHOICES),
        }
    }
}

/// `fields` (name, template) as a map, in their order
pub fn field_map(fields: &[(&str, &str)]) -> IndexMap<String, String> {
    fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

impl CardFormat {
    /// A format for `deck` and `model` with `fields`, the rest as Kotlin's defaults
    pub fn new(deck: &str, model: &str, fields: IndexMap<String, String>) -> Self {
        CardFormat { deck: deck.to_string(), model: model.to_string(), fields, ..Default::default() }
    }

    pub fn complete(&self) -> bool {
        !self.deck.is_empty() && !self.model.is_empty() && self.fields.values().any(|t| !t.trim().is_empty())
    }

    pub fn prevent_duplicates(&self) -> bool {
        self.check_for_duplicates && self.duplicate_behavior == "prevent"
    }

    /// Whether a card overwrites the note it duplicates
    pub fn overwrites(&self) -> bool {
        self.check_for_duplicates && self.duplicate_behavior == "overwrite"
    }

    /// Whether a card replaces the note it duplicates when that's not studied yet (`replace_new`), unless it overwrites it anyway
    pub fn replaces_new(&self) -> bool {
        self.check_for_duplicates && self.replace_new && self.duplicate_behavior != "overwrite"
    }

    /// What a card does to the notes it duplicates, as the format says: overwrites them, replaces
    /// them if none is `studied` yet, adds another, or (None) isn't added.
    pub fn duplicate_choice(&self, studied: impl FnOnce() -> bool) -> Option<Duplicate> {
        if self.overwrites() {
            Some(Duplicate::Overwrite)
        } else if self.replaces_new() && !studied() {
            Some(Duplicate::Replace)
        } else if self.prevent_duplicates() {
            None
        } else {
            Some(Duplicate::New)
        }
    }

    /// `context_field` if the note type has it, and it's not the first field, which a context sets apart
    pub fn context(&self) -> Option<&str> {
        let first = self.fields.keys().next();
        (self.fields.contains_key(&self.context_field) && first != Some(&self.context_field)).then_some(self.context_field.as_str())
    }

    /// Whether a field has `marker` ("{hint}")
    pub fn uses(&self, marker: &str) -> bool {
        self.fields.values().any(|t| t.contains(marker))
    }

    /// What More offers: `long_press_edits`, without fields the note type no longer has, or [CardFormat::default_edits]
    pub fn edits(&self) -> Vec<String> {
        let edits = match &self.long_press_edits {
            Some(list) => list
                .iter()
                .filter(|e| e.strip_prefix(FIELD_EDIT).is_none_or(|field| self.fields.contains_key(field)))
                .cloned()
                .collect(),
            None => self.default_edits(),
        };
        // The context has a box of its own, above the sentence
        let context = self.context().map(|c| format!("{FIELD_EDIT}{c}"));
        edits.into_iter().filter(|e| context.as_ref() != Some(e)).collect()
    }

    /// What More offers until it's chosen: the translation, the hint and the picture if a field
    /// has them, the tags, and the fields nothing fills (but the word's, flags such as Lapis's
    /// IsSentenceCard and fields for audio or pictures, where text makes no sense).
    pub fn default_edits(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.uses(anki_markers::SENTENCE_TRANSLATION) {
            out.push(EDIT_TRANSLATION.to_string());
        }
        if self.uses(HINT) {
            out.push(EDIT_HINT.to_string());
        }
        if SCREENSHOT_MARKERS.iter().any(|m| self.uses(m)) {
            out.push(EDIT_PICTURE.to_string());
        }
        out.push(EDIT_TAGS.to_string());
        for (name, template) in self.fields.iter().skip(1) {
            if template.trim().is_empty() && !is_flag_field(name) && !is_media_field(name) {
                out.push(format!("{FIELD_EDIT}{name}"));
            }
        }
        out
    }

    /// How overwriting a duplicate treats `field`; Yomitan's default only fills it if it's empty.
    pub fn overwrite_mode(&self, field: &str) -> &str {
        self.overwrite_modes.get(field).map(String::as_str).filter(|m| OVERWRITE_MODES.contains(m)).unwrap_or("coalesce")
    }

    pub fn to_json(&self) -> String {
        let string_array = |list: &[String]| Value::Array(list.iter().map(|s| Value::String(s.clone())).collect());
        let mut o = Map::new();
        o.insert("deck".into(), self.deck.clone().into());
        o.insert("model".into(), self.model.clone().into());
        o.insert("fields".into(), Value::Object(self.fields.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()));
        o.insert("fieldOrder".into(), Value::Array(self.fields.keys().map(|k| Value::String(k.clone())).collect()));
        o.insert("tags".into(), string_array(&self.tags));
        o.insert("checkForDuplicates".into(), self.check_for_duplicates.into());
        o.insert("duplicateBehavior".into(), self.duplicate_behavior.clone().into());
        o.insert("duplicateScope".into(), self.duplicate_scope.clone().into());
        o.insert("checkAllModels".into(), self.check_all_models.into());
        o.insert(
            "overwriteModes".into(),
            Value::Object(self.overwrite_modes.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()),
        );
        o.insert("replaceNew".into(), self.replace_new.into());
        o.insert("contextField".into(), self.context_field.clone().into());
        // Null too, which says the format was saved since there's a {hint}
        o.insert("longPressEdits".into(), self.long_press_edits.as_deref().map_or(Value::Null, string_array));
        o.insert("tagChoices".into(), string_array(&self.tag_choices));
        let mut out = String::new();
        write_json(&Value::Object(o), &mut out);
        out
    }

    pub fn from_json(json: &str) -> Result<CardFormat, Error> {
        let o = parse_object(json)?;
        let Some(Value::Object(fields)) = o.get("fields") else {
            return Err(Error("JSONObject[\"fields\"] is not a JSONObject.".to_string()));
        };
        let order: Vec<String> = match o.get("fieldOrder") {
            Some(a @ Value::Array(_)) => get_strings(a)?,
            _ => fields.keys().cloned().collect(),
        };
        let mut templates: IndexMap<String, String> = IndexMap::new();
        for name in order.into_iter().filter(|n| fields.contains_key(n)) {
            if templates.contains_key(&name) {
                continue;
            }
            let template = get_string(&fields[&name], &name)?;
            templates.insert(name, template);
        }
        let duplicate_behavior = opt_string(&o, "duplicateBehavior");
        let duplicate_scope = opt_string(&o, "duplicateScope");
        Ok(CardFormat {
            deck: opt_string(&o, "deck"),
            model: opt_string(&o, "model"),
            // A format saved before {hint} gets it in its empty Hint field, which nothing filled
            fields: if o.get("longPressEdits").is_some() { templates } else { with_hint(&templates) },
            tags: opt_strings(&o, "tags")?.unwrap_or_default(),
            check_for_duplicates: opt_bool(&o, "checkForDuplicates", true),
            // Formats saved before Hiroi had Yomitan's options only knew "prevent" or not.
            duplicate_behavior: if DUPLICATE_BEHAVIORS.contains(&duplicate_behavior.as_str()) {
                duplicate_behavior
            } else if opt_bool(&o, "preventDuplicates", false) {
                "prevent".to_string()
            } else {
                "new".to_string()
            },
            duplicate_scope: if DUPLICATE_SCOPES.contains(&duplicate_scope.as_str()) { duplicate_scope } else { "collection".to_string() },
            check_all_models: opt_bool(&o, "checkAllModels", false),
            overwrite_modes: match o.get("overwriteModes") {
                Some(Value::Object(m)) => m.iter().map(|(k, v)| Ok((k.clone(), get_string(v, k)?))).collect::<Result<_, Error>>()?,
                _ => IndexMap::new(),
            },
            replace_new: opt_bool(&o, "replaceNew", true),
            context_field: opt_string(&o, "contextField"),
            long_press_edits: opt_strings(&o, "longPressEdits")?,
            tag_choices: opt_strings(&o, "tagChoices")?.unwrap_or_else(|| strings(&DEFAULT_TAG_CHOICES)),
        })
    }
}

/// org.json's `JSONObject(json)`
pub(crate) fn parse_object(json: &str) -> Result<Value, Error> {
    match serde_json::from_str::<Value>(json) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(_) => Err(Error("A JSONObject text must begin with '{'".to_string())),
        Err(e) => Err(Error(e.to_string())),
    }
}

/// org.json's `getString` of a value: an error if it isn't a string
fn get_string(v: &Value, key: &str) -> Result<String, Error> {
    match v {
        Value::String(s) => Ok(s.clone()),
        _ => Err(Error(format!("JSONObject[\"{key}\"] is not a string."))),
    }
}

/// An array's `getString`s
fn get_strings(a: &Value) -> Result<Vec<String>, Error> {
    let Value::Array(items) = a else { return Ok(Vec::new()) };
    items
        .iter()
        .enumerate()
        .map(|(i, v)| match v {
            Value::String(s) => Ok(s.clone()),
            _ => Err(Error(format!("JSONArray[{i}] is not a String."))),
        })
        .collect()
}

/// `optJSONArray(key)?.let { getString each }`
fn opt_strings(o: &Value, key: &str) -> Result<Option<Vec<String>>, Error> {
    match o.get(key) {
        Some(a @ Value::Array(_)) => get_strings(a).map(Some),
        _ => Ok(None),
    }
}

static FLAG_FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new("^(Is|Show)[A-Z]").unwrap());
static NOT_LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new("[^a-z]").unwrap());

/// A field that's on or off, as Lapis's IsSentenceCard or ShowFurigana: any text turns it on
pub fn is_flag_field(name: &str) -> bool {
    FLAG_FIELD.is_match(name)
}

/// A field for audio or a picture, where typed text makes no sense
pub fn is_media_field(name: &str) -> bool {
    let n = name.to_lowercase();
    ["audio", "picture", "image", "screenshot", "photo"].iter().any(|m| n.contains(m))
}

/// `fields` with {hint} in a field called Hint that's empty
pub fn with_hint(fields: &IndexMap<String, String>) -> IndexMap<String, String> {
    fields
        .iter()
        .map(|(name, template)| {
            let template = if is_hint_field(name) && template.trim().is_empty() { HINT.to_string() } else { template.clone() };
            (name.clone(), template)
        })
        .collect()
}

/// A name lowercased, only its letters a to z
fn letters(name: &str) -> String {
    NOT_LETTER.replace_all(&name.to_lowercase(), "").into_owned()
}

fn is_hint_field(name: &str) -> bool {
    letters(name) == "hint"
}

/// A field's value after overwriting `old` with `new` in `mode`.
pub fn overwrite(mode: &str, old: &str, new: &str) -> String {
    match mode {
        "overwrite" => new.to_string(),
        "skip" => old.to_string(),
        "append" => format!("{old}{new}"),
        "prepend" => format!("{new}{old}"),
        "coalesce-new" => if new.is_empty() { old } else { new }.to_string(),
        // coalesce
        _ => if old.is_empty() { new } else { old }.to_string(),
    }
}

/// Templates for a note type's fields, guessed from their names like Yomitan suggests them.
pub fn guess_templates(field_names: &[&str]) -> IndexMap<String, String> {
    field_names
        .iter()
        .map(|name| {
            let n = letters(name);
            let has = |s: &str| n.contains(s);
            let template = if has("example") && has("sentences") {
                // Hiroi's: several example sentences in one field
                "{example-sentences}"
            } else if has("conjugations") || has("conjugationtable") {
                // Hiroi's: the word's conjugation table
                "{conjugations}"
            } else if has("sentence") && has("audio") {
                ""
            } else if has("sentence") && has("furigana") {
                "{sentence-furigana}"
            } else if has("sentence") {
                "{sentence}"
            } else if has("audio") {
                "{audio}"
            } else if has("furigana") {
                "{furigana-plain}"
            } else if has("reading") {
                "{reading}"
            } else if has("pitch") && has("categor") {
                "{pitch-accent-categories}"
            } else if has("pitch") {
                "{pitch-accent-positions}"
            } else if has("freq") {
                "{frequency-harmonic-rank}"
            } else if has("screenshot") && has("box") {
                // Hiroi's: where the box is in the screenshot
                "{screenshot-box}"
            } else if has("picture") || has("image") || has("screenshot") {
                "{screenshot}"
            } else if ["expression", "word", "vocab", "vocabulary", "term", "front", "key"].contains(&n.as_str()) {
                "{expression}"
            } else if has("marked") || has("selection") || has("selected") {
                // Hiroi's: the definitions marked in the results (Lapis's SelectionText shows it in place of the main one)
                "{marked-glossary}"
            } else if is_hint_field(name) {
                // Hiroi's: the hint written for the card when adding it (jp-mining-note's and Lapis's Hint)
                HINT
            } else if has("comment") || ["note", "notes", "mynotes", "personalnotes", "memo"].contains(&n.as_str()) {
                // Hiroi's: the comment written on the word in the results
                "{comment}"
            } else if has("summary") || has("short") {
                // Hiroi's: the meanings in short, a line for each language
                "{glossary-summary}"
            } else if has("glossary") || has("meaning") || has("definition") || n == "back" {
                "{glossary}"
            } else {
                ""
            };
            (name.to_string(), template.to_string())
        })
        .collect()
}

/// A card format from Yomitan settings with what else shapes its fields there: the profile's
/// Anki card templates (None: Yomitan's default ones), its glossary and tag layout and its
/// screenshot format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YomitanCardFormat {
    pub name: String,
    pub format: CardFormat,
    pub templates: Option<String>,
    pub compact_glossaries: bool,
    pub compact_tags: bool,
    /// Yomitan's screenshot format and JPEG quality: "jpeg", or "webp" for its "png" (its default, which Hiroi stores smaller)
    pub screenshot_format: String,
    pub screenshot_quality: i32,
}

/// Reads the Anki card formats out of a Yomitan settings export (Settings > Backup > Export settings).
pub mod yomitan_settings {
    use serde_json::Value;

    use super::{CardFormat, DUPLICATE_BEHAVIORS, DUPLICATE_SCOPES, Error, OVERWRITE_MODES, YomitanCardFormat, opt_strings, parse_object, with_hint};
    use crate::org_json::{coerce_int, opt_bool, opt_string, opt_string_or};

    fn opt_object<'a>(o: Option<&'a Value>, key: &str) -> Option<&'a Value> {
        o?.get(key).filter(|v| v.is_object())
    }

    /// One entry per profile and term card format that has a note type set, named "profile: format".
    pub fn card_formats(json: &str) -> Result<Vec<YomitanCardFormat>, Error> {
        let root = parse_object(json)?;
        let options = opt_object(Some(&root), "options").unwrap_or(&root);
        let Some(Value::Array(profiles)) = options.get("profiles") else { return Ok(Vec::new()) };
        let mut out = Vec::new();
        for (i, profile) in profiles.iter().enumerate() {
            if !profile.is_object() {
                return Err(Error(format!("JSONArray[{i}] is not a JSONObject.")));
            }
            let profile_options = opt_object(Some(profile), "options");
            let Some(anki) = opt_object(profile_options, "anki") else { continue };
            let general = opt_object(profile_options, "general");
            let templates = match anki.get("fieldTemplates") {
                Some(Value::String(s)) => Some(s.clone()),
                _ => None,
            };
            let tags = opt_strings(anki, "tags")?.unwrap_or_default();
            let formats: Vec<Value> = match anki.get("cardFormats") {
                Some(Value::Array(a)) => a.clone(),
                _ => legacy_formats(anki),
            };
            for (j, format) in formats.iter().enumerate() {
                if !format.is_object() {
                    return Err(Error(format!("JSONArray[{j}] is not a JSONObject.")));
                }
                if opt_string_or(format, "type", "term") != "term" || opt_string(format, "model").is_empty() {
                    continue;
                }
                let Some(Value::Object(fields)) = format.get("fields") else { continue };
                let values = fields
                    .iter()
                    .map(|(name, field)| {
                        let value = match field {
                            Value::Object(_) => opt_string(field, "value"),
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        (name.clone(), value)
                    })
                    .collect();
                let duplicate_behavior = opt_string(anki, "duplicateBehavior");
                let duplicate_scope = opt_string(anki, "duplicateScope");
                let card_format = CardFormat {
                    deck: opt_string(format, "deck"),
                    model: opt_string(format, "model"),
                    fields: with_hint(&values),
                    tags: tags.clone(),
                    check_for_duplicates: opt_bool(anki, "checkForDuplicates", true),
                    duplicate_behavior: if DUPLICATE_BEHAVIORS.contains(&duplicate_behavior.as_str()) {
                        duplicate_behavior
                    } else {
                        "new".to_string()
                    },
                    duplicate_scope: if DUPLICATE_SCOPES.contains(&duplicate_scope.as_str()) {
                        duplicate_scope
                    } else {
                        "collection".to_string()
                    },
                    check_all_models: opt_bool(anki, "duplicateScopeCheckAllModels", false),
                    overwrite_modes: fields
                        .iter()
                        .filter_map(|(name, field)| {
                            let mode = field.is_object().then(|| opt_string(field, "overwriteMode"))?;
                            OVERWRITE_MODES.contains(&mode.as_str()).then(|| (name.clone(), mode))
                        })
                        .collect(),
                    ..CardFormat::default()
                };
                let screenshot = opt_object(Some(anki), "screenshot");
                out.push(YomitanCardFormat {
                    name: format!("{}: {}", opt_string(profile, "name"), opt_string_or(format, "name", "Expression")),
                    format: card_format,
                    templates: templates.clone(),
                    compact_glossaries: general.is_some_and(|g| opt_string(g, "glossaryLayoutMode") == "compact-popup-anki"),
                    compact_tags: general.is_some_and(|g| opt_bool(g, "compactTags", false)),
                    screenshot_format: if screenshot.is_some_and(|s| opt_string(s, "format") == "jpeg") { "jpeg" } else { "webp" }.to_string(),
                    screenshot_quality: screenshot.map_or(92, |s| coerce_int(s.get("quality"), 92).clamp(0, 100) as i32),
                });
            }
        }
        Ok(out)
    }

    /// Older Yomitan versions had a single "terms" format instead of cardFormats.
    fn legacy_formats(anki: &Value) -> Vec<Value> {
        match anki.get("terms") {
            Some(Value::Object(terms)) => {
                let mut terms = terms.clone();
                terms.insert("type".into(), "term".into());
                terms.insert("name".into(), "Expression".into());
                vec![Value::Object(terms)]
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "card_format_tests.rs"]
mod tests;
