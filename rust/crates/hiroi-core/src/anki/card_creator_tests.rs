use std::sync::{Arc, Mutex};

use regex::Regex;
use serde_json::{Value, json};

use super::*;
use crate::anki::anki_connect::AnkiConnect;
use crate::anki::card_edits::Picture;
use crate::anki::card_format::field_map;
use crate::audio::word_audio;
use crate::dictionary::yomitan::{self, TermEntry, TermMeta};
use crate::stats::lookup_history::tests::TempDir;
use crate::translation::online_translation::HttpResponse;

/// Kotlin's `fetch` lambda as an [Http]: the bytes for a URL, or None for a failed request
pub(crate) struct FnHttp(Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>);

impl FnHttp {
    pub(crate) fn new(answer: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static) -> Self {
        FnHttp(Box::new(answer))
    }
}

impl Http for FnHttp {
    async fn request(&self, url: &str, _headers: &[(&str, &str)], _body: Option<&str>) -> io::Result<HttpResponse> {
        match (self.0)(url) {
            Some(bytes) => Ok(HttpResponse::new(200, bytes)),
            None => Err(io::Error::other("failed")),
        }
    }
}

/// Kotlin's default WordAudio, without a network
pub(crate) fn no_audio() -> WordAudio<FnHttp> {
    WordAudio::new(FnHttp::new(|_| None))
}

/// Runs a future to its end on a runtime of its own
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(future)
}

/// What Anki was asked, the note type's Styling and the error AnkiConnect gives for it
/// (AnkiConnect Android's), and note 7's Notes field
#[derive(Default)]
struct State {
    requests: Vec<Value>,
    styling: String,
    styling_error: Option<String>,
    notes: String,
}

type Shared = Arc<Mutex<State>>;

fn state() -> Shared {
    Arc::new(Mutex::new(State {
        styling: ".card { }".to_string(),
        ..Default::default()
    }))
}

/// Anki with one note, 食べる (id 7), whose fields are Word, Meaning and Notes (`notes`).
fn anki(state: &Shared) -> AnkiConnect<impl Fn(&str) -> String + Send + Sync + use<>> {
    let state = state.clone();
    AnkiConnect::with_transport(None, move |body: &str| {
        let request: Value = serde_json::from_str(body).unwrap();
        let mut state = state.lock().unwrap();
        state.requests.push(request.clone());
        let params = &request["params"];
        let result = match request["action"].as_str().unwrap() {
            "canAddNotes" => Value::Array(
                params["notes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| json!(n["fields"]["Word"].as_str().unwrap_or("") != "食べる"))
                    .collect(),
            ),
            "findNotes" => {
                if params["query"].as_str().unwrap().contains("Word:食べる") {
                    json!([7])
                } else {
                    json!([])
                }
            }
            "notesInfo" => json!([{"noteId": 7, "fields": {
                "Word": {"value": "食べる", "order": 0},
                "Meaning": {"value": "old meaning", "order": 1},
                "Notes": {"value": state.notes, "order": 2},
            }}]),
            "updateNoteFields" | "updateNoteTags" | "changeDeck" => Value::Null,
            "findCards" => json!([70, 71]),
            "addNote" => json!(42),
            "storeMediaFile" => params["filename"].clone(),
            "modelStyling" => match &state.styling_error {
                Some(error) => return json!({"result": null, "error": error}).to_string(),
                None => json!({"css": state.styling}),
            },
            "updateModelStyling" => {
                state.styling = params["model"]["css"].as_str().unwrap().to_string();
                Value::Null
            }
            other => panic!("unexpected action {other}"),
        };
        json!({"result": result, "error": null}).to_string()
    })
}

fn actions(state: &Shared) -> Vec<String> {
    state
        .lock()
        .unwrap()
        .requests
        .iter()
        .map(|r| r["action"].as_str().unwrap().to_string())
        .collect()
}

fn last(state: &Shared, action: &str) -> Value {
    state
        .lock()
        .unwrap()
        .requests
        .iter()
        .rev()
        .find(|r| r["action"] == action)
        .unwrap()
        .clone()
}

fn last_request(state: &Shared) -> Value {
    state.lock().unwrap().requests.last().unwrap().clone()
}

fn format() -> CardFormat {
    CardFormat::new(
        "Mining::Core",
        "Vocab",
        field_map(&[("Word", "{expression}"), ("Meaning", "new meaning"), ("Notes", "{selection}")]),
    )
}

/// What each pass of the renderer got: requirements and media (both None in the first pass).
type Passes = Arc<Mutex<Vec<(Option<Vec<Value>>, Option<Value>)>>>;

/// Stands in for Yomitan's templates: {expression} is the word; {selection} needs the
/// selection and sentence furigana, as Yomitan's markers report such needs, and shows what
/// was injected for them in the second pass.
fn renderer(
    format: &CardFormat,
    passes: &Passes,
) -> impl Fn(&CardData<'_>, Option<&[Value]>, Option<&Value>) -> RenderedNote + Send + Sync + use<> {
    let format = format.clone();
    let passes = passes.clone();
    move |data: &CardData<'_>, requirements: Option<&[Value]>, media: Option<&Value>| {
        passes.lock().unwrap().push((requirements.map(<[Value]>::to_vec), media.cloned()));
        let mut needs = Vec::new();
        let fields = format
            .fields
            .iter()
            .map(|(name, template)| {
                if template.contains("{selection}") {
                    needs.push(json!({"type": "popupSelectionText"}));
                    needs.push(json!({"type": "textFurigana", "text": data.text}));
                }
                let selection = media.and_then(|m| m["selectionText"].as_str()).unwrap_or("");
                (
                    name.clone(),
                    template
                        .replace("{expression}", &data.term.expression)
                        .replace("{selection}", selection),
                )
            })
            .collect();
        let all: Vec<&str> = format.fields.values().map(String::as_str).collect();
        let errors = if all.join(", ").contains("{x}") {
            vec!["Template render error for {x}".to_string()]
        } else {
            vec![]
        };
        RenderedNote::new(fields, errors, needs)
    }
}

fn term(word: &str) -> TermGroup {
    TermGroup::new(word, "", word, vec![], vec![], vec![])
}

fn chars(word: &str) -> usize {
    word.chars().count()
}

fn card(word: &str) -> CardData<'static> {
    CardData {
        parse: Arc::new(|t: &str| vec![vec![Segment::read(t, "よみ")]]),
        selection: "選択".into(),
        ..CardData::new(term(word), word, 0, chars(word))
    }
}

fn query(state: &Shared) -> String {
    last(state, "findNotes")["params"]["query"].as_str().unwrap().to_string()
}

fn fields(map: &[(&str, &str)]) -> IndexMap<String, String> {
    field_map(map)
}

fn markers(map: &[(&str, &str)], data: &CardData<'_>) -> (IndexMap<String, String>, Option<String>) {
    block_on(hiroi_markers(&fields(map), data))
}

fn marker(map: &[(&str, &str)], data: &CardData<'_>, field: &str) -> String {
    markers(map, data).0[field].clone()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_glossary_summary_has_a_line_for_each_language() {
    fn entry(glossary: &str, dictionary: &str) -> TermEntry {
        TermEntry {
            dictionary: dictionary.into(),
            ..TermEntry::new("新しい", "あたらしい", "", "adj-i", 0, glossary, 0, "")
        }
    }
    let term = TermGroup::new(
        "新しい",
        "あたらしい",
        "新しい",
        vec![],
        vec![entry("[\"new\", \"<novel>\"]", "Jitendex"), entry("[\"neu\"]", "Wadoku")],
        vec![],
    );
    let languages: IndexMap<String, String> = [("Jitendex", "en"), ("Wadoku", "de")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let fields = fields(&[("Short", "{glossary-summary}"), ("Plain", "{glossary-summary-plain}")]);
    let filled = block_on(hiroi_markers_with(&fields, &CardData::new(term.clone(), "", 0, 3), &languages)).0;
    assert_eq!(
        "<div class=\"hiroi-summary\"><div class=\"hiroi-summary-line\" lang=\"en\">new; &lt;novel&gt;</div>\
         <div class=\"hiroi-summary-line\" lang=\"de\"><span class=\"hiroi-summary-language\">DE</span> neu</div></div>",
        filled["Short"]
    );
    assert_eq!("new; &lt;novel&gt;<br>DE neu", filled["Plain"]);
    // Of the meanings marked, if some are; empty without any
    let marked = TermGroup {
        entries: vec![entry("[\"neu\"]", "Wadoku")],
        ..term.clone()
    };
    let data = CardData {
        marked: Some(marked),
        ..CardData::new(term, "", 0, 3)
    };
    assert_eq!("DE neu", block_on(hiroi_markers_with(&fields, &data, &languages)).0["Plain"]);
    assert_eq!(
        field_map(&[("Short", ""), ("Plain", "")]),
        block_on(hiroi_markers_with(&fields, &CardData::new(self::term("新しい"), "", 0, 3), &languages)).0
    );
}

#[test]
fn a_word_link_has_the_word_and_its_reading() {
    assert_eq!(
        "hiroi://word?term=%E9%A3%9F%E3%81%B9%E3%82%8B&reading=%E3%81%9F%E3%81%B9%E3%82%8B",
        word_link("食べる", "たべる")
    );
    assert_eq!("hiroi://word?term=%E3%81%99%E3%82%8B", word_link("する", "する"));
    assert_eq!("hiroi://word?term=a%20b", word_link("a b", ""));
}

#[tokio::test]
async fn finds_the_notes_each_term_would_duplicate() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let creator = CardCreator::new(format(), &anki, renderer(&format(), &passes), no_audio());
    assert_eq!(
        vec![vec![7], vec![]],
        creator.duplicates(&[term("食べる"), term("届く")], "").await.unwrap()
    );
    // One canAddNotes for all, with the headword in the first field as Yomitan checks it,
    // then a search only for the duplicate: in the note type, anywhere in the collection
    assert_eq!(strings(&["canAddNotes", "findNotes"]), actions(&state));
    assert_eq!("\"note:Vocab\" \"Word:食べる\"", query(&state));
    assert!(passes.lock().unwrap().is_empty(), "no rendering for the check");
}

#[tokio::test]
async fn searches_in_the_duplicate_scope() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let deck = CardFormat {
        duplicate_scope: "deck".into(),
        ..format()
    };
    CardCreator::new(deck.clone(), &anki, renderer(&deck, &passes), no_audio())
        .duplicates(&[term("食べる")], "")
        .await
        .unwrap();
    assert_eq!("\"deck:Mining::Core\" \"note:Vocab\" \"Word:食べる\"", query(&state));
    let root = CardFormat {
        duplicate_scope: "deck-root".into(),
        check_all_models: true,
        ..format()
    };
    CardCreator::new(root.clone(), &anki, renderer(&root, &passes), no_audio())
        .duplicates(&[term("食べる")], "")
        .await
        .unwrap();
    assert_eq!("\"deck:Mining\" \"Word:食べる\"", query(&state));
    let options = last(&state, "canAddNotes")["params"]["notes"][0]["options"].clone();
    assert_eq!("deck", options["duplicateScope"]);
    assert_eq!("Mining", options["duplicateScopeOptions"]["deckName"]);
    assert_eq!(true, options["duplicateScopeOptions"]["checkChildren"]);
}

fn context_format() -> CardFormat {
    CardFormat {
        fields: field_map(&[("Word", "{expression}"), ("Meaning", "new meaning"), ("Notes", "from the format")]),
        context_field: "Notes".into(),
        ..format()
    }
}

#[tokio::test]
async fn with_a_context_field_a_duplicate_has_the_same_context() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let context = context_format();
    let creator = CardCreator::new(context.clone(), &anki, renderer(&context, &passes), no_audio());
    let plain = CardCreator::new(format(), &anki, renderer(&format(), &passes), no_audio());
    let note = |context: &str| WordNote {
        id: 7,
        context: context.into(),
        studied: false,
    };
    // 食べる's note has no context: a card without one duplicates it, one with a context doesn't
    assert_eq!(
        vec![vec![7], vec![]],
        creator.duplicates(&[term("食べる"), term("届く")], "").await.unwrap()
    );
    assert_eq!(
        vec![Vec::<i64>::new()],
        creator.duplicates(&[term("食べる")], "hang").await.unwrap()
    );
    assert_eq!(vec![note("")], creator.word_notes(&term("食べる")).await.unwrap());
    // With one, the same context (as text, without the HTML) is the duplicate
    state.lock().unwrap().notes = "<b>hang</b>".into();
    assert_eq!(vec![vec![7]], creator.duplicates(&[term("食べる")], " hang ").await.unwrap());
    assert_eq!(vec![Vec::<i64>::new()], creator.duplicates(&[term("食べる")], "").await.unwrap());
    assert_eq!(vec![note("hang")], creator.word_notes(&term("食べる")).await.unwrap());
    assert!(creator.word_notes(&term("届く")).await.unwrap().is_empty());
    // Compared as typed: brackets kept, the HTML's entities and spaces as text
    state.lock().unwrap().notes = "hang [up]&nbsp;&amp; down".into();
    assert_eq!(
        vec![vec![7]],
        creator.duplicates(&[term("食べる")], "hang [up]  & down").await.unwrap()
    );
    let notes = creator.word_notes(&term("食べる")).await.unwrap();
    assert_eq!(1, notes.len());
    assert_eq!("hang [up] & down", notes[0].context);
    // Without a context field, a context changes nothing, and the notes have none
    assert_eq!(vec![vec![7]], plain.duplicates(&[term("食べる")], "multiply").await.unwrap());
    assert_eq!(vec![note("")], plain.word_notes(&term("食べる")).await.unwrap());
}

#[tokio::test]
async fn a_card_with_a_context_of_its_own_is_added_though_duplicates_are_prevented() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let context = CardFormat {
        duplicate_behavior: "prevent".into(),
        ..context_format()
    };
    state.lock().unwrap().notes = "hang".into();
    let creator = CardCreator::new(context.clone(), &anki, renderer(&context, &passes), no_audio());
    let add = async |edits: CardEdits| {
        let mut data = CardData {
            edits,
            ..CardData::new(term("食べる"), "食べる", 0, 3)
        };
        creator.add(&mut data, &Screenshots::default()).await
    };
    let added = || last(&state, "addNote")["params"]["note"].clone();
    assert_eq!(
        42,
        add(CardEdits {
            context: "multiply".into(),
            ..Default::default()
        })
        .await
        .unwrap()
        .note_id
    );
    // Anki only knows the first field, so it's told to add it; the context is all the field gets
    assert_eq!(true, added()["options"]["allowDuplicate"]);
    assert_eq!("multiply", added()["fields"]["Notes"]);
    // Without a context it's a note of its own too, as 食べる's has one; the field is empty
    add(CardEdits::default()).await.unwrap();
    assert_eq!("", added()["fields"]["Notes"]);
    // The same context is a duplicate
    let adds = actions(&state).iter().filter(|a| *a == "addNote").count();
    assert!(matches!(
        add(CardEdits {
            context: "hang".into(),
            ..Default::default()
        })
        .await,
        Err(Error::Duplicate)
    ));
    assert_eq!(adds, actions(&state).iter().filter(|a| *a == "addNote").count());
}

#[tokio::test]
async fn another_note_chosen_is_added_though_duplicates_are_prevented() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let prevented = CardFormat {
        duplicate_behavior: "prevent".into(),
        ..format()
    };
    let creator = CardCreator::new(prevented.clone(), &anki, renderer(&prevented, &passes), no_audio());
    let mut data = CardData::new(term("食べる"), "食べる", 0, 3);
    assert!(matches!(
        creator.add(&mut data, &Screenshots::default()).await,
        Err(Error::Duplicate)
    ));
    let mut data = CardData::new(term("食べる"), "食べる", 0, 3);
    assert_eq!(
        42,
        creator
            .add_with(&mut data, &Screenshots::default(), &never_cancelled, true)
            .await
            .unwrap()
            .note_id
    );
    assert_eq!(true, last(&state, "addNote")["params"]["note"]["options"]["allowDuplicate"]);
}

#[tokio::test]
async fn checks_nothing_when_turned_off() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let off = CardFormat {
        check_for_duplicates: false,
        ..format()
    };
    let creator = CardCreator::new(off.clone(), &anki, renderer(&off, &passes), no_audio());
    assert_eq!(vec![Vec::<i64>::new()], creator.duplicates(&[term("食べる")], "").await.unwrap());
    assert!(state.lock().unwrap().requests.is_empty());
}

#[tokio::test]
async fn takes_the_word_audio_from_the_panels_downloads() {
    let state = state();
    let anki = anki(&state);
    let format = CardFormat {
        fields: field_map(&[("Word", "{expression}"), ("Audio", "{audio}")]),
        ..format()
    };
    let fetched: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = fetched.clone();
    let audio = WordAudio::new(FnHttp::new(move |url| {
        log.lock().unwrap().push(url.to_string());
        Some(vec![1])
    }))
    .with_no_audio("");
    let renderer = |data: &CardData<'_>, _: Option<&[Value]>, media: Option<&Value>| {
        let needs = vec![json!({"type": "audio"})];
        let audio = media.and_then(|m| m["audio"].as_str()).unwrap_or("").to_string();
        RenderedNote::new(field_map(&[("Word", &data.term.expression), ("Audio", &audio)]), vec![], needs)
    };
    let panel: Arc<Mutex<Vec<AudioInfo>>> = Arc::default();
    let played = panel.clone();
    let download: DownloadAudio = Arc::new(move |info: AudioInfo| {
        played.lock().unwrap().push(info);
        Box::pin(std::future::ready(Some(vec![2])))
    });
    let mut data = CardData {
        download_audio: Some(download),
        ..CardData::new(TermGroup::new("届く", "とどく", "届く", vec![], vec![], vec![]), "届く", 0, 2)
    };
    CardCreator::new(format, &anki, renderer, audio)
        .add(&mut data, &Screenshots::default())
        .await
        .unwrap();
    // The panel's download (what it played, if it did), not one of the card's own
    assert_eq!(
        vec![Some(word_audio::jpod101_url("届く", "とどく"))],
        panel.lock().unwrap().iter().map(|i| i.url.clone()).collect::<Vec<_>>()
    );
    assert!(fetched.lock().unwrap().is_empty());
    let stored: Vec<Value> = state
        .lock()
        .unwrap()
        .requests
        .iter()
        .filter(|r| r["action"] == "storeMediaFile")
        .cloned()
        .collect();
    assert_eq!(1, stored.len());
    assert_eq!("hiroi_audio_届く_とどく.mp3", stored[0]["params"]["filename"]);
}

#[tokio::test]
async fn renders_twice_with_the_media_the_fields_need() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let added = CardCreator::new(format(), &anki, renderer(&format(), &passes), no_audio())
        .add(&mut card("届く"), &Screenshots::default())
        .await
        .unwrap();
    assert_eq!(42, added.note_id);
    // First pass without media; the second gets what the first asked for
    let passes = passes.lock().unwrap();
    assert_eq!(2, passes.len());
    assert_eq!(None, passes[0].1);
    let media = passes[1].1.clone().unwrap();
    assert_eq!("選択", media["selectionText"]);
    assert_eq!(json!({"text": "届く", "reading": "よみ"}), media["parsedText"]["届く"][0][0]);
    assert_eq!("選択", last_request(&state)["params"]["note"]["fields"]["Notes"]);
}

#[tokio::test]
async fn renders_once_without_media() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let format = CardFormat {
        fields: field_map(&[("Word", "{expression}"), ("Meaning", "{x}")]),
        ..format()
    };
    let added = CardCreator::new(format.clone(), &anki, renderer(&format, &passes), no_audio())
        .add(&mut card("届く"), &Screenshots::default())
        .await
        .unwrap();
    assert_eq!(strings(&["Template render error for {x}"]), added.errors);
    assert_eq!(1, passes.lock().unwrap().len());
}

#[tokio::test]
async fn overwrites_field_by_field_with_their_modes() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    // coalesce, Yomitan's default ("Fill if empty"): only the empty Notes gets the new value
    CardCreator::new(format(), &anki, renderer(&format(), &passes), no_audio())
        .overwrite(7, &mut card("食べる"), &Screenshots::default())
        .await
        .unwrap();
    let update = last_request(&state);
    assert_eq!("updateNoteFields", update["action"]);
    assert_eq!(7, update["params"]["note"]["id"]);
    assert_eq!(json!({"Notes": "選択"}), update["params"]["note"]["fields"]);

    let modes = CardFormat {
        overwrite_modes: field_map(&[("Meaning", "append"), ("Notes", "skip")]),
        ..format()
    };
    CardCreator::new(modes.clone(), &anki, renderer(&modes, &passes), no_audio())
        .overwrite(7, &mut card("食べる"), &Screenshots::default())
        .await
        .unwrap();
    assert_eq!(
        json!({"Meaning": "old meaningnew meaning"}),
        last_request(&state)["params"]["note"]["fields"]
    );
}

#[tokio::test]
async fn a_card_gets_what_was_chosen_for_it_by_hand() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let edits = CardEdits {
        hint: "said <sarcastically>\n{really}".into(),
        tags: strings(&["nsfw", "hiroi", "check"]),
        deck: Some("Mining::Manga".into()),
        fields: field_map(&[("Meaning", "my <own>\nmeaning"), ("Gone", "no such field")]),
        ..Default::default()
    };
    let mut data = CardData {
        selection: "選択".into(),
        edits: edits.clone(),
        ..CardData::new(term("届く"), "届く", 0, 2)
    };
    CardCreator::new(format(), &anki, renderer(&format(), &passes), no_audio())
        .add(&mut data, &Screenshots::default())
        .await
        .unwrap();
    let note = last(&state, "addNote")["params"]["note"].clone();
    // The field's text in place of the format's, as HTML; no field the note type hasn't
    assert_eq!(
        json!({"Word": "届く", "Meaning": "my &lt;own&gt;<br>meaning", "Notes": "選択"}),
        note["fields"]
    );
    assert_eq!("Mining::Manga", note["deckName"]);
    assert_eq!(json!(["hiroi", "nsfw", "check"]), note["tags"]);
    // {hint}, with no marker left in it
    assert_eq!(
        "said &lt;sarcastically&gt;<br>&#123;really}",
        hiroi_markers(&fields(&[("Hint", "{hint}")]), &data).await.0["Hint"]
    );
    assert_eq!("", hiroi_markers(&fields(&[("Hint", "{hint}")]), &card("届く")).await.0["Hint"]);

    // Overwriting: by the field's mode, as the format's value would; deck and tags stay the note's
    let modes = CardFormat {
        overwrite_modes: field_map(&[("Meaning", "overwrite")]),
        ..format()
    };
    let mut data = CardData {
        selection: "選択".into(),
        edits,
        ..CardData::new(term("食べる"), "食べる", 0, 3)
    };
    CardCreator::new(modes.clone(), &anki, renderer(&modes, &passes), no_audio())
        .overwrite(7, &mut data, &Screenshots::default())
        .await
        .unwrap();
    assert_eq!(
        json!({"Meaning": "my &lt;own&gt;<br>meaning", "Notes": "選択"}),
        last_request(&state)["params"]["note"]["fields"]
    );
}

#[tokio::test]
async fn overwriting_without_a_sentence_takes_the_old_one_off() {
    let state = state();
    let anki = anki(&state);
    state.lock().unwrap().notes = "old sentence".into();
    let with_sentence = CardFormat {
        fields: field_map(&[("Word", "{expression}"), ("Meaning", "new meaning"), ("Notes", "{sentence}")]),
        ..format()
    };
    let templates = with_sentence.fields.clone();
    let sentence_renderer = move |data: &CardData<'_>, _: Option<&[Value]>, _: Option<&Value>| {
        let fields = templates
            .iter()
            .map(|(name, t)| {
                (
                    name.clone(),
                    t.replace("{expression}", &data.term.expression)
                        .replace("{sentence}", &data.sentence().text),
                )
            })
            .collect();
        RenderedNote::new(fields, vec![], vec![])
    };
    let overwrite = async |format: CardFormat, sentence: Option<CardSentence>| {
        state.lock().unwrap().requests.clear();
        let mut data = CardData {
            edits: CardEdits::with_sentence(sentence),
            ..CardData::new(term("食べる"), "食べる。", 0, 3)
        };
        CardCreator::new(format, &anki, &sentence_renderer, no_audio())
            .overwrite(7, &mut data, &Screenshots::default())
            .await
            .unwrap();
    };
    let updated = || {
        state
            .lock()
            .unwrap()
            .requests
            .iter()
            .rev()
            .find(|r| r["action"] == "updateNoteFields")
            .map(|r| r["params"]["note"]["fields"].clone())
    };

    // Left off in the card's dialog: the field with only the sentence is emptied, whatever its mode says
    overwrite(with_sentence.clone(), Some(CardSentence::new("", 0))).await;
    assert_eq!(Some(json!({"Notes": ""})), updated());
    overwrite(
        CardFormat {
            overwrite_modes: field_map(&[("Notes", "coalesce-new")]),
            ..with_sentence.clone()
        },
        Some(CardSentence::new("", 0)),
    )
    .await;
    assert_eq!(Some(json!({"Notes": ""})), updated());
    // But not one that's never overwritten
    overwrite(
        CardFormat {
            overwrite_modes: field_map(&[("Notes", "skip")]),
            ..with_sentence.clone()
        },
        Some(CardSentence::new("", 0)),
    )
    .await;
    assert_eq!(None, updated());
    // The sentence around the word goes by the field's mode, as before: kept where there is one
    overwrite(with_sentence, None).await;
    assert_eq!(None, updated());
}

#[tokio::test]
async fn replacing_a_note_makes_it_the_card_as_it_would_be_added() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    state.lock().unwrap().notes = "old notes".into();
    // Even skipped, and emptied: every field as the card has it
    let replacing = CardFormat {
        fields: field_map(&[("Word", "{expression}"), ("Meaning", "new meaning")]),
        overwrite_modes: field_map(&[("Meaning", "skip")]),
        ..format()
    };
    let edits = CardEdits {
        tags: strings(&["manga"]),
        deck: Some("Mining::Manga".into()),
        ..Default::default()
    };
    let mut data = CardData {
        edits,
        ..CardData::new(term("食べる"), "食べる", 0, 3)
    };
    CardCreator::new(replacing.clone(), &anki, renderer(&replacing, &passes), no_audio())
        .overwrite_with(7, &mut data, &Screenshots::default(), &never_cancelled, true)
        .await
        .unwrap();
    let actions = actions(&state);
    let from = actions.iter().position(|a| a == "updateNoteFields").unwrap();
    assert_eq!(
        strings(&["updateNoteFields", "updateNoteTags", "findCards", "changeDeck"]),
        actions[from..]
    );
    assert_eq!(
        json!({"Meaning": "new meaning", "Notes": ""}),
        last(&state, "updateNoteFields")["params"]["note"]["fields"]
    );
    assert_eq!(json!(["hiroi", "manga"]), last(&state, "updateNoteTags")["params"]["tags"]);
    assert_eq!("Mining::Manga", last(&state, "changeDeck")["params"]["deck"]);
    assert_eq!(json!([70, 71]), last(&state, "changeDeck")["params"]["cards"]);
}

fn not_asked_for() -> Translate {
    translate_now(|_| panic!("not asked for"))
}

#[test]
fn a_translation_written_for_the_card_isnt_translated_again() {
    let data = CardData {
        translate: not_asked_for(),
        edits: CardEdits {
            translation: Some("It <rains>.".into()),
            ..Default::default()
        },
        ..CardData::new(term("雨"), "雨が降る。", 0, 1)
    };
    assert_eq!(
        (fields(&[("Back", "It &lt;rains&gt;.")]), None),
        markers(&[("Back", "{sentence-translation}")], &data)
    );
}

#[test]
fn a_card_without_a_sentence_has_no_translation() {
    let data = CardData {
        translate: not_asked_for(),
        edits: CardEdits::with_sentence(Some(CardSentence::new("", 0))),
        ..CardData::new(term("雨"), "雨が降る。", 0, 1)
    };
    assert_eq!("", data.sentence().text);
    assert_eq!(
        (fields(&[("Back", "[]")]), None),
        markers(&[("Back", "[{sentence-translation}]")], &data)
    );
}

#[test]
fn the_screenshot_markers_all_get_the_picture_chosen() {
    let full: Arc<dyn Screenshot> = Arc::new(|_: &str, _: i32| vec![1]);
    let region: Arc<dyn Screenshot> = Arc::new(|_: &str, _: i32| vec![2]);
    let picture: Arc<dyn Screenshot> = Arc::new(|_: &str, _: i32| vec![3]);
    let box_ = ScreenshotBox::new(1, 2, 3, 4, 10, 10);
    let picture_box = ScreenshotBox::new(0, 0, 1, 1, 5, 5);
    let screenshots = Screenshots::new(
        Some(full.clone()),
        Some(region.clone()),
        Some(picture.clone()),
        Some(box_),
        Some(picture_box),
    );
    let id = |s: &Option<Arc<dyn Screenshot>>| -> Option<*const ()> { s.as_ref().map(|s| Arc::as_ptr(s) as *const ()) };
    let all = |s: &Screenshots| (id(&s.full), id(&s.region), id(&s.picture), s.box_, s.picture_box);
    let (f, r, p) = (id(&Some(full.clone())), id(&Some(region.clone())), id(&Some(picture.clone())));
    assert_eq!(all(&screenshots), all(&screenshots.chosen(Picture::Format)));
    assert_eq!((None, None, None, None, None), all(&screenshots.chosen(Picture::None)));
    assert_eq!((f, f, f, Some(box_), Some(box_)), all(&screenshots.chosen(Picture::Screen)));
    assert_eq!((r, r, r, None, None), all(&screenshots.chosen(Picture::Region)));
    assert_eq!(
        (p, p, p, Some(picture_box), Some(picture_box)),
        all(&screenshots.chosen(Picture::Picture))
    );
    // No picture under the text: the whole screen
    let no_picture = Screenshots::new(Some(full), Some(region), None, Some(box_), None);
    assert_eq!((f, f, f, Some(box_), Some(box_)), all(&no_picture.chosen(Picture::Picture)));
}

#[test]
fn sentence_translation_only_when_a_field_has_it() {
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = asked.clone();
    let text = "昨日は晴れ。明日は雨が降る。";
    let data = CardData {
        translate: translate_now(move |t| {
            log.lock().unwrap().push(t.to_string());
            Ok("It will <rain> {tomorrow}.".into())
        }),
        ..CardData::new(term("雨"), text, 8, 9)
    };
    let (filled, error) = markers(&[("Word", "{expression}"), ("Back", "{sentence}<br>{sentence-translation}")], &data);
    // The sentence of the word, translated once for both passes, as HTML with no marker left in it
    assert_eq!(strings(&["明日は雨が降る。"]), *asked.lock().unwrap());
    assert_eq!("{sentence}<br>It will &lt;rain&gt; &#123;tomorrow}.", filled["Back"]);
    assert_eq!("{expression}", filled["Word"]);
    assert_eq!(None, error);
    markers(&[("Back", "{sentence-translation}")], &data);
    assert_eq!(1, asked.lock().unwrap().len());

    // Not asked for: no translation
    let untouched = CardData {
        translate: not_asked_for(),
        ..CardData::new(term("雨"), text, 8, 9)
    };
    assert_eq!(
        (fields(&[("Word", "{expression}")]), None),
        markers(&[("Word", "{expression}")], &untouched)
    );

    // Failed: empty, and why
    let failing = CardData {
        translate: translate_now(|_| Err("offline".into())),
        ..CardData::new(term("雨"), text, 8, 9)
    };
    let (empty, reason) = markers(&[("Back", "[{sentence-translation}]")], &failing);
    assert_eq!("[]", empty["Back"]);
    assert_eq!(Some("sentence-translation: offline".to_string()), reason);
}

fn kanji(character: &str, onyomi: &str, kunyomi: &str, meanings: &[&str], dictionary: &str) -> KanjiEntry {
    KanjiEntry {
        dictionary: dictionary.into(),
        ..KanjiEntry::new(character, onyomi, kunyomi, "", strings(meanings))
    }
}

fn meta(expression: &str, mode: &str, data: &str, dictionary: &str) -> TermMeta {
    TermMeta {
        dictionary: dictionary.into(),
        ..TermMeta::new(expression, mode, data)
    }
}

#[test]
fn fills_hirois_own_markers() {
    let term = TermGroup {
        kanji: vec![
            kanji("食", "", "", &[], "Empty"),
            kanji("食", "ショク ジキ", "く.う た.べる", &["eat", "food"], "KANJIDIC"),
            kanji("食", "ショク", "", &["食べる"], "Kanken"),
        ],
        ..TermGroup::new(
            "食べる",
            "たべる",
            "食べた",
            strings(&["-た", "no such step"]),
            vec![],
            vec![
                meta("食べる", "freq", "[300]", "JPDB"),
                meta("食べる", "freq", "[900]", "JPDB"),
                meta("食べる", "freq", "[5]", "Other"),
            ],
        )
    };
    let data = CardData {
        frequency_sort: Some(FrequencySort::new("JPDB", true)),
        screenshot_region: Some("hiroi_screenshot_region_1.png".into()),
        screenshot_picture: Some("hiroi_screenshot_picture_1.png".into()),
        screenshot_box: Some(ScreenshotBox::new(45, 1476, 1035, 1626, 1080, 2400)),
        screenshot_picture_box: Some(ScreenshotBox::new(0, 50, 500, 100, 1000, 500)),
        ..CardData::new(term.clone(), "昨日、{ラーメン}を\n食べた。", 5, 8)
    };
    let fields = [
        ("Kanji", "{kanji-meanings}|{kanji-readings}"),
        ("Conjugation", "{conjugation-description}"),
        ("Context", "{text-block}"),
        ("Rank", "{frequency-sort-rank}"),
        ("Picture", "{screenshot-region}"),
        ("Page", "{screenshot-picture}"),
        ("Box", "{screenshot-box}"),
        ("PictureBox", "{screenshot-picture-box}"),
        ("Word", "{expression}"),
    ];
    let (filled, error) = markers(&fields, &data);
    assert_eq!(None, error);
    // The first kanji dictionary that has something for the kanji
    assert_eq!("食: eat, food|食: On ショク、ジキ · Kun く.う、た.べる", filled["Kanji"]);
    assert_eq!(
        format!(
            "-た: {}<br>no such step",
            deinflector::description("-た").unwrap().replace('\n', " ")
        ),
        filled["Conjugation"]
    );
    assert_eq!("昨日、&#123;ラーメン}を<br>食べた。", filled["Context"]);
    // Ranks: the lowest of the sorting dictionary's; occurrence counts: the highest
    assert_eq!("300", filled["Rank"]);
    let counts = CardData {
        frequency_sort: Some(FrequencySort::new("JPDB", false)),
        ..CardData::new(term.clone(), "", 0, 0)
    };
    assert_eq!("900", marker(&fields, &counts, "Rank"));
    assert_eq!(r#"<img src="hiroi_screenshot_region_1.png">"#, filled["Picture"]);
    assert_eq!(r#"<img src="hiroi_screenshot_picture_1.png">"#, filled["Page"]);
    // Where the box is in the screenshot, in percent of it; nothing without a box
    assert_eq!("left: 4.17%; top: 61.5%; width: 91.67%; height: 6.25%;", filled["Box"]);
    assert_eq!("left: 0%; top: 10%; width: 50%; height: 10%;", filled["PictureBox"]);
    assert_eq!(
        "left: 0%; top: 0%; width: 100%; height: 10%;",
        ScreenshotBox::new(0, 0, 1080, 240, 1080, 2400).css()
    );
    assert_eq!("", marker(&fields, &CardData::new(term.clone(), "", 0, 0), "Box"));
    assert_eq!("{expression}", filled["Word"]);
    // Without a sorting dictionary or a region: empty
    let bare = markers(&fields, &CardData::new(term, "", 0, 0)).0;
    assert_eq!(("", ""), (bare["Rank"].as_str(), bare["Picture"].as_str()));
}

fn entry(expression: &str, reading: &str, rules: &str, definition_tags: &str) -> TermEntry {
    TermEntry {
        dictionary: "JMdict".into(),
        ..TermEntry::new(expression, reading, definition_tags, rules, 0, "[\"to eat\"]", 1, "")
    }
}

fn conjugations(term: &TermGroup, text: &str, rows: Option<HashSet<String>>) -> String {
    let mut data = CardData::new(term.clone(), text, 0, chars(text));
    if let Some(rows) = rows {
        data.conjugation_rows = rows;
    }
    marker(&[("Forms", "{conjugations}")], &data, "Forms")
}

#[test]
fn fills_the_conjugation_table() {
    let term = TermGroup::new(
        "食べる",
        "たべる",
        "食べた",
        strings(&["-た"]),
        vec![entry("食べる", "たべる", "v1", "")],
        vec![],
    );
    let table = conjugations(&term, "食べた", None);
    assert!(
        table.starts_with("<table class=\"conjugation-table\" data-kind=\"ichidan verb\" style=\"border-collapse: collapse;\">"),
        "{table}"
    );
    // The form looked up in bold, the polite ones fainter
    assert!(
        table.contains("<div class=\"plain\"><b class=\"looked-up\">食べた</b></div>"),
        "{table}"
    );
    assert!(
        table.contains("<div class=\"polite\" style=\"opacity: 0.65;\">食べませんでした</div>"),
        "{table}"
    );
    // The forms' descriptions as tooltips, without the more forms nor anything to tap
    assert!(
        table.contains("<th style=\"padding: 1px 12px 1px 0; vertical-align: top; text-align: left; font-weight: normal; opacity: 0.65;\" title=\"&quot;Can&quot;: "),
        "{table}"
    );
    assert!(
        !(table.contains("conjugation-more") || table.contains("onclick") || table.contains("form-info")),
        "{table}"
    );
    // A verb's transitive or intransitive partner
    let aku = TermGroup::new(
        "開く",
        "あく",
        "開いた",
        strings(&["-た"]),
        vec![entry("開く", "あく", "v5", "")],
        vec![],
    );
    let pair = conjugations(&aku, "開いた", None);
    assert!(
        pair.starts_with("<div class=\"verb-pair\" style=\"margin-bottom: 0.3em; opacity: 0.8;\">Intransitive (no object) · transitive: <span lang=\"ja\">開ける</span> <span class=\"guessed\" style=\"opacity: 0.65; font-size: 0.85em;\">(guessed)</span></div><table"),
        "{pair}"
    );
    // A word that doesn't conjugate: empty
    let noun = TermGroup::new("猫", "ねこ", "猫", vec![], vec![entry("猫", "ねこ", "", "")], vec![]);
    assert_eq!("", conjugations(&noun, "猫", None));
    // Two tables, each under what it's for, if the rows chosen have both: the な-adjective's have none by default
    let shinpai = TermGroup::new(
        "心配",
        "しんぱい",
        "心配した",
        strings(&["する", "-た"]),
        vec![entry("心配", "しんぱい", "", "adj-na n vs")],
        vec![],
    );
    let mut rows = conjugation_table::CARD_DEFAULT.clone();
    rows.insert("adj-na:Before a noun".into());
    let both = conjugations(&shinpai, "心配した", Some(rows));
    assert!(
        both.starts_with("<div class=\"conjugation-kind\" style=\"margin-top: 0.5em; opacity: 0.65;\">する verb</div><table"),
        "{both}"
    );
    assert!(
        both.contains("<div class=\"conjugation-kind\" style=\"margin-top: 0.5em; opacity: 0.65;\">な-adjective</div><table"),
        "{both}"
    );
    assert!(both.contains("<b class=\"looked-up\">心配した</b>"), "{both}");
    let one = conjugations(&shinpai, "心配した", None);
    assert!(!(one.contains("conjugation-kind") || one.contains("心配だ")), "{one}");
}

#[test]
fn puts_only_the_chosen_conjugations_on_the_card() {
    let term = TermGroup::new(
        "待つ",
        "まつ",
        "待った",
        strings(&["-た"]),
        vec![entry("待つ", "まつ", "v5", "")],
        vec![],
    );
    let card = |rows: Option<HashSet<String>>| conjugations(&term, "待った", rows);
    let row = Regex::new(r"<tr><th[^>]*>([^<]+)").unwrap();
    // By default the forms where it changes, not those made from them, nor the guessed keigo
    let default = card(None);
    let rows: Vec<&str> = row.captures_iter(&default).map(|m| m.get(1).unwrap().as_str()).collect();
    assert_eq!(vec!["Present", "Past", "て-form", "Volitional", "Potential"], rows);
    assert!(
        !(default.contains("お待ちになる") || default.contains("待たれる") || default.contains("待っている")),
        "{default}"
    );
    // A verb's own keigo words are
    let tabemasu = TermGroup::new(
        "食べる",
        "たべる",
        "食べる",
        vec![],
        vec![entry("食べる", "たべる", "v1", "")],
        vec![],
    );
    assert!(conjugations(&tabemasu, "食べる", None).contains("召し上がる"));
    // Chosen rows, more forms after the others; nothing chosen of it: empty
    let chosen = card(Some(
        ["verb:Past", "verb:Honorific (guessed)", "more:Progressive (ている)"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
    ));
    assert_eq!(
        vec!["Past", "Honorific", "Progressive (ている)"],
        row.captures_iter(&chosen)
            .map(|m| m.get(1).unwrap().as_str().trim())
            .collect::<Vec<_>>()
    );
    assert!(chosen.contains("お待ちになる") && chosen.contains("(guessed)"), "{chosen}");
    assert_eq!("", card(Some(HashSet::from(["adj-i:Present".to_string()]))));
    // Every row there is can be chosen, and the defaults are among them
    let keys: Vec<&str> = conjugation_table::CARD_ROWS.iter().map(|(k, _)| k.as_str()).collect();
    assert!(
        conjugation_table::CARD_DEFAULT.iter().all(|d| keys.contains(&d.as_str())),
        "{keys:?}"
    );
    // The keigo rows where the table has them: own words, then guessed
    let from = keys.iter().position(|k| *k == "verb:Causative-passive").unwrap();
    let to = keys.iter().position(|k| *k == "verb:ます-stem").unwrap();
    assert_eq!(
        vec![
            "verb:Causative-passive",
            "verb:Honorific",
            "verb:Humble",
            "verb:Honorific (guessed)",
            "verb:Humble (guessed)",
            "verb:ます-stem"
        ],
        keys[from..=to]
    );
    assert!(
        [
            "verb:Causative-passive",
            "verb:Humble (guessed)",
            "more:Done and so (てある)",
            "more:Command, written (よ)",
            "adj-na:Adverb",
            "more:Become (なる)"
        ]
        .iter()
        .all(|k| keys.contains(k)),
        "{keys:?}"
    );
}

#[test]
fn fills_the_text_around_the_word_and_the_time() {
    // The word 食べ in a text block of two lines, spaces around it
    let text = "  昨日、ラーメンを\n食べた。今日は{寿司}。  ";
    let start = text.chars().collect::<Vec<_>>().windows(2).position(|w| w == ['食', 'べ']).unwrap();
    let data = CardData {
        playback_time: "12:34".into(),
        hiroi_version: "0.1.0 (7e3b759)".into(),
        now: Arc::new(|| LocalDateTime::new(2026, 11, 26, 9, 5, 30)),
        comment: "<i>ate</i> {it}\ntoday".into(),
        ..CardData::new(term("食べる"), text, start, start + 2)
    };
    let fields = [
        ("Before", "{text-block-prefix}"),
        ("After", "{text-block-suffix}"),
        ("Added", "{local-time}"),
        ("At", "{playback-time}"),
        ("By", "{hiroi-version}"),
        ("Comment", "{comment}"),
        ("Link", "{word-link}"),
    ];
    let filled = markers(&fields, &data).0;
    assert_eq!("昨日、ラーメンを<br>", filled["Before"]);
    assert_eq!("た。今日は&#123;寿司}。", filled["After"]);
    assert_eq!("2026-11-26 09:05", filled["Added"]);
    assert_eq!("12:34", filled["At"]);
    assert_eq!("0.1.0 (7e3b759)", filled["By"]);
    assert_eq!("&lt;i&gt;ate&lt;/i&gt; &#123;it}<br>today", filled["Comment"]);
    // A link to the word, as HTML for an href
    assert_eq!(
        word_link(&data.term.expression, &data.term.reading).replace('&', "&amp;"),
        filled["Link"]
    );
    assert_eq!(
        "",
        marker(&fields, &CardData::new(term("食べる"), text, start, start + 2), "Comment")
    );
    assert_eq!("", marker(&fields, &CardData::new(term("食べる"), text, start, start + 2), "At"));
}

#[test]
fn links_to_the_section_and_to_where_the_link_the_word_is_in_goes() {
    let text = "江戸時代は江戸幕府の時代。";
    let start = 5;
    let data = CardData {
        url: "https://ja.wikipedia.org/wiki/江戸時代".into(),
        section_url: Some("https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9".into()),
        link_url: "https://ja.wikipedia.org/wiki/江戸幕府?a=1&b=2".into(),
        ..CardData::new(term("江戸幕府"), text, start, start + 4)
    };
    let fields = [
        ("Section", "{section-url}"),
        ("SectionPlain", "{section-url-plain}"),
        ("Link", "{link-url}"),
        ("LinkPlain", "{link-url-plain}"),
    ];
    let filled = markers(&fields, &data).0;
    assert_eq!(
        "<a href=\"https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9\">https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9</a>",
        filled["Section"]
    );
    assert_eq!("https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9", filled["SectionPlain"]);
    assert_eq!(
        "<a href=\"https://ja.wikipedia.org/wiki/江戸幕府?a=1&amp;b=2\">https://ja.wikipedia.org/wiki/江戸幕府?a=1&amp;b=2</a>",
        filled["Link"]
    );
    assert_eq!("https://ja.wikipedia.org/wiki/江戸幕府?a=1&amp;b=2", filled["LinkPlain"]);
    // Without a heading, the section is the page; outside a link or a page, nothing
    let page = CardData {
        url: "https://ja.wikipedia.org/wiki/江戸時代".into(),
        ..CardData::new(term("江戸幕府"), text, start, start + 4)
    };
    assert_eq!("https://ja.wikipedia.org/wiki/江戸時代", marker(&fields, &page, "SectionPlain"));
    assert_eq!(
        self::fields(&[("Section", ""), ("SectionPlain", ""), ("Link", ""), ("LinkPlain", "")]),
        markers(&fields, &CardData::new(term("江戸幕府"), text, start, start + 4)).0
    );
}

#[test]
fn the_sentences_furigana_is_the_pages_where_it_wrote_some() {
    let text = "吾輩は猫である。名前はまだ無い。名前は";
    let start = 8;
    // Hiroi's own readings: one word each, read よみ
    let parse = |t: &str| vec![vec![Segment::read(t, "よみ")]];
    let data = CardData {
        parse: Arc::new(parse),
        rubies: vec![Ruby::new(0, 2, "わがはい"), Ruby::new(8, 10, "なまえ"), Ruby::new(16, 18, "なまえ")],
        ..CardData::new(term("名前"), text, start, start + 2)
    };
    assert_eq!("名前はまだ無い。", data.sentence().text);
    assert_eq!(
        vec![vec![Segment::read("名前", "なまえ"), Segment::kana("はまだ無い。")]],
        data.furigana(&data.sentence().text)
    );
    // A text from elsewhere in it: where it's nearest the word
    assert_eq!(
        vec![vec![Segment::read("名前", "なまえ"), Segment::kana("は")]],
        data.furigana("名前は")
    );
    // One that isn't in it, or a card without the page's furigana: Hiroi's readings
    assert_eq!(parse("犬"), data.furigana("犬"));
    let plain = CardData {
        parse: Arc::new(parse),
        ..CardData::new(term("名前"), text, start, start + 2)
    };
    assert_eq!(parse(&data.sentence().text), plain.furigana(&data.sentence().text));
}

#[test]
fn fills_the_kanji_glossary_with_every_kanji_dictionary() {
    let parts = KanjiParts::new("働\t⿰亻動\t1\n動\t⿰重力\t1\n");
    let frequency = vec![("Freq".to_string(), yomitan::Frequency::new(Some(500), "500"))];
    let term = TermGroup {
        kanji: vec![
            KanjiEntry {
                frequencies: frequency.clone(),
                stats: r#"{"strokes": "13", "grade": "4"}"#.into(),
                ..kanji("働", "ドウ", "はたら.く", &["work"], "KANJIDIC")
            },
            KanjiEntry {
                frequencies: frequency,
                ..kanji("働", "", "", &["labour", "{x}"], "Other")
            },
        ],
        ..TermGroup::new("働動", "", "働動", vec![], vec![], vec![])
    };
    let data = CardData {
        kanji_parts: Some(&parts),
        aliases: field_map(&[("Other", "Mine")]),
        ..CardData::new(term, "", 0, 2)
    };
    let glossary = marker(&[("Kanji", "{kanji-glossary}")], &data, "Kanji");
    // A box for each kanji in the word's order: 動 has no dictionary, only its parts
    let boxes: Vec<&str> = glossary.split("<div class=\"kanji-card\"").skip(1).collect();
    assert_eq!(2, boxes.len());
    assert!(boxes[0].contains(">働</div>") && boxes[1].contains(">動</div>"), "{}", boxes[0]);
    // Every kanji dictionary's meanings, readings and numbers on their own, in their order, by their names
    let first = boxes[0];
    let kanjidic = first.find("<div class=\"kanji-dictionary\" data-dictionary=\"KANJIDIC\"").unwrap();
    assert!(
        kanjidic < first.find("<div class=\"kanji-dictionary\" data-dictionary=\"Other\"").unwrap(),
        "{first}"
    );
    assert!(
        first.contains(">KANJIDIC</span> <span class=\"kanji-meaning\">work</span></div>"),
        "{first}"
    );
    assert!(
        first.contains(">Mine</span> <span class=\"kanji-meaning\">labour</span>, <span class=\"kanji-meaning\">&#123;x}</span></div>"),
        "{first}"
    );
    // Each item says what it is, a reading also which one it is in any dictionary
    assert!(
        first.contains(
            "<b>On</b> <span class=\"kanji-reading\" data-kind=\"on\" data-key=\"どう\">ドウ</span> · <b>Kun</b> <span class=\"kanji-reading\" data-kind=\"kun\" data-key=\"はたら\">はたら.く</span>"
        ),
        "{first}"
    );
    assert!(
        first.contains(
            "<span class=\"kanji-number\" data-stat=\"strokes\">13 strokes</span> · <span class=\"kanji-number\" data-stat=\"grade\">grade 4</span>"
        ),
        "{first}"
    );
    // The frequency dictionaries' ranks once, not with each kanji dictionary
    assert_eq!(1, first.matches(">Freq 500</span>").count(), "{first}");
    assert!(first.contains("<div class=\"kanji-frequencies\""), "{first}");
    assert!(first.contains("Parts</b> 亻(人) + 動</div>"), "{first}");
    assert!(
        boxes[1].contains("Parts</b> 重 + 力</div>") && boxes[1].contains("Used in</b> 働</div>"),
        "{}",
        boxes[1]
    );
    assert!(!glossary.contains("<details"), "{glossary}");
    // Without kanji, empty
    assert_eq!(
        "",
        marker(
            &[("Kanji", "{kanji-glossary}")],
            &CardData::new(self::term("たべる"), "", 0, 3),
            "Kanji"
        )
    );
}

#[test]
fn marks_jpdbs_readings_words_and_parts_in_the_kanji_glossary() {
    // JPDB Kanji: all readings in the kun field with their share of words, words in place of meanings, then its parts
    let jpdb = KanjiEntry {
        stats: r#"{"漢字検定": "6"}"#.into(),
        ..kanji(
            "損",
            "",
            "そん(68%) そこ(29%) ぞん(1%) ぞこ",
            &["損", "損ねる", "", "漢字分解:", "扌 員"],
            "JPDB Kanji",
        )
    };
    let term = TermGroup {
        kanji: vec![jpdb],
        ..TermGroup::new("損", "そん", "損", vec![], vec![], vec![])
    };
    let glossary = marker(&[("Kanji", "{kanji-glossary}")], &CardData::new(term.clone(), "", 0, 1), "Kanji");
    assert!(
        glossary.contains(
            "<b>Readings</b> <span class=\"kanji-reading\" data-kind=\"usage\" data-key=\"そん\" data-share=\"68\">そん</span> <span class=\"kanji-share\">68%</span>、"
        ),
        "{glossary}"
    );
    assert!(
        glossary.contains("<span class=\"kanji-reading\" data-kind=\"usage\" data-key=\"ぞこ\">ぞこ</span></div>"),
        "{glossary}"
    );
    assert!(
        glossary.contains("<b>Words</b> <span class=\"kanji-word\">損</span>、<span class=\"kanji-word\">損ねる</span></div>"),
        "{glossary}"
    );
    assert!(
        glossary.contains("<div class=\"kanji-note\" data-label=\"漢字分解\" lang=\"ja\"")
            && glossary.contains("<b>漢字分解</b> 扌 員</div>"),
        "{glossary}"
    );
    assert!(glossary.contains("data-stat=\"漢字検定\">Kanken 6</span>"), "{glossary}");
    assert!(!glossary.contains("kanji-meaning\""), "{glossary}");
    // {kanji-meanings} has no meanings from it, {kanji-readings} its readings in words, there being no on or kun
    let lines = markers(
        &[("Meanings", "{kanji-meanings}"), ("Readings", "{kanji-readings}")],
        &CardData::new(term, "", 0, 1),
    )
    .0;
    assert_eq!("", lines["Meanings"]);
    assert_eq!("損: Readings そん(68%)、そこ(29%)、ぞん(1%)、ぞこ", lines["Readings"]);
}

#[test]
fn folds_the_kanji_built_with_a_kanji_after_the_first() {
    // 木 is part of more kanji than a card shows: the rest are folded
    let users: String = (1..=kanji_cards::USED_IN as u32 + 2)
        .map(|i| format!("{}\t⿰木口\t1\n", char::from_u32('一' as u32 + i).unwrap()))
        .collect();
    let parts = KanjiParts::new(&users);
    let data = CardData {
        kanji_parts: Some(&parts),
        ..CardData::new(term("木"), "", 0, 1)
    };
    let glossary = marker(&[("Kanji", "{kanji-glossary}")], &data, "Kanji");
    assert!(
        glossary.contains("<summary style=\"display: inline; cursor: pointer; opacity: 0.7;\">+2</summary>"),
        "{glossary}"
    );
}

#[test]
fn fills_the_kanji_parts() {
    let parts = KanjiParts::new("働\t⿰亻動\t1\n動\t⿰重力\t1\n");
    let data = CardData {
        kanji_parts: Some(&parts),
        ..CardData::new(term("働動"), "", 0, 2)
    };
    assert_eq!(
        "働: 亻(人) + 動<br>動: 重 + 力",
        marker(&[("Parts", "{kanji-parts}")], &data, "Parts")
    );
    // Kanji without parts are left out; without the data, empty
    let tree = CardData {
        kanji_parts: Some(&parts),
        ..CardData::new(term("木"), "", 0, 1)
    };
    assert_eq!("", marker(&[("Parts", "{kanji-parts}")], &tree, "Parts"));
    assert_eq!(
        "",
        marker(&[("Parts", "{kanji-parts}")], &CardData::new(term("働"), "", 0, 1), "Parts")
    );
}

#[test]
fn draws_the_kanjis_strokes_and_trees() {
    let strokes = KanjiStrokes::new(
        "働\t働:1-3(亻=人:1-2,力:3)\tM1,1|M2,2|M3,3\t\n人\t人:1-2\tM1,1|M2,2\t\n"
            .as_bytes()
            .to_vec(),
    );
    let data = CardData {
        kanji_strokes: Some(&strokes),
        ..CardData::new(term("働人く"), "", 0, 3)
    };
    let fields = markers(&[("Strokes", "{kanji-strokes}"), ("Tree", "{kanji-tree}")], &data).0;
    // Each kanji's strokes, side by side, still and in the text's colour
    let drawn = &fields["Strokes"];
    assert_eq!(2, drawn.matches("<svg class=\"stroke-order\"").count(), "{drawn}");
    assert!(
        drawn.contains("aria-label=\"働, 3 strokes\"") && drawn.contains("aria-label=\"人, 2 strokes\""),
        "{drawn}"
    );
    assert!(drawn.contains("</svg> <svg"), "{drawn}");
    // Each says which kanji it is, for a note type's script
    assert!(drawn.contains("<svg class=\"stroke-order\" data-character=\"人\""), "{drawn}");
    assert!(!drawn.contains("animation"), "{drawn}");
    // The trees of those that have parts, without buttons
    let tree = &fields["Tree"];
    assert!(tree.starts_with("<svg class=\"kanji-tree\"") && tree.ends_with("</svg>"), "{tree}");
    assert!(tree.contains("data-kanji=\"人\""), "{tree}");
    assert_eq!(1, tree.matches("<svg class=\"kanji-tree\"").count(), "{tree}");
    assert!(!tree.contains("role=\"button\""), "{tree}");
    // Without the data, empty
    assert_eq!(
        "",
        marker(&[("Tree", "{kanji-tree}")], &CardData::new(term("働"), "", 0, 1), "Tree")
    );
}

#[tokio::test]
async fn puts_the_dictionary_styles_into_the_note_type_if_on() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let sheet = r#"[data-dictionary="J"] b { color: red; }"#;
    let styled = CardFormat {
        fields: field_map(&[
            ("Word", "{expression}"),
            ("Meaning", &format!("<style>{sheet}</style>m")),
            ("Notes", ""),
        ]),
        ..format()
    };
    let folder = TempDir::new("card-creator-styles");
    let styles = Arc::new(NoteTypeStyles::new(folder.0.join("styles.json")));
    let creator =
        |update: bool| CardCreator::new(styled.clone(), &anki, renderer(&styled, &passes), no_audio()).with_styles(Some(styles.clone()), update);
    let styling_requests = || actions(&state).iter().filter(|a| a.ends_with("Styling")).count();

    // Off: the sheet is kept for the note type, which isn't touched
    let kept = creator(false).add(&mut card("届く"), &Screenshots::default()).await.unwrap();
    assert!(kept.styles_changed);
    assert!(!kept.note_type_updated);
    assert_eq!(0, styling_requests());

    // On: the note type gets what it lacks, added to its Styling, and only once
    let added = creator(true).add(&mut card("届く"), &Screenshots::default()).await.unwrap();
    assert_eq!(42, added.note_id);
    assert!(added.note_type_updated);
    assert_eq!(
        style_dedup::with_sheets(".card { }", &field_map(&[("J", sheet)])),
        state.lock().unwrap().styling
    );
    assert_eq!("Vocab", last_request(&state)["params"]["model"]["name"]);
    state.lock().unwrap().requests.clear();
    assert!(
        !creator(true)
            .add(&mut card("届く"), &Screenshots::default())
            .await
            .unwrap()
            .note_type_updated
    );
    assert_eq!(0, styling_requests());

    // Where Anki can't change it, the card is added all the same, with why
    state.lock().unwrap().styling_error = Some("unsupported action".into());
    let other = Arc::new(NoteTypeStyles::new(folder.0.join("other.json")));
    let failed = CardCreator::new(styled.clone(), &anki, renderer(&styled, &passes), no_audio())
        .with_styles(Some(other.clone()), true)
        .add(&mut card("届く"), &Screenshots::default())
        .await
        .unwrap();
    assert_eq!(42, failed.note_id);
    assert_eq!(Some("unsupported action".to_string()), failed.note_type_error);
}

/// Stands in for Yomitan's templates with Hiroi's markers filled, as YomitanRenderer fills them
struct MarkerFilling(IndexMap<String, String>);

impl NoteRenderer for MarkerFilling {
    async fn render(&self, data: &CardData<'_>, _: Option<&[Value]>, _: Option<&Value>) -> io::Result<RenderedNote> {
        let fields = hiroi_markers(&self.0, data)
            .await
            .0
            .into_iter()
            .map(|(name, value)| (name, value.replace("{expression}", &data.term.expression)))
            .collect();
        Ok(RenderedNote::new(fields, Vec::new(), Vec::new()))
    }
}

#[tokio::test]
async fn puts_hirois_own_styles_into_the_note_type_with_the_dictionaries() {
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let entry = TermEntry {
        dictionary: "JMdict".into(),
        ..TermEntry::new("書く", "かく", "", "v5", 0, "[\"to write\"]", 1, "")
    };
    let term = TermGroup {
        kanji: vec![KanjiEntry {
            frequencies: vec![("Freq".to_string(), yomitan::Frequency::new(Some(200), "200"))],
            ..kanji("書", "ショ", "か.く", &["write"], "KANJIDIC")
        }],
        ..TermGroup::new("書く", "かく", "書いた", vec!["-た".into()], vec![entry], vec![])
    };
    let users: String = (1..=kanji_cards::USED_IN as u32 + 1)
        .map(|i| format!("{}\t⿰書口\t1\n", char::from_u32('一' as u32 + i).unwrap()))
        .collect();
    let parts = KanjiParts::new(&format!("書\t⿱聿曰\t1\n{users}"));
    let data = || CardData {
        kanji_parts: Some(&parts),
        ..CardData::new(term.clone(), "書いた", 0, 3)
    };
    let styled = CardFormat {
        fields: field_map(&[("Word", "{expression}"), ("Kanji", "{kanji-glossary}"), ("Forms", "{conjugations}")]),
        ..format()
    };
    let filling = || MarkerFilling(styled.fields.clone());
    let fields = || last(&state, "addNote")["params"]["note"]["fields"].clone();
    let field = |fields: &Value, name: &str| fields[name].as_str().unwrap().to_string();

    // Off: styled inline, as the previews are
    CardCreator::new(styled.clone(), &anki, filling(), no_audio())
        .add(&mut data(), &Screenshots::default())
        .await
        .unwrap();
    let inline = fields();
    assert!(field(&inline, "Kanji").contains(&hiroi_styles::KANJI_SOURCE.attribute(true)), "{inline}");
    assert!(field(&inline, "Forms").contains(&hiroi_styles::CONJUGATION_TABLE.attribute(true)), "{inline}");

    // On: only classes in the card, the same styles in the note type's sheets under Hiroi's key
    let folder = TempDir::new("card-creator-hiroi-styles");
    let styles = Arc::new(NoteTypeStyles::new(folder.0.join("styles.json")));
    let creator = || CardCreator::new(styled.clone(), &anki, filling(), no_audio()).with_styles(Some(styles.clone()), false);
    let result = creator().add(&mut data(), &Screenshots::default()).await.unwrap();
    let classed = fields();
    let style = Regex::new(r#" style="[^"]*""#).unwrap();
    for name in ["Kanji", "Forms"] {
        assert!(!field(&classed, name).contains("style="), "{classed}");
        assert_eq!(style.replace_all(&field(&inline, name), "").to_string(), field(&classed, name));
    }
    assert!(field(&classed, "Kanji").contains("<details><summary>+1</summary>"), "{classed}");
    assert!(result.styles_changed);
    assert_eq!(Some(&*hiroi_styles::SHEET), styles.sheets().get(hiroi_styles::KEY));
    assert!(hiroi_styles::SHEET.contains(".kanji-card .kanji-source { padding: 0 6px;"), "{}", *hiroi_styles::SHEET);
    // Once there, the next card changes nothing
    assert!(!creator().add(&mut data(), &Screenshots::default()).await.unwrap().styles_changed);

    // A format without those markers doesn't bring them
    let plain = Arc::new(NoteTypeStyles::new(folder.0.join("plain.json")));
    CardCreator::new(format(), &anki, renderer(&format(), &passes), no_audio())
        .with_styles(Some(plain.clone()), false)
        .add(&mut card("届く"), &Screenshots::default())
        .await
        .unwrap();
    assert!(!plain.sheets().contains_key(hiroi_styles::KEY));
}

/// Not Kotlin's: adding a card can be spawned on another thread
#[test]
fn adding_is_send() {
    fn send<T: Send>(_: &T) {}
    let state = state();
    let anki = anki(&state);
    let passes = Passes::default();
    let creator = CardCreator::new(format(), &anki, renderer(&format(), &passes), no_audio());
    let mut data = card("届く");
    let screenshots = Screenshots::default();
    send(&creator.add(&mut data, &screenshots));
    let data = card("届く");
    send(&hiroi_markers(&format().fields, &data));
}
