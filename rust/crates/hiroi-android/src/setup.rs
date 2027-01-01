//! What the app's pages and settings ask of the Rust core besides lookups: the Anki page's markers
//! and their catalog, conjugation rows, example sources, a Yomitan settings export's card formats,
//! the note type's stylesheets and the deck's duplicates; What's new; the search page's plan for a
//! query; result tabs' flags; handwriting's kanji, and kanji written by hand found by their strokes;
//! a dictionary's update source and the update
//! check; whether a file is a collection; Tatoeba's sentences made into the phone's file. Kotlin's
//! side is RustSetup.kt.

use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use hiroi_core::anki::anki_markers;
use hiroi_core::anki::bzip2_input_stream::Bzip2InputStream;
use hiroi_core::anki::card_format::{CardFormat, yomitan_settings};
use hiroi_core::anki::deck_duplicates::{self, DeckWords};
use hiroi_core::anki::example_corpus::{self, ExampleCorpus};
use hiroi_core::anki::example_sentences;
use hiroi_core::anki::marked_glossary;
use hiroi_core::anki::marker_catalog::{self, Group};
use hiroi_core::anki::note_type_styles::NoteTypeStyles;
use hiroi_core::changelog::{self, Changelog, Version};
use hiroi_core::conjugation_table;
use hiroi_core::dictionary::dictionary_db::DictionaryDb;
use hiroi_core::dictionary::dictionary_updates;
use hiroi_core::dictionary::result_tabs;
use hiroi_core::dictionary::translator::Wildcard;
use hiroi_core::dictionary::{hiroi_collection, meanings};
use hiroi_core::japanese::handwriting::practice::{self, Side, Verdict};
use hiroi_core::japanese::handwriting::{Mistake, Point, Templates};
use hiroi_core::japanese::kana_table::{self, Group as KanaGroup};
use hiroi_core::japanese::stroke_forms::StrokeForms;
use hiroi_core::japanese::{japanese, romaji, text_variants, written_kanji};
use hiroi_core::share::zip_start;
use hiroi_core::stats::lookup_history;
use hiroi_core::text_index::{Utf16Indices, utf16_len};
use hiroi_core::translation::online_translation::Http;
use jni::objects::{JClass, JObject, JString};
use jni::{Env, EnvUnowned};
use serde_json::{Map, Value, json};

use crate::adapters::HttpSettings;
use crate::bridge::{Bridge, KotlinBridge, ask as tell};
use crate::cards::KotlinAnki;
use crate::{Error, Thrown};

fn failed(e: impl ToString) -> Error {
    Error::Failed(e.to_string())
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// Strokes written by hand as the app sends them: each one's x, y, x, y…
fn strokes(v: &Value) -> Vec<Vec<Point>> {
    v.as_array()
        .map(|strokes| {
            strokes
                .iter()
                .map(|s| {
                    let numbers: Vec<f32> = s.as_array().map(|a| a.iter().filter_map(|n| n.as_f64().map(|n| n as f32)).collect()).unwrap_or_default();
                    numbers.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Strokes as the app takes them: each one's x, y, x, y…
fn lines(strokes: &[Vec<Point>]) -> Vec<Vec<f32>> {
    strokes.iter().map(|s| s.iter().flat_map(|&(x, y)| [x, y]).collect()).collect()
}

fn number(args: &Value, key: &str) -> f32 {
    args.get(key).and_then(Value::as_f64).unwrap_or_default() as f32
}

/// Markers in order, each once
fn distinct(all: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    all.into_iter().filter(|m| seen.insert(m.clone())).collect()
}

fn group_index(group: Group) -> usize {
    [
        Group::Word,
        Group::Meaning,
        Group::Kanji,
        Group::Pronunciation,
        Group::Frequency,
        Group::Sentence,
        Group::Pictures,
        Group::Examples,
        Group::Other,
        Group::Own,
    ]
    .iter()
    .position(|g| *g == group)
    .unwrap_or(9)
}

/// Does what `kind` says with `args` (JSON), with the app's dictionaries `db`; its JSON:
/// - "markers" `{standard, templates, defaultTemplates}`: the markers a field can use, in the field
///   menu's order (Yomitan's standard ones, Hiroi's, {marked-glossary}'s, one per dictionary turned
///   on, the user's own inline templates)
/// - "unknownMarkers" `{format, templates}`: those of the card format (CardFormat's JSON) the
///   templates and dictionaries don't have
/// - "isMarker" `{value}`: whether it's one marker and nothing else; "kebab" `{name}`
/// - "catalog" `{markers, fields}`: `{groups: {marker: index of MarkerCatalog's Group},
///   descriptions: {marker: text}, suggestions: {field: [marker…]}}`
/// - "conjugationRows": `{rows: [[key, label]…], default: [key…]}`
/// - "exampleSources": `{sources, labels: {source: label}, downloads: [examples, furigana, audio]}`
///   (the addresses of Tatoeba's sentences the phone's file is made of)
/// - "yomitanFormats" `{json}`: a Yomitan settings export's card formats, `[{name, format, templates,
///   compactGlossaries, compactTags, screenshotFormat, screenshotQuality}]`
/// - "changelog" `{markdown, current, seen}`: `{html, updated, seen}` (the versions up to this one,
///   none without markdown; whether `seen` is older; `seen` as it should be kept, this one if it was
///   none)
/// - "search" `{typed, romaji, handed}`: `{text, wildcard: {query, literal, start, questionMarks} or
///   null, meaning, start}`: the text searched (kana for romaji), its wildcards, whether it's words
///   to search by meaning, and where a lookup starts (the Latin letters before its first Japanese one)
/// - "tabFlags" `{tabs}`: `{flags: {tab: emoji}, japanese}`
/// - "writtenKanji" `{candidates}`: the kanji handwriting's candidates are, in order
/// - "handwritingPrepare": gets the kanji by their strokes ready (handwriting's Templates); how many
/// - "handwritingKanji" `{strokes: [[x, y, x, y…]…], width, height, strict, count}`: `{kanji, wrong}`,
///   the kanji the strokes written in a pad width × height are likeliest to be, by their strokes,
///   and those of them written out of order or a stroke the other way round
/// - "handwritingCheck" `{strokes, width, height, kanji}`: `{mistakes: [{kind, written, stroke}],
///   strokes: [[x, y…]…], form}` (kind "order", "direction", "extra", "missing" or "shape"; form as
///   KanjiVG names the one compared, "" for the main one), or null if the kanji's strokes aren't known
/// - "practiceStroke" `{strokes, width, height, character}`: what the last stroke written is, the
///   ones before it right, `{verdict, stroke, as, side, meant: [x, y…], form, total, done}` (verdict
///   "right", "room" (right, but those after it don't fit in the box, at its `side`: "left", "top",
///   "right" or "bottom"), "direction", "order" (it's the character's stroke `as`), "shape" or
///   "extra"; stroke: the one meant, from 0, or for "room" the one to go on from, 0 to start
///   again), or null if the character's strokes aren't known
/// - "practiceCheck" `{strokes, width, height, character}`: as handwritingCheck, all of a character
///   written, kana too, without making every kanji's templates
/// - "practiceGuide" `{strokes, width, height, character}`: `{form, strokes: [[x, y…]…]}`, its
///   strokes where they'd be written after those so far, or null
/// - "practiceHas" `{characters}`: those whose strokes are known, in order, each once
/// - "practiceKana": `{rows: [{id, group, hiragana, katakana}], romaji: {kana: romaji}, other:
///   {kana: kana}}` (group "plain", "voiced", "small" or "alike"), only kana whose strokes are known
/// - "updateSource" `{summary}`: `{indexUrl, downloadUrl, revision}` or null
/// - "isCollection" `{head: [byte…]}`: whether a file starting so is a collection
/// - "examplesCount" `{file}`: the sentences in the phone's file, or null if it can't be opened
/// - "styles" `{model}`: the note type's stylesheets kept, `{sheets, needsApplying, changedSinceCopied,
///   section}`; "stylesCopied": the section was copied
///
/// Positions in text are UTF-16 units.
pub(crate) fn run(db: Option<&DictionaryDb>, styles: Option<&NoteTypeStyles>, kind: &str, args: &Value) -> Result<Value, Error> {
    let enabled = || db.map(DictionaryDb::enabled_dictionaries).unwrap_or_default();
    Ok(match kind {
        "markers" => {
            let default: HashSet<String> = anki_markers::inline_markers(text(args, "defaultTemplates")).into_iter().collect();
            let custom: Vec<String> = args
                .get("templates")
                .and_then(Value::as_str)
                .map(|t| {
                    anki_markers::inline_markers(t)
                        .into_iter()
                        .filter(|m| !default.contains(m))
                        .collect()
                })
                .unwrap_or_default();
            let all = strings(&args["standard"])
                .into_iter()
                .chain(anki_markers::HIROI_MARKERS.iter().cloned())
                .chain(marked_glossary::MARKERS.iter().map(|m| m.to_string()))
                .chain(anki_markers::dynamic_markers(&enabled()))
                .chain(custom);
            json!(distinct(all))
        }
        "unknownMarkers" => {
            let format = CardFormat::from_json(text(args, "format")).map_err(failed)?;
            json!(anki_markers::unknown_markers(&format, text(args, "templates"), &enabled()))
        }
        "isMarker" => {
            let value = text(args, "value");
            json!(
                anki_markers::MARKER
                    .find(value)
                    .is_some_and(|m| m.start() == 0 && m.end() == value.len())
            )
        }
        "kebab" => json!(anki_markers::kebab_case(text(args, "name"))),
        "catalog" => {
            let markers = strings(&args["markers"]);
            let groups: Map<String, Value> = markers
                .iter()
                .map(|m| (m.clone(), json!(group_index(marker_catalog::group(m)))))
                .collect();
            let descriptions: Map<String, Value> = markers
                .iter()
                .filter_map(|m| marker_catalog::description(m).map(|d| (m.clone(), json!(d))))
                .collect();
            let suggestions: Map<String, Value> = strings(&args["fields"])
                .into_iter()
                .map(|f| {
                    let s = marker_catalog::suggestions(&f, &markers);
                    (f, json!(s))
                })
                .collect();
            json!({ "groups": groups, "descriptions": descriptions, "suggestions": suggestions })
        }
        "conjugationRows" => {
            let mut default: Vec<&String> = conjugation_table::CARD_DEFAULT.iter().collect();
            default.sort();
            json!({ "rows": *conjugation_table::CARD_ROWS, "default": default })
        }
        "exampleSources" => {
            let labels: Map<String, Value> = example_sentences::SOURCES
                .iter()
                .map(|s| (s.to_string(), json!(example_sentences::label(s))))
                .collect();
            let downloads = [
                example_corpus::EXAMPLES_URL,
                example_corpus::FURIGANA_URL,
                example_corpus::AUDIO_URL,
            ];
            json!({ "sources": example_sentences::SOURCES, "labels": labels, "downloads": downloads })
        }
        "yomitanFormats" => {
            let formats = yomitan_settings::card_formats(text(args, "json")).map_err(failed)?;
            Value::Array(
                formats
                    .iter()
                    .map(|f| {
                        json!({
                            "name": f.name, "format": f.format.to_json(), "templates": f.templates,
                            "compactGlossaries": f.compact_glossaries, "compactTags": f.compact_tags,
                            "screenshotFormat": f.screenshot_format, "screenshotQuality": f.screenshot_quality,
                        })
                    })
                    .collect(),
            )
        }
        "changelog" => {
            let current = Version::parse(text(args, "current")).ok_or_else(|| failed("no version"))?;
            let seen = Version::parse(text(args, "seen")).unwrap_or(current);
            // No markdown: only the versions
            let html = match text(args, "markdown") {
                "" => String::new(),
                markdown => {
                    let all = Changelog::parse(markdown).map_err(failed)?;
                    let versions: Vec<_> = all.versions.iter().filter(|r| r.version <= current).cloned().collect();
                    changelog::html(&versions)
                }
            };
            json!({ "html": html, "updated": seen < current, "seen": seen.to_string() })
        }
        "search" => search(
            text(args, "typed"),
            args["romaji"].as_bool() == Some(true),
            args["handed"].as_bool() == Some(true),
        ),
        "tabFlags" => {
            let flags: Map<String, Value> = strings(&args["tabs"])
                .into_iter()
                .filter_map(|t| result_tabs::flag(&t).map(|f| (t, json!(f.emoji))))
                .collect();
            json!({ "flags": flags, "japanese": result_tabs::JAPANESE })
        }
        "writtenKanji" => json!(written_kanji::of_all(&strings(&args["candidates"]))),
        "handwritingPrepare" => json!(Templates::app().len()),
        "handwritingKanji" => {
            let found = Templates::app().candidates(
                &strokes(&args["strokes"]),
                number(args, "width"),
                number(args, "height"),
                args["strict"].as_bool().unwrap_or(false),
                args["count"].as_u64().unwrap_or(10) as usize,
            );
            let wrong: Vec<&str> = found.iter().filter(|c| c.mistakes > 0).map(|c| c.kanji.as_str()).collect();
            json!({"kanji": found.iter().map(|c| c.kanji.as_str()).collect::<Vec<_>>(), "wrong": wrong})
        }
        "handwritingCheck" | "practiceCheck" => {
            let character = if kind == "handwritingCheck" { text(args, "kanji") } else { text(args, "character") };
            // Practice checks only its character: no need to make them all
            let one;
            let templates = if kind == "handwritingCheck" {
                Templates::app()
            } else {
                one = Templates::of(StrokeForms::app(), [character]);
                &one
            };
            match templates.check(&strokes(&args["strokes"]), number(args, "width"), number(args, "height"), character) {
                None => Value::Null,
                Some(checked) => {
                    let mistakes: Vec<Value> = checked
                        .mistakes
                        .iter()
                        .map(|m| match *m {
                            Mistake::Order { written, stroke } => json!({"kind": "order", "written": written, "stroke": stroke}),
                            Mistake::Direction { written, stroke } => json!({"kind": "direction", "written": written, "stroke": stroke}),
                            Mistake::Extra { written } => json!({"kind": "extra", "written": written}),
                            Mistake::Missing { stroke } => json!({"kind": "missing", "stroke": stroke}),
                            Mistake::Shape { written, stroke } => json!({"kind": "shape", "written": written, "stroke": stroke}),
                        })
                        .collect();
                    json!({"mistakes": mistakes, "strokes": lines(&checked.strokes), "form": checked.form})
                }
            }
        }
        "practiceStroke" => match practice::check_stroke(&strokes(&args["strokes"]), number(args, "width"), number(args, "height"), text(args, "character")) {
            None => Value::Null,
            Some(c) => {
                let (verdict, of) = match c.verdict {
                    Verdict::Right => ("right", None),
                    Verdict::NoRoom { .. } => ("room", None),
                    Verdict::Direction => ("direction", None),
                    Verdict::Order { stroke } => ("order", Some(stroke)),
                    Verdict::Shape => ("shape", None),
                    Verdict::Extra => ("extra", None),
                };
                let side = match c.verdict {
                    Verdict::NoRoom { side } => Some(match side {
                        Side::Left => "left",
                        Side::Top => "top",
                        Side::Right => "right",
                        Side::Bottom => "bottom",
                    }),
                    _ => None,
                };
                let meant: Vec<f32> = c.meant.iter().flat_map(|&(x, y)| [x, y]).collect();
                json!({"verdict": verdict, "stroke": c.stroke, "as": of, "side": side, "meant": meant, "form": c.form, "total": c.total, "done": c.done})
            }
        },
        "practiceGuide" => practice::guide(&strokes(&args["strokes"]), number(args, "width"), number(args, "height"), text(args, "character"))
            .map_or(Value::Null, |g| json!({"form": g.form, "strokes": lines(&g.strokes)})),
        "practiceHas" => {
            let templates = StrokeForms::app();
            json!(distinct(strings(&args["characters"]).into_iter().filter(|c| templates.has(c))))
        }
        "practiceKana" => {
            let templates = StrokeForms::app();
            let rows: Vec<Value> = kana_table::rows()
                .into_iter()
                .map(|r| {
                    let known = |kana: Vec<&'static str>| kana.into_iter().filter(|k| templates.has(k)).collect::<Vec<_>>();
                    let group = match r.group {
                        KanaGroup::Plain => "plain",
                        KanaGroup::Voiced => "voiced",
                        KanaGroup::Small => "small",
                        KanaGroup::LookAlike => "alike",
                    };
                    json!({"id": r.id, "group": group, "hiragana": known(r.hiragana), "katakana": known(r.katakana)})
                })
                .collect();
            let all: Vec<&str> = kana_table::rows().into_iter().flat_map(|r| r.hiragana.into_iter().chain(r.katakana)).collect();
            let romaji: serde_json::Map<String, Value> = all.iter().filter_map(|k| Some((k.to_string(), json!(kana_table::romaji(k)?)))).collect();
            let other: serde_json::Map<String, Value> = all.iter().filter_map(|k| Some((k.to_string(), json!(kana_table::other_script(k)?)))).collect();
            json!({"rows": rows, "romaji": romaji, "other": other})
        }
        "updateSource" => dictionary_updates::source(args.get("summary").and_then(Value::as_str)).map_or(
            Value::Null,
            |s| json!({ "indexUrl": s.index_url, "downloadUrl": s.download_url, "revision": s.revision }),
        ),
        "isCollection" => {
            let head: Vec<u8> = args["head"]
                .as_array()
                .map(|a| a.iter().filter_map(|b| b.as_u64().map(|b| b as u8)).collect())
                .unwrap_or_default();
            let name = zip_start::first_entry(&mut io::Cursor::new(head)).map_err(failed)?;
            json!(name.as_deref() == Some(hiroi_collection::MANIFEST))
        }
        "styles" => {
            let styles = styles.ok_or_else(|| failed("no styles"))?;
            json!({
                "sheets": styles.sheets().len(),
                "needsApplying": styles.needs_applying(text(args, "model")),
                "changedSinceCopied": styles.changed_since_copied(),
                "section": styles.section(),
            })
        }
        "stylesCopied" => {
            styles.ok_or_else(|| failed("no styles"))?.copied().map_err(failed)?;
            Value::Null
        }
        "examplesCount" => ExampleCorpus::open(Path::new(text(args, "file"))).map_or(Value::Null, |c| json!(c.sentences())),
        _ => return Err(failed(format!("no such call: {kind}"))),
    })
}

/// The search page's plan for `typed` (see [run]'s "search")
fn search(typed: &str, as_romaji: bool, handed: bool) -> Value {
    let text = if as_romaji && romaji::has_romaji(typed) {
        romaji::to_kana(typed)
    } else {
        typed.to_string()
    };
    let at = Utf16Indices::new(&text);
    let wildcard = Wildcard::parse_with(&text, !handed)
        .map(|w| json!({ "query": w.query, "literal": w.literal(), "start": at.to_utf16(w.start()), "questionMarks": !handed }));
    let meaning = !typed.chars().any(japanese::is_japanese) && !meanings::words(typed).is_empty();
    let chars: Vec<char> = text.chars().collect();
    let start = chars.iter().position(|c| japanese::is_japanese(*c)).map(|first| {
        let mut start = first;
        while start > 0 && text_variants::is_latin(chars[start - 1]) {
            start -= 1;
        }
        at.to_utf16(start)
    });
    json!({ "text": text, "wildcard": wildcard, "meaning": meaning, "start": start, "length": utf16_len(&text) })
}

/// The words of the card format's deck, kept while the app runs, as the home screen looks for
/// duplicates each time it shows
static DECK_WORDS: LazyLock<tokio::sync::Mutex<DeckWords>> = LazyLock::new(Default::default);

/// What `kind` asks of Anki or the network, `kotlin` answering "anki.<method>" (AnkiBridge) and
/// told "progress"; its JSON, or the reason it failed:
/// - "duplicates" `{format}`: the deck's words with more than one note, `[{word, context, ids}]`
/// - "stylesApply" `{model}`: the note type's stylesheets put into it: whether that changed it, or null
/// - "updateCheck" `{sources: [[id, summary]…]}`: `{found: [[id, revision, downloadUrl]…], current:
///   [id…], failed: [[id, message]…], updatable}` (those with an update source, checked)
/// - "examplesBuild" `{examples, furigana, audio, out}`: Tatoeba's downloads made into the phone's
///   file, `progress` told `[done]` (0–1); how many sentences
pub(crate) async fn ask(
    kotlin: Arc<dyn Bridge>,
    http: impl Http,
    styles: &NoteTypeStyles,
    kind: &str,
    args: &Value,
) -> Result<Value, String> {
    let anki = KotlinAnki(kotlin.clone());
    match kind {
        "duplicates" => {
            let format = CardFormat::from_json(text(args, "format")).map_err(|e| e.to_string())?;
            // One check at a time: another goes on with what this one read
            let mut words = DECK_WORDS.lock().await;
            let found = deck_duplicates::find(&anki, &format, &mut words, lookup_history::now_millis()).await.map_err(|e| e.to_string())?;
            Ok(Value::Array(
                found
                    .iter()
                    .map(|d| json!({ "word": d.word, "context": d.context, "ids": d.ids }))
                    .collect(),
            ))
        }
        "stylesApply" => styles
            .apply(&anki, text(args, "model"))
            .await
            .map(|it| json!(it))
            .map_err(|e| e.to_string()),
        "updateCheck" => {
            let sources: Vec<(i64, dictionary_updates::Source)> = args["sources"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| Some((s.get(0)?.as_i64()?, dictionary_updates::source(s.get(1)?.as_str())?)))
                        .collect()
                })
                .unwrap_or_default();
            let updatable = sources.len();
            let checked = dictionary_updates::check_all(sources, &http).await;
            let found: Vec<Value> = checked
                .found
                .iter()
                .map(|(id, u)| json!([id, u.revision, u.download_url]))
                .collect();
            let failed: Vec<Value> = checked.failed.iter().map(|(id, e)| json!([id, e.to_string()])).collect();
            Ok(json!({ "found": found, "current": checked.current, "failed": failed, "updatable": updatable }))
        }
        "examplesBuild" => {
            let (examples, furigana, audio, out) = (
                text(args, "examples"),
                text(args, "furigana"),
                text(args, "audio"),
                text(args, "out"),
            );
            let open = |path: &str| std::fs::File::open(path).map(|it| io::BufReader::with_capacity(1 << 16, it));
            let build = || -> io::Result<usize> {
                let mut furigana = Bzip2InputStream::new(open(furigana)?)?;
                let mut audio = Bzip2InputStream::new(open(audio)?)?;
                example_corpus::build(
                    &|| open(examples).map(flate2::read::MultiGzDecoder::new),
                    Some(&mut furigana),
                    Some(&mut audio),
                    Path::new(out),
                    &|done| {
                        tell(&*kotlin, "progress", &json!([done]).to_string());
                    },
                )
            };
            build().map(|count| json!(count)).map_err(|e| e.to_string())
        }
        _ => Err(format!("no such request: {kind}")),
    }
}

// ---- JNI --------------------------------------------------------------------------------------------

/// `HiroiNative.setupRun(kind, args)`: [run] with the app's dictionaries; its JSON
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_setupRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let app = crate::app::app().ok();
        let answer = run(app.map(|a| &*a.db), app.map(|a| &*a.styles), &kind, &args)?;
        Ok(JString::from_str(env, answer.to_string())?)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.setupAsk(kind, args, kotlin)`: [ask] over the app's HTTP and note type styles; its
/// JSON, or a RuntimeException with the reason. Blocks: call it off the main thread.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_setupAsk<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
    kotlin: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let kotlin: Arc<dyn Bridge> = KotlinBridge::new(env, &kotlin)?.ok_or_else(|| failed("no bridge"))?;
        let app = crate::app::app()?;
        let answer = crate::runtime()
            .block_on(ask(kotlin, app.http.with(HttpSettings::UPDATES), &app.styles, &kind, &args))
            .map_err(Error::Failed)?;
        Ok(JString::from_str(env, answer.to_string())?)
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
