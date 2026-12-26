//! The settings forms the phone has that make sense here, as the Kotlin app's SettingsPages.kt
//! and Form.kt: the card format's options and templates, marking words from Anki, the results,
//! Tatoeba's sentences, audio and translation. A form is a [Form] of [Row]s, a label and a
//! control each, sent to the window's page (form.js draws it); each control's change comes back
//! as [set] and is saved at once, for the profile in use, as the phone's settings pages do.
//! The lists beside them (audio sources, translation services, mark rules, profiles) are the
//! window's own messages ([crate::main_messages]).

use hiroi_core::anki::anki_settings::{self, AnkiSettings};
use hiroi_core::anki::card_format::CardFormat;
use hiroi_core::audio::audio_settings::{self, AudioSettings};
use hiroi_core::dictionary::dictionary_settings::{self, DictionarySettings};
use hiroi_core::marks::mark_settings;
use hiroi_core::translation::translation_service::TargetLanguage;
use hiroi_core::translation::translation_settings::{self, TranslationSettings};
use serde::Serialize;
use serde_json::Value as Json;

use crate::{desktop, marks, offline_examples, theme};

/// A form: its rows, under `title`, with a `note` under them
#[derive(Debug, Serialize)]
pub struct Form {
    pub section: &'static str,
    pub title: Option<&'static str>,
    pub rows: Vec<Row>,
    pub note: Option<&'static str>,
}

/// A row of a form: a label and its control (Form.kt's check, choice, number, text, area and
/// wide), each saving its setting `key` as it changes
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Row {
    Check {
        key: &'static str,
        label: &'static str,
        help: Option<&'static str>,
        value: bool,
    },
    /// Any of `options` (value, label), each a check box: the values chosen, in the options' order
    Several {
        key: &'static str,
        label: &'static str,
        help: Option<&'static str>,
        value: Vec<String>,
        options: Vec<(String, String)>,
    },
    /// A choice among `options` (value, label)
    Choice {
        key: &'static str,
        label: &'static str,
        help: Option<&'static str>,
        value: String,
        options: Vec<(String, String)>,
    },
    Number {
        key: &'static str,
        label: &'static str,
        help: Option<&'static str>,
        value: i32,
        min: i32,
        max: i32,
    },
    /// A line of text, saved when it's left or Enter is pressed
    Text {
        key: &'static str,
        label: &'static str,
        help: Option<&'static str>,
        value: String,
        placeholder: &'static str,
    },
    /// Several lines, saved when they're left
    Area {
        key: &'static str,
        label: &'static str,
        help: Option<&'static str>,
        value: String,
        rows: u32,
    },
    /// A button across both columns, whose click is the action `key`
    Button { key: &'static str, label: &'static str },
}

fn check(key: &'static str, label: &'static str, value: bool) -> Row {
    Row::Check {
        key,
        label,
        help: None,
        value,
    }
}

fn check_help(key: &'static str, label: &'static str, help: &'static str, value: bool) -> Row {
    Row::Check {
        key,
        label,
        help: Some(help),
        value,
    }
}

fn choice(key: &'static str, label: &'static str, help: Option<&'static str>, value: impl Into<String>, options: Vec<(String, String)>) -> Row {
    Row::Choice {
        key,
        label,
        help,
        value: value.into(),
        options,
    }
}

fn number(key: &'static str, label: &'static str, range: std::ops::RangeInclusive<i32>, value: i32) -> Row {
    Row::Number {
        key,
        label,
        help: None,
        value: value.clamp(*range.start(), *range.end()),
        min: *range.start(),
        max: *range.end(),
    }
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(v, l)| ((*v).to_owned(), (*l).to_owned())).collect()
}

/// "background" → "Background", as Kotlin's `replaceFirstChar(Char::uppercase)`
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The form of `section`; None if there's no such section
pub fn form(section: &str) -> Option<Form> {
    match section {
        "cardFormat" => Some(card_format()),
        "marks" => Some(marks_form()),
        "results" => Some(results()),
        "examples" => Some(examples()),
        "audio" => Some(audio()),
        "translation" => Some(translation()),
        _ => None,
    }
}

/// What a change did, beyond saving: a notice to show, sections whose forms are to be shown anew,
/// and rows of this one to show a value without saving it
#[derive(Debug, Default, Serialize)]
pub struct Changed {
    pub toast: Option<String>,
    pub reload: Vec<&'static str>,
    pub fill: Vec<(&'static str, String)>,
}

fn as_bool(value: &Json) -> Result<bool, String> {
    value.as_bool().ok_or_else(|| format!("{value} isn't true or false"))
}

fn as_str(value: &Json) -> Result<&str, String> {
    value.as_str().ok_or_else(|| format!("{value} isn't text"))
}

fn as_int(value: &Json, range: std::ops::RangeInclusive<i32>) -> Result<i32, String> {
    let n = value
        .as_i64()
        .or_else(|| value.as_f64().map(|it| it as i64))
        .or_else(|| value.as_str().and_then(|it| it.trim().parse().ok()))
        .ok_or_else(|| format!("{value} isn't a number"))?;
    Ok(n.clamp(i64::from(*range.start()), i64::from(*range.end())) as i32)
}

/// Saves `value` as setting `key` of `section`'s form (or does its action, for a button)
pub fn set(section: &str, key: &str, value: &Json) -> Result<Changed, String> {
    match section {
        "cardFormat" => set_card_format(key, value),
        "marks" => set_marks(key, value),
        "results" => set_results(key, value),
        "examples" => set_examples(key, value),
        "audio" => set_audio(key, value),
        "translation" => set_translation(key, value),
        _ => Err(format!("No settings {section}")),
    }
}

fn unknown(section: &str, key: &str) -> Result<Changed, String> {
    Err(format!("No setting {key} in {section}"))
}

// ---- The card format, beyond its deck, note type and fields ------------------------------------

/// Duplicates, screenshots, audio, glossaries and Yomitan's templates
fn card_format() -> Form {
    let store = desktop::anki();
    let anki = AnkiSettings::new(&*store);
    let format = anki.card_format();
    let screenshot_label = |it: &str| match it {
        "webp" => "WebP (a JPEG here)",
        "webp-lossless" => "Lossless WebP (a PNG here)",
        "png" => "PNG",
        _ => "JPEG",
    };
    Form {
        section: "cardFormat",
        title: Some("Card format"),
        rows: vec![
            check("checkForDuplicates", "Check for duplicates", format.check_for_duplicates),
            choice(
                "duplicateBehavior",
                "A duplicate",
                None,
                format.duplicate_behavior.clone(),
                pairs(&[
                    ("new", "is added as another note"),
                    ("prevent", "isn't added"),
                    ("overwrite", "overwrites the note"),
                ]),
            ),
            choice(
                "duplicateScope",
                "Duplicates in",
                None,
                format.duplicate_scope.clone(),
                pairs(&[
                    ("collection", "the whole collection"),
                    ("deck", "the deck"),
                    ("deck-root", "the deck's top deck"),
                ]),
            ),
            check_help(
                "checkAllModels",
                "Other note types too",
                "A note of another note type with the same first field is a duplicate too",
                format.check_all_models,
            ),
            check_help(
                "replaceNew",
                "Replace new notes",
                "A card replaces the note it duplicates while that note's cards are all new",
                format.replace_new,
            ),
            choice(
                "screenshotFormat",
                "Screenshot",
                None,
                anki.screenshot_format(),
                anki_settings::SCREENSHOT_FORMATS
                    .iter()
                    .map(|it| ((*it).to_owned(), screenshot_label(it).to_owned()))
                    .collect(),
            ),
            number("screenshotQuality", "Screenshot quality", 10..=100, anki.screenshot_quality()),
            check_help(
                "wordAudio",
                "Word audio",
                "{audio} gets the word's audio, from the audio sources",
                anki.word_audio(),
            ),
            check_help(
                "compactGlossaries",
                "Compact glossaries",
                "Yomitan's compact layout: no list around a single definition",
                anki.compact_glossaries(),
            ),
            check("compactTags", "Compact tags", anki.compact_tags()),
            check_help(
                "dedupStyles",
                "Dictionaries' styles once",
                "The dictionaries' stylesheets go into the note type's Styling instead of every card",
                anki.dedup_styles(),
            ),
            Row::Area {
                key: "fieldTemplates",
                label: "Field templates",
                help: Some("Yomitan's Handlebars templates; empty for Yomitan's own"),
                value: anki.field_templates().unwrap_or_default(),
                rows: 10,
            },
            Row::Button {
                key: "yomitanTemplates",
                label: "Yomitan's templates",
            },
        ],
        note: None,
    }
}

/// Yomitan's default field templates, the app's copy
const YOMITAN_TEMPLATES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../app/src/main/assets/yomitan/default-anki-field-templates.handlebars"
));

fn set_card_format(key: &str, value: &Json) -> Result<Changed, String> {
    let store = desktop::anki();
    let anki = AnkiSettings::new(&*store);
    let format = |change: &dyn Fn(&mut CardFormat)| {
        let mut format = anki.card_format();
        change(&mut format);
        anki.set_card_format(&format);
    };
    match key {
        "checkForDuplicates" => {
            let on = as_bool(value)?;
            format(&|it| it.check_for_duplicates = on);
        }
        "duplicateBehavior" => {
            let behavior = as_str(value)?.to_owned();
            format(&|it| it.duplicate_behavior = behavior.clone());
        }
        "duplicateScope" => {
            let scope = as_str(value)?.to_owned();
            format(&|it| it.duplicate_scope = scope.clone());
        }
        "checkAllModels" => {
            let on = as_bool(value)?;
            format(&|it| it.check_all_models = on);
        }
        "replaceNew" => {
            let on = as_bool(value)?;
            format(&|it| it.replace_new = on);
        }
        "screenshotFormat" => anki.set_screenshot_format(as_str(value)?),
        "screenshotQuality" => anki.set_screenshot_quality(as_int(value, 10..=100)?),
        "wordAudio" => anki.set_word_audio(as_bool(value)?),
        "compactGlossaries" => anki.set_compact_glossaries(as_bool(value)?),
        "compactTags" => anki.set_compact_tags(as_bool(value)?),
        "dedupStyles" => anki.set_dedup_styles(as_bool(value)?),
        "fieldTemplates" => {
            let text = as_str(value)?;
            anki.set_field_templates(Some(text).filter(|it| !it.trim().is_empty()));
        }
        "yomitanTemplates" => {
            // Shown in the field, to edit; kept as Yomitan's own until it's changed
            anki.set_field_templates(None);
            return Ok(Changed {
                toast: Some("Yomitan's templates: edit them to make them yours".into()),
                fill: vec![("fieldTemplates", YOMITAN_TEMPLATES.to_owned())],
                ..Changed::default()
            });
        }
        _ => return unknown("cardFormat", key),
    }
    Ok(Changed::default())
}

// ---- Marks -------------------------------------------------------------------------------------

fn marks_form() -> Form {
    let stores = marks::Stores::active();
    let settings = stores.settings();
    let on_screen = settings.on_screen();
    Form {
        section: "marks",
        title: None,
        rows: vec![
            check("enabled", "Mark words from Anki", settings.enabled()),
            Row::Text {
                key: "baseQuery",
                label: "Search",
                help: Some("Anki's search for the notes with your words, usually the deck"),
                value: settings.base_query(),
                placeholder: "\"deck:Japanese\"",
            },
            Row::Text {
                key: "fields",
                label: "Fields",
                help: Some("The fields with the word, separated by commas"),
                value: settings.fields().join(", "),
                placeholder: "Each note's first field",
            },
            choice(
                "syncMinutes",
                "Sync",
                None,
                settings.sync_minutes().to_string(),
                mark_settings::SYNC_MINUTES
                    .iter()
                    .map(|it| {
                        let label = if *it == 0 { "only when asked".to_owned() } else { format!("every {it} min") };
                        (it.to_string(), label)
                    })
                    .collect(),
            ),
            choice(
                "style",
                "Look",
                None,
                settings.style(),
                mark_settings::STYLES.iter().map(|it| ((*it).to_owned(), capitalized(it))).collect(),
            ),
            number("opacity", "Background strength (%)", 10..=80, settings.opacity()),
            choice(
                "onScreen",
                "Over the screen",
                None,
                if on_screen == mark_settings::ON_SCREEN_NOT_OCR { mark_settings::ON_SCREEN_ALL.to_owned() } else { on_screen },
                pairs(&[
                    (mark_settings::ON_SCREEN_ALL, "every box"),
                    (mark_settings::ON_SCREEN_TAPPED, "the box clicked"),
                    (mark_settings::ON_SCREEN_NONE, "none"),
                ]),
            ),
            choice(
                "furigana",
                "Furigana",
                None,
                settings.furigana(),
                pairs(&[
                    (mark_settings::FURIGANA_UNKNOWN, "over the words not in Anki"),
                    (mark_settings::FURIGANA_ALL, "over all words"),
                ]),
            ),
            check_help("conjugations", "Conjugated forms", "食べた is marked as 食べる", settings.conjugations()),
            check_help(
                "lookedUp",
                "Words looked up often",
                "Marked too while they're not in Anki",
                settings.looked_up(),
            ),
            number(
                "lookedUpMin",
                "Looked up at least",
                mark_settings::LOOKED_UP_MIN,
                settings.looked_up_min(),
            ),
            Row::Area {
                key: "fieldScript",
                label: "Field script",
                help: Some("JavaScript taking `note`, returning more words for it (AnkiMark's)"),
                value: settings.field_script(),
                rows: 5,
            },
        ],
        note: None,
    }
}

fn set_marks(key: &str, value: &Json) -> Result<Changed, String> {
    let stores = marks::Stores::active();
    let settings = stores.settings();
    match key {
        "enabled" => settings.set_enabled(as_bool(value)?),
        "baseQuery" => settings.set_base_query(as_str(value)?.trim()),
        "fields" => {
            let fields: Vec<String> = as_str(value)?
                .split(',')
                .map(str::trim)
                .filter(|it| !it.is_empty())
                .map(str::to_owned)
                .collect();
            settings.set_fields(&fields);
        }
        "syncMinutes" => settings.set_sync_minutes(as_int(value, 0..=i32::MAX)?),
        "style" => settings.set_style(as_str(value)?),
        "opacity" => settings.set_opacity(as_int(value, 10..=80)?),
        "onScreen" => settings.set_on_screen(as_str(value)?),
        "furigana" => settings.set_furigana(as_str(value)?),
        "conjugations" => settings.set_conjugations(as_bool(value)?),
        "lookedUp" => settings.set_looked_up(as_bool(value)?),
        "lookedUpMin" => settings.set_looked_up_min(as_int(value, mark_settings::LOOKED_UP_MIN)?),
        "fieldScript" => settings.set_field_script(as_str(value)?),
        _ => return unknown("marks", key),
    }
    Ok(Changed::default())
}

// ---- Results -----------------------------------------------------------------------------------

fn results() -> Form {
    let store = desktop::preferences("dictionaries");
    let settings = DictionarySettings::new(&*store);
    let all = desktop::dictionaries().dictionaries();
    let frequencies: Vec<String> = all.iter().filter(|it| it.frequencies > 0).map(|it| it.title.clone()).collect();
    let terms: Vec<String> = all.iter().filter(|it| it.terms > 0).map(|it| it.title.clone()).collect();
    // Until one is chosen (or if it was removed), the lists' average
    let mut sorting = pairs(&[
        ("", "the dictionaries' order"),
        (dictionary_settings::AVERAGE, "the average of the lists"),
    ]);
    sorting.extend(frequencies.iter().map(|it| (it.clone(), it.clone())));
    let sort = settings
        .sort_dictionary()
        .filter(|it| it.is_empty() || frequencies.contains(it))
        .unwrap_or_else(|| dictionary_settings::AVERAGE.to_owned());
    let mut main = pairs(&[("", "none")]);
    main.extend(terms.iter().map(|it| (it.clone(), it.clone())));
    Form {
        section: "results",
        title: Some("Results"),
        rows: vec![
            choice("sortDictionary", "Sort by", None, sort, sorting),
            check_help(
                "sortAscending",
                "Low values first",
                "On for ranks, off for counts of occurrences; the average is of ranks",
                settings.sort_ascending(),
            ),
            check_help(
                "kanaRanksInWordLists",
                "Rank words in lists by kana too",
                "A kanji card's words, Words with it, completions: count their ranks in kana (㋕), not only their spellings'",
                settings.kana_ranks_in_word_lists(),
            ),
            check("averageFrequencies", "Average frequencies", settings.average_frequencies()),
            choice(
                "resultGrouping",
                "Grouping",
                None,
                settings.result_grouping(),
                pairs(&[
                    ("split", "No grouping"),
                    ("group", "Group term-reading pairs"),
                    ("term", "Group by term"),
                    ("merge", "Group related terms"),
                ]),
            ),
            choice(
                "mainDictionary",
                "Main dictionary",
                Some("For Group related terms"),
                settings.main_dictionary(),
                main,
            ),
            choice(
                "theme",
                "Theme",
                Some("Hiroi's windows and results; new windows show it"),
                theme::mode().name(),
                theme::Mode::ALL
                    .iter()
                    .map(|it| (it.name().to_owned(), it.label().to_owned()))
                    .collect(),
            ),
            number("fontSize", "Font size", dictionary_settings::FONT_SIZES, settings.font_size()),
            number(
                "maxResults",
                "Results at most",
                dictionary_settings::MAX_RESULTS,
                settings.max_results(),
            ),
            number(
                "scanLength",
                "Characters scanned",
                dictionary_settings::SCAN_LENGTHS,
                settings.scan_length(),
            ),
            check("pitchAccentText", "Pitch accent as text", settings.pitch_accent_text()),
            check("pitchAccentPosition", "Pitch accent position", settings.pitch_accent_position()),
            check("pitchAccentGraph", "Pitch accent graph", settings.pitch_accent_graph()),
            Row::Area {
                key: "customCss",
                label: "Custom CSS",
                help: Some("For the results, as Yomitan's"),
                value: settings.custom_css(),
                rows: 5,
            },
        ],
        note: Some("New lookups show the changes."),
    }
}

fn set_results(key: &str, value: &Json) -> Result<Changed, String> {
    let store = desktop::preferences("dictionaries");
    let settings = DictionarySettings::new(&*store);
    match key {
        "sortDictionary" => {
            let db = desktop::dictionaries();
            settings.choose(&db, Some(as_str(value)?));
            // Choosing a list sets which way it sorts
            return Ok(Changed {
                reload: vec!["results"],
                ..Changed::default()
            });
        }
        "sortAscending" => settings.set_sort_ascending(as_bool(value)?),
        "kanaRanksInWordLists" => settings.set_kana_ranks_in_word_lists(as_bool(value)?),
        "averageFrequencies" => settings.set_average_frequencies(as_bool(value)?),
        "resultGrouping" => settings.set_result_grouping(as_str(value)?),
        "mainDictionary" => settings.set_main_dictionary(as_str(value)?),
        "theme" => {
            let name = as_str(value)?;
            let mode = theme::Mode::ALL
                .into_iter()
                .find(|it| it.name() == name)
                .ok_or_else(|| format!("No theme {name}"))?;
            theme::set_mode(mode);
        }
        "fontSize" => settings.set_font_size(as_int(value, dictionary_settings::FONT_SIZES)?),
        "maxResults" => settings.set_max_results(as_int(value, dictionary_settings::MAX_RESULTS)?),
        "scanLength" => settings.set_scan_length(as_int(value, dictionary_settings::SCAN_LENGTHS)?),
        "pitchAccentText" => settings.set_pitch_accent_text(as_bool(value)?),
        "pitchAccentPosition" => settings.set_pitch_accent_position(as_bool(value)?),
        "pitchAccentGraph" => settings.set_pitch_accent_graph(as_bool(value)?),
        "customCss" => settings.set_custom_css(as_str(value)?),
        _ => return unknown("results", key),
    }
    Ok(Changed::default())
}

// ---- Tatoeba's sentences -----------------------------------------------------------------------

fn examples() -> Form {
    Form {
        section: "examples",
        title: Some("Example sentences"),
        rows: vec![
            check_help(
                "enabled",
                "Keep Tatoeba's sentences here",
                "About 30 MB, for the results' examples and cards without the network; renewed monthly",
                offline_examples::enabled(),
            ),
            Row::Button {
                key: "download",
                label: "Download now",
            },
        ],
        note: None,
    }
}

fn set_examples(key: &str, value: &Json) -> Result<Changed, String> {
    match key {
        "enabled" => offline_examples::set_enabled(as_bool(value)?),
        "download" => offline_examples::download(),
        _ => return unknown("examples", key),
    }
    Ok(Changed::default())
}

// ---- Audio -------------------------------------------------------------------------------------

fn audio() -> Form {
    let store = desktop::preferences("audio");
    let settings = AudioSettings::new(&*store);
    Form {
        section: "audio",
        title: Some("Audio"),
        rows: vec![
            check("enabled", "🔊 with each result", settings.enabled()),
            check("autoPlay", "Play the first result's", settings.auto_play()),
            number("volume", "Volume (%)", 0..=100, settings.volume()),
            choice(
                "fallbackSound",
                "Without audio",
                None,
                settings.fallback_sound(),
                audio_settings::FALLBACK_SOUNDS
                    .iter()
                    .map(|it| ((*it).to_owned(), capitalized(it)))
                    .collect(),
            ),
        ],
        note: None,
    }
}

fn set_audio(key: &str, value: &Json) -> Result<Changed, String> {
    let store = desktop::preferences("audio");
    let settings = AudioSettings::new(&*store);
    match key {
        "enabled" => settings.set_enabled(as_bool(value)?),
        "autoPlay" => settings.set_auto_play(as_bool(value)?),
        "volume" => settings.set_volume(as_int(value, 0..=100)?),
        "fallbackSound" => settings.set_fallback_sound(as_str(value)?),
        _ => return unknown("audio", key),
    }
    Ok(Changed::default())
}

// ---- Translation -------------------------------------------------------------------------------

fn translation() -> Form {
    let store = desktop::preferences("translation");
    let settings = TranslationSettings::new(&*store);
    let mut form = Form {
        section: "translation",
        title: Some("Translation"),
        rows: vec![
            choice(
                "target",
                "Into",
                None,
                settings.target(),
                TargetLanguage::ALL
                    .iter()
                    .map(|it| (it.code.to_owned(), it.name.to_owned()))
                    .collect(),
            ),
            Row::Several {
                key: "more_targets",
                label: "Also into",
                help: Some(
                    "Each a button of its own beside 文A in the panel; the language above is the one translated into in the background, by a right click and for cards",
                ),
                value: settings.more_targets(),
                options: TargetLanguage::ALL
                    .iter()
                    .filter(|it| it.code != settings.target())
                    .map(|it| (it.code.to_owned(), it.name.to_owned()))
                    .collect(),
            },
            check_help(
                "auto",
                "Right away",
                "The block looked up in is translated as its results show, without 文A",
                settings.auto(),
            ),
            choice(
                "formality",
                "Formality",
                Some("DeepL's, for languages that have it"),
                settings.formality(),
                translation_settings::FORMALITIES
                    .iter()
                    .map(|it| ((*it).to_owned(), capitalized(it)))
                    .collect(),
            ),
        ],
        note: None,
    };
    // Only where LFM2 runs
    if crate::offline_translation::lfm2_unavailable().is_none() {
        form.rows.push(check_help(
            "background",
            "LFM2 in the background",
            "Every block's sentences translated by LFM2 as the overlay opens, shown instead of Firefox's translation once it's there (the processor for a second or so a block)",
            settings.background(),
        ));
    }
    form
}

fn set_translation(key: &str, value: &Json) -> Result<Changed, String> {
    let store = desktop::preferences("translation");
    let settings = TranslationSettings::new(&*store);
    match key {
        // "Also into" without it
        "target" => {
            settings.set_target(as_str(value)?);
            return Ok(Changed {
                reload: vec!["translation"],
                ..Changed::default()
            });
        }
        "more_targets" => {
            let codes: Vec<&str> = value
                .as_array()
                .ok_or_else(|| format!("{value} isn't a list"))?
                .iter()
                .filter_map(Json::as_str)
                .collect();
            settings.set_more_targets(&codes);
        }
        "auto" => settings.set_auto(as_bool(value)?),
        "formality" => settings.set_formality(as_str(value)?),
        "background" => settings.set_background(as_bool(value)?),
        _ => return unknown("translation", key),
    }
    Ok(Changed::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_as_kotlin_reads_them() {
        assert_eq!(as_int(&Json::from(150), 10..=100), Ok(100));
        assert_eq!(as_int(&Json::from("42"), 10..=100), Ok(42));
        assert!(as_int(&Json::from(true), 10..=100).is_err());
        assert_eq!(capitalized("background"), "Background");
        assert_eq!(capitalized(""), "");
    }

    #[test]
    fn templates_are_yomitans() {
        assert!(YOMITAN_TEMPLATES.contains("inline \"glossary\""));
    }
}
