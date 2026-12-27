use std::collections::VecDeque;
use std::io;

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Value, json};

use super::*;
use crate::anki::anki_connect::AnkiConnect;
use crate::anki::card_creator::{CardCreator, CardData, NoteRenderer, RenderedNote, Screenshots, hiroi_markers};
use crate::anki::card_format::{CardFormat, field_map};
use crate::audio::word_audio::WordAudio;
use crate::dictionary::translator::TermGroup;
use crate::translation::online_translation::{Http, HttpResponse};

/// Tatoeba's answer, as it sends it: sentences with their recordings, English translations and furigana
fn tatoeba(sentences: &[String]) -> String {
    format!(r#"{{"data":[{}],"paging":{{"total":{}}}}}"#, sentences.join(","), sentences.len())
}

fn tatoeba_sentence(id: i64, text: &str, furigana: &str, audio_license: Option<&str>) -> String {
    let license = audio_license.map_or("null".to_string(), |l| format!("\"{l}\""));
    format!(
        r#"{{
        "id":{id},"text":"{text}","lang":"jpn","license":"CC BY 2.0 FR","owner":"tommy_san",
        "audios":[{{"id":222120,"author":"yomi","license":{license},"download_url":"https://api.tatoeba.org/v1/audio/222120/file"}}],
        "translations":[
            {{"id":1,"text":"Do you want ice cream? (indirectly)","lang":"eng","is_direct":false}},
            {{"id":2,"text":"Do you want some ice cream?","lang":"eng","is_direct":true}}],
        "transcriptions":[{{"script":"Hrkt","text":"{furigana}","type":"altscript"}}]}}"#
    )
}

fn word_of(example: &Example) -> String {
    let word = example.word.clone().unwrap();
    example.sentence.chars().skip(word.start).take(word.len()).collect()
}

fn media(examples: &[Example]) -> Vec<&str> {
    examples.iter().map(|e| e.media.as_str()).collect()
}

#[test]
fn takes_tatoebas_shortest_sentence_with_the_word_and_a_reusable_recording() {
    let json = tatoeba(&[
        tatoeba_sentence(1, "何食べてるの？", "[何|なに][食|た]べてるの？", None),
        tatoeba_sentence(3699447, "アイス食べる？", "アイス[食|た]べる？", Some("CC BY-NC 4.0")),
    ]);
    // The first one's recording may not be used outside Tatoeba
    let example = tatoeba_example(&json, "食べる", None).unwrap().unwrap();
    assert_eq!("アイス食べる？", example.sentence);
    assert_eq!("食べる", word_of(&example));
    assert_eq!("アイス 食[た]べる？", example.furigana);
    assert_eq!("Do you want some ice cream?", example.translation);
    assert_eq!(Some("https://api.tatoeba.org/v1/audios/222120/file"), example.audio.as_deref());
    assert_eq!(None, example.image);
    assert_eq!(
        "<a href=\"https://tatoeba.org/sentences/show/3699447\">Tatoeba #3699447</a> (tommy_san, CC BY 2.0 FR) · audio: yomi, CC BY-NC 4.0",
        example.credit
    );
    assert_eq!("hiroi_tatoeba_3699447", example.media);

    // Without a reusable recording anywhere: the shortest sentence, without audio; the word
    // in bold as it's inflected
    let no_audio =
        tatoeba_example(&tatoeba(&[tatoeba_sentence(1, "何食べてるの？", "[何|なに][食|た]べてるの？", None)]), "食べる", None).unwrap().unwrap();
    assert_eq!("何食べてるの？", no_audio.sentence);
    assert_eq!(None, no_audio.audio);
    assert_eq!("食べてる", word_of(&no_audio));
    assert_eq!(None, tatoeba_example(&tatoeba(&[]), "食べる", None).unwrap());
}

#[test]
fn turns_tatoebas_furigana_into_ankis() {
    assert_eq!("日本[にほん]に 行[い]く", anki_furigana("[日本|に|ほん]に[行|い]く"));
}

#[test]
fn asks_tatoeba_for_short_sentences_with_translations() {
    let url = tatoeba_url("食べる", true, true);
    // "食べ", the part its forms share
    assert!(url.starts_with("https://api.tatoeba.org/v1/sentences?lang=jpn&q=%22%E9%A3%9F%E3%81%B9%22&has_audio=yes&trans:lang=eng"), "{url}");
    assert!(url.contains("sort=words") && url.contains("include=audios%2Ctranscriptions"), "{url}");
    assert!(!tatoeba_url("食べる", false, true).contains("has_audio"));
}

/// Immersion Kit's answer, as it sends it (its media as addresses)
const IMMERSION_KIT_ANSWER: &str = r#"{"category_count":{},"examples":[
    {"id":"anime_my_neighbor_totoro_000000172","sentence":"メイ　座って食べなさい。",
     "sentence_with_furigana":"メイ　 座[すわ]って 食[た]べなさい。",
     "word_list":["メイ","　","座っ","て","食べ","なさい","。"],
     "translation":"Mei, sit down and eat!",
     "image":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/My%20Neighbor%20Totoro/media/A-TonariNoTotoro_1_0.25.43.330.jpg",
     "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/My%20Neighbor%20Totoro/media/A-TonariNoTotoro_1_0.25.41.390-0.25.45.270.mp3",
     "matched_indexes":[{"index":4,"length":2}],"title":"my_neighbor_totoro"}]}"#;

#[test]
fn takes_immersion_kits_shortest_example() {
    let example = immersion_kit_example(IMMERSION_KIT_ANSWER, "食べる", None).unwrap().unwrap();
    // The word as Immersion Kit found it, inflected
    assert_eq!("食べなさい", word_of(&example));
    assert_eq!("メイ　 座[すわ]って 食[た]べなさい。", example.furigana);
    assert_eq!("Mei, sit down and eat!", example.translation);
    assert!(example.audio.as_ref().unwrap().ends_with("0.25.41.390-0.25.45.270.mp3"));
    assert!(example.image.as_ref().unwrap().ends_with("0.25.43.330.jpg"));
    assert_eq!("Immersion Kit · My Neighbor Totoro (anime)", example.credit);
    assert_eq!("hiroi_immersionkit_anime_my_neighbor_totoro_000000172", example.media);
    assert_eq!(None, immersion_kit_example(r#"{"examples":[]}"#, "食べる", None).unwrap());
    // A match that takes in the space after the word: the word alone in bold
    let spaced = IMMERSION_KIT_ANSWER.replace("\"matched_indexes\":[{\"index\":4,\"length\":2}]", "\"matched_indexes\":[{\"index\":0,\"length\":2}]");
    let with_space = immersion_kit_example(&spaced, "メイ", None).unwrap().unwrap();
    assert_eq!("メイ", word_of(&with_space));
}

type Asked = Arc<Mutex<Vec<String>>>;

fn asked_list() -> Asked {
    Arc::new(Mutex::new(Vec::new()))
}

fn count(asked: &Asked) -> usize {
    asked.lock().unwrap().len()
}

fn no_corpus() -> Option<Arc<ExampleCorpus>> {
    None
}

#[tokio::test]
async fn lists_each_sources_examples_the_best_first() {
    // Those with a reusable recording first, and of each, those with the word as it's written
    let json = tatoeba(&[
        tatoeba_sentence(1, "食べる？", "", None),
        tatoeba_sentence(2, "何食べてるの？", "", Some("CC BY 2.0 FR")),
        tatoeba_sentence(3, "アイス食べる？", "", Some("CC BY 2.0 FR")),
    ]);
    assert_eq!(vec!["hiroi_tatoeba_3", "hiroi_tatoeba_2", "hiroi_tatoeba_1"], media(&tatoeba_examples(&json, "食べる", None).unwrap()));
    assert_eq!(1, immersion_kit_examples(IMMERSION_KIT_ANSWER, "食べる", None).unwrap().len());
    // Sentences without a recording are only asked for if there are fewer with one than wanted
    let recorded = tatoeba(&[tatoeba_sentence(3, "アイス食べる？", "", Some("CC BY 2.0 FR"))]);
    let unrecorded = tatoeba(&[tatoeba_sentence(1, "食べる？", "", None), tatoeba_sentence(3, "アイス食べる？", "", None)]);
    let asked = asked_list();
    let log = asked.clone();
    let sources = ExampleSentences::with_corpus(
        move |url: &str| {
            log.lock().unwrap().push(url.to_string());
            Some((if url.contains("has_audio") { &recorded } else { &unrecorded }).as_bytes().to_vec())
        },
        no_corpus,
    );
    assert_eq!(vec!["hiroi_tatoeba_3"], media(&sources.find_all(TATOEBA, "食べる", 1, None).await.unwrap()));
    assert_eq!(1, count(&asked));
    // The same sentence once; the first search's answer kept
    assert_eq!(vec!["hiroi_tatoeba_3", "hiroi_tatoeba_1"], media(&sources.find_all(TATOEBA, "食べる", 2, None).await.unwrap()));
    assert_eq!(3, count(&asked));
}

#[test]
fn asks_tatoeba_for_the_words_characters_together() {
    // Its search finds each character anywhere (ずに: 静かに): a phrase, the part a word's forms share
    assert_eq!("\"ずに\"", tatoeba_query("ずに"));
    assert_eq!("\"日本語\"", tatoeba_query("日本語"));
    assert_eq!("\"食べ\"", tatoeba_query("食べる"));
    assert_eq!("\"高\"", tatoeba_query("高い"));
    assert_eq!("\"勉強\"", tatoeba_query("勉強する"));
    // A kana word that inflects shares too little with its forms (あった): its characters, as before
    assert_eq!("ある", tatoeba_query("ある"));
    assert_eq!("\"1\\/2\"", tatoeba_query("1/2"));
}

fn kit(id: i32, sentence: &str, words: &str, matches: &str) -> String {
    let words: Vec<String> = words.split(' ').map(|w| format!("\"{w}\"")).collect();
    format!(
        r#"{{"id":"anime_a_{id}","sentence":"{sentence}",
        "word_list":[{}],"matched_indexes":[{matches}],
        "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/A/media/{id}.mp3","title":"a"}}"#,
        words.join(",")
    )
}

#[test]
fn leaves_out_sentences_without_the_word() {
    // Tatoeba's search found ず and に apart, or in the reading (静[しず]かに); only one has ずに
    let json = tatoeba(&[
        tatoeba_sentence(1, "静かに！", "", Some("CC BY 2.0 FR")),
        tatoeba_sentence(2, "技術はすごいのに見せ方がまずい。", "", Some("CC BY 2.0 FR")),
        tatoeba_sentence(3, "結果を期待せずに待ってた。", "", Some("CC BY 2.0 FR")),
    ]);
    let found = tatoeba_examples(&json, "ずに", None).unwrap();
    assert_eq!(vec!["hiroi_tatoeba_3"], media(&found));
    assert_eq!(1, found.len());
    assert_eq!("ずに", word_of(&found[0]));
    // Immersion Kit's finds ず (as ぬ, so ません's ん too) and に, each anywhere, and in a word of its own (あず|にゃん)
    let kit_json = format!(
        r#"{{"examples":[
        {},
        {},
        {},
        {}]}}"#,
        kit(1, "あ　遅くにすみません", "あ 　 遅く に すみ ませ ん", r#"{"index":3,"length":1},{"index":6,"length":1}"#),
        kit(2, "CADも持たずに", "CAD も 持た ず に", r#"{"index":3,"length":1},{"index":4,"length":1}"#),
        kit(3, "お役に立てずすみません", "お 役 に 立て ず すみ ませ ん", r#"{"index":4,"length":1},{"index":2,"length":1}"#),
        kit(4, "あずにゃん", "あず にゃん", r#"{"index":0,"length":2}"#),
    );
    let kit_found = immersion_kit_examples(&kit_json, "ずに", None).unwrap();
    assert_eq!(vec!["CADも持たずに"], kit_found.iter().map(|e| e.sentence.as_str()).collect::<Vec<_>>());
    assert_eq!(1, kit_found.len());
    assert_eq!("ずに", word_of(&kit_found[0]));
}

fn sub(text: &str, range: Range<usize>) -> String {
    text.chars().skip(range.start).take(range.len()).collect()
}

#[test]
fn finds_the_word_inflected_in_the_other_kana_or_as_its_reading() {
    assert_eq!("食べちゃった", sub("えっ…食べちゃったの？", word_in("えっ…食べちゃったの？", "食べる", None).unwrap()));
    assert_eq!("ゴミ", sub("ゴミを出す", word_in("ゴミを出す", "ごみ", None).unwrap()));
    assert_eq!("あった", sub("昔あった話", word_in("昔あった話", "有る", Some("ある")).unwrap()));
    assert_eq!(None, word_in("昔あった話", "有る", None));
    // A single kana is a word too, but not as a reading (木: き in きれい)
    assert_eq!(Some(1..2), word_in("猫は好き", "は", None));
    assert_eq!(None, word_in("きれい", "木", Some("き")));
}

#[test]
fn turns_ankis_furigana_into_ruby_as_anki_does() {
    assert_eq!("アイス<ruby><rb>食</rb><rt>た</rt></ruby>べる？", ruby_html("アイス 食[た]べる？"));
    assert_eq!("<ruby><rb>日本</rb><rt>にほん</rt></ruby>", ruby_html("日本[にほん]"));
}

#[tokio::test]
async fn prefers_tatoebas_sentences_with_a_recording_that_may_be_used() {
    // The search with a translation has only a recording that may not be used (Tatoeba won't
    // send it); one without a translation has one that may: that first, then one without audio
    let translated = tatoeba(&[tatoeba_sentence(1, "健康を損なう。", "", None)]);
    let untranslated = tatoeba(&[tatoeba_sentence(2, "体を損なう。", "", Some("CC BY 2.0 FR"))]);
    let unrecorded = tatoeba(&[tatoeba_sentence(3, "夜更かしは健康を損なう。", "", None)]);
    let asked = asked_list();
    let log = asked.clone();
    let sources = ExampleSentences::with_corpus(
        move |url: &str| {
            log.lock().unwrap().push(url.to_string());
            let answer = if url.contains("has_audio") && url.contains("&trans:lang") {
                &translated
            } else if url.contains("has_audio") {
                &untranslated
            } else {
                &unrecorded
            };
            Some(answer.as_bytes().to_vec())
        },
        no_corpus,
    );
    let found = sources.find_all(TATOEBA, "損なう", 2, None).await.unwrap();
    assert_eq!(vec!["hiroi_tatoeba_2", "hiroi_tatoeba_1"], media(&found));
    assert_eq!(Some("https://api.tatoeba.org/v1/audios/222120/file"), found[0].audio.as_deref());
    // The second search asked for recorded sentences without asking for a translation, but shows it where there is one
    let second = asked.lock().unwrap()[1].clone();
    assert!(second.contains("has_audio=yes") && !second.contains("&trans:lang") && second.contains("showtrans:lang=eng"), "{second}");
    // Two sentences already: none without a recording asked for
    assert_eq!(2, count(&asked));
}

#[tokio::test]
async fn leaves_brackets_and_punctuation_out_of_immersion_kits_word_in_bold() {
    // Immersion Kit's match takes in the closing bracket after the word
    let json = r#"{"examples":[{"id":"anime_hunter_x_hunter_000012345","sentence":"《２匹　仕留め損なった》",
        "sentence_with_furigana":"《２ 匹[ひき]　 仕留[しと]め 損[そこ]なった》","translation":"I missed two.",
        "word_list":["《","２","匹","　","仕留め","損なった","》"],"matched_indexes":[{"index":5,"length":2}],
        "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/Hunter%20x%20Hunter/media/a.mp3","title":"hunter_x_hunter"}]}"#;
    let example = immersion_kit_example(json, "損なう", None).unwrap().unwrap();
    assert_eq!("損なった", word_of(&example));
    let sokonau = TermGroup::new("損なう", "そこなう", "損なう", vec![], vec![], vec![]);
    let data = CardData { examples: examples(Some(&tatoeba(&[])), Some(json), None), ..CardData::new(sokonau, "", 0, 0) };
    assert_eq!("《２匹　仕留め<b>損なった</b>》", hiroi_markers(&field_map(&[("F", "{immersion-kit-sentence}")]), &data).await.0["F"]);
}

#[test]
fn asks_immersion_kit_for_its_media_as_addresses() {
    // It ignores showUrlInMedia, as the parameter was called, and sends only the files' names
    let url = immersion_kit_url("魔法");
    assert!(url.contains("show_url_in_media=true") && !url.contains("showUrlInMedia"), "{url}");
}

#[test]
fn leaves_out_immersion_kits_media_that_isnt_an_address() {
    // As it answers without show_url_in_media: only the files' names
    let json = r#"{"examples":[{"id":"anime_little_witch_academia_000001234","sentence":"魔法が使えない",
        "word_list":["魔法","が","使え","ない"],"translation":"I can't use magic",
        "image":"A-LittleWitchAcademia12_1_0.07.50.135.jpg","sound":"A-LittleWitchAcademia12_1_0.07.48.250-0.07.52.020.mp3",
        "title":"little_witch_academia"}]}"#;
    let example = immersion_kit_example(json, "魔法", None).unwrap().unwrap();
    assert_eq!(None, example.audio);
    assert_eq!(None, example.image);
    // The show from its title and the category from its id, not the file's name
    assert_eq!("Immersion Kit · Little Witch Academia (anime)", example.credit);
}

fn answer(code: u16, body: Option<&str>, retry_after: Option<i32>) -> HttpAnswer {
    HttpAnswer { code, body: body.map(|b| b.as_bytes().to_vec()), retry_after }
}

#[tokio::test]
async fn asks_again_when_the_server_is_busy() {
    let waits: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    let answers = |list: Vec<HttpAnswer>| {
        let left = Mutex::new(VecDeque::from(list));
        move |_: String| std::future::ready(left.lock().unwrap().pop_front().unwrap())
    };
    let sleep = |ms: u64| {
        waits.lock().unwrap().push(ms);
        std::future::ready(())
    };
    let ok = answer(200, Some("found"), None);
    // Too many searches in a row (Immersion Kit's 429 asks to wait 10 seconds), then found
    let found = retrying("u", answers(vec![answer(429, None, Some(10)), ok.clone()]), sleep).await;
    assert_eq!(Some("found".to_string()), found.map(|b| String::from_utf8(b).unwrap()));
    assert_eq!(vec![10_000u64], *waits.lock().unwrap());
    // No answer, a server's problem, and no answer again: given up after two waits
    waits.lock().unwrap().clear();
    assert_eq!(
        None,
        retrying("u", answers(vec![answer(0, None, None), answer(503, None, None), answer(0, None, None), ok.clone()]), sleep).await
    );
    assert_eq!(vec![1000u64, 3000], *waits.lock().unwrap());
    // No such file: not asked again
    waits.lock().unwrap().clear();
    assert_eq!(None, retrying("u", answers(vec![answer(404, None, None), ok]), sleep).await);
    assert_eq!(Vec::<u64>::new(), *waits.lock().unwrap());
}

// ---- The tests that make cards (CardData, hiroiMarkers, CardCreator) ----

fn term() -> TermGroup {
    TermGroup::new("食べる", "たべる", "食べる", vec![], vec![], vec![])
}

/// Answers Tatoeba's and Immersion Kit's searches, and their files, as they would; the URLs asked go to `asked`
fn examples(tatoeba_answer: Option<&str>, immersion_kit_answer: Option<&str>, asked: Option<Asked>) -> Arc<ExampleSentences<impl Fetch + use<>>> {
    let tatoeba_answer = tatoeba_answer.map(str::to_string);
    let immersion_kit_answer = immersion_kit_answer.map(str::to_string);
    let asked = asked.unwrap_or_else(asked_list);
    Arc::new(ExampleSentences::with_corpus(
        move |url: &str| -> Option<Vec<u8>> {
            asked.lock().unwrap().push(url.to_string());
            if url.starts_with("https://api.tatoeba.org/v1/sentences") {
                tatoeba_answer.clone().map(String::into_bytes)
            } else if url.starts_with("https://apiv2.immersionkit.com/search") {
                immersion_kit_answer.clone().map(String::into_bytes)
            } else {
                Some(format!("file at {url}").into_bytes())
            }
        },
        no_corpus,
    ))
}

async fn markers(fields: &[(&str, &str)], data: &CardData<'_>) -> (IndexMap<String, String>, Option<String>) {
    hiroi_markers(&field_map(fields), data).await
}

/// No network for the word audio
struct NoHttp;

impl Http for NoHttp {
    async fn request(&self, _url: &str, _headers: &[(&str, &str)], _body: Option<&str>) -> io::Result<HttpResponse> {
        Err(io::Error::other("no network"))
    }
}

/// Fills the fields with Hiroi's markers alone, keeping what it filled
struct MarkersRenderer {
    fields: IndexMap<String, String>,
    filled: Mutex<IndexMap<String, String>>,
}

impl NoteRenderer for MarkersRenderer {
    async fn render(&self, data: &CardData<'_>, _requirements: Option<&[Value]>, _media: Option<&Value>) -> io::Result<RenderedNote> {
        let filled = hiroi_markers(&self.fields, data).await.0;
        *self.filled.lock().unwrap() = filled.clone();
        Ok(RenderedNote::new(filled, vec![], vec![]))
    }
}

/// Adds a card with `fields` made from `data`: the files stored in Anki and the fields
async fn add_card(fields: &[(&str, &str)], data: &mut CardData<'_>) -> (Vec<String>, IndexMap<String, String>) {
    let stored = asked_list();
    let log = stored.clone();
    let anki = AnkiConnect::with_transport(None, move |body: &str| {
        let request: Value = serde_json::from_str(body).unwrap();
        let result = match request["action"].as_str().unwrap() {
            "storeMediaFile" => {
                let name = request["params"]["filename"].as_str().unwrap().to_string();
                log.lock().unwrap().push(name.clone());
                json!(name)
            }
            "canAddNotes" => json!([true]),
            "addNote" => json!(42),
            other => panic!("unexpected {other}"),
        };
        json!({"result": result, "error": null}).to_string()
    });
    let format = CardFormat::new("Mining", "Vocab", field_map(fields));
    let renderer = MarkersRenderer { fields: format.fields.clone(), filled: Mutex::new(IndexMap::new()) };
    CardCreator::new(format, &anki, &renderer, WordAudio::new(NoHttp)).add(data, &Screenshots::default()).await.unwrap();
    let stored = stored.lock().unwrap().clone();
    (stored, renderer.filled.into_inner().unwrap())
}

impl NoteRenderer for &MarkersRenderer {
    async fn render(&self, data: &CardData<'_>, requirements: Option<&[Value]>, media: Option<&Value>) -> io::Result<RenderedNote> {
        (**self).render(data, requirements, media).await
    }
}

#[tokio::test]
async fn fills_the_example_fields() {
    let tatoeba_answer = tatoeba(&[tatoeba_sentence(3699447, "アイス食べる？", "アイス[食|た]べる？", Some("CC BY-NC 4.0"))]);
    let data = CardData { examples: examples(Some(&tatoeba_answer), Some(IMMERSION_KIT_ANSWER), None), ..CardData::new(term(), "", 0, 0) };
    let fields = [
        ("Tatoeba", "{tatoeba-sentence}|{tatoeba-sentence-translation}"),
        ("Kit", "{immersion-kit-sentence}|{immersion-kit-sentence-furigana}|{immersion-kit-sentence-source}"),
    ];
    let (filled, error) = markers(&fields, &data).await;
    assert_eq!("アイス<b>食べる</b>？|Do you want some ice cream?", filled["Tatoeba"]);
    assert_eq!("メイ　座って<b>食べなさい</b>。|メイ　 座[すわ]って 食[た]べなさい。|Immersion Kit · My Neighbor Totoro (anime)", filled["Kit"]);
    assert_eq!(None, error);
}

#[tokio::test]
async fn takes_the_first_example_the_sources_have() {
    // Tatoeba has none, so Immersion Kit's
    let empty = tatoeba(&[]);
    let data = CardData { examples: examples(Some(&empty), Some(IMMERSION_KIT_ANSWER), None), ..CardData::new(term(), "", 0, 0) };
    assert_eq!("Mei, sit down and eat!", markers(&[("F", "{example-sentence-translation}")], &data).await.0["F"]);
    // In the order of the settings
    let one = tatoeba(&[tatoeba_sentence(1, "アイス食べる？", "", Some("CC BY-NC 4.0"))]);
    let tatoeba_first = CardData { examples: examples(Some(&one), Some(IMMERSION_KIT_ANSWER), None), ..CardData::new(term(), "", 0, 0) };
    assert_eq!("アイス<b>食べる</b>？", markers(&[("F", "{example-sentence}")], &tatoeba_first).await.0["F"]);
    let kit_first = CardData {
        examples: examples(Some(&one), Some(IMMERSION_KIT_ANSWER), None),
        example_sources: vec![IMMERSION_KIT.to_string(), TATOEBA.to_string()],
        ..CardData::new(term(), "", 0, 0)
    };
    assert_eq!("Mei, sit down and eat!", markers(&[("F", "{example-sentence-translation}")], &kit_first).await.0["F"]);
}

#[tokio::test]
async fn says_why_an_example_source_failed() {
    let asked = asked_list();
    let data = CardData { examples: examples(Some(&tatoeba(&[])), None, Some(asked.clone())), ..CardData::new(term(), "", 0, 0) };
    let (filled, error) =
        markers(&[("A", "[{tatoeba-sentence}]"), ("B", "[{tatoeba-sentence-translation}]"), ("C", "[{immersion-kit-sentence}]")], &data).await;
    assert_eq!(field_map(&[("A", "[]"), ("B", "[]"), ("C", "[]")]), filled);
    // Once for each source; Tatoeba asked for a sentence with a recording, then one with a recording but no translation, then one without
    // None found is no error (no warning after adding the card); a source that didn't answer is
    assert_eq!(Some("immersion-kit-sentence: Immersion Kit didn't answer".to_string()), error);
    assert_eq!(4, count(&asked));
}

#[tokio::test]
async fn stores_the_examples_audio_and_image_in_anki() {
    let answer = tatoeba(&[tatoeba_sentence(3699447, "アイス食べる？", "", Some("CC BY-NC 4.0"))]);
    let mut data = CardData { examples: examples(Some(&answer), Some(IMMERSION_KIT_ANSWER), None), ..CardData::new(term(), "", 0, 0) };
    let (stored, fields) =
        add_card(&[("Word", "{expression}"), ("Audio", "{example-sentence-audio}"), ("Image", "{immersion-kit-sentence-image}")], &mut data).await;
    // Tatoeba's recording (the first example's), Immersion Kit's screenshot
    assert_eq!(vec!["hiroi_tatoeba_3699447.mp3", "hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg"], stored);
    assert_eq!("[sound:hiroi_tatoeba_3699447.mp3]", fields["Audio"]);
    assert_eq!("<img src=\"hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg\">", fields["Image"]);
}

#[tokio::test]
async fn puts_several_examples_of_each_source_in_one_field() {
    let tatoeba_answer = tatoeba(&[
        tatoeba_sentence(3, "アイス食べる？", "アイス[食|た]べる？", Some("CC BY 2.0 FR")),
        tatoeba_sentence(4, "もう食べた？", "", Some("CC BY 2.0 FR")),
        tatoeba_sentence(5, "食べよう。", "", Some("CC BY 2.0 FR")),
    ]);
    let data = CardData { examples: examples(Some(&tatoeba_answer), Some(IMMERSION_KIT_ANSWER), None), ..CardData::new(term(), "", 0, 0) };
    let (filled, error) = markers(&[("T", "{tatoeba-sentences}"), ("All", "{example-sentences}")], &data).await;
    assert_eq!(None, error);
    // Two of Tatoeba's, as the settings say by default, each in its box
    let tatoeba_boxes = &filled["T"];
    assert_eq!(2, tatoeba_boxes.matches("<div class=\"hiroi-example\" data-source=\"tatoeba\">").count());
    assert!(
        tatoeba_boxes.starts_with(concat!(
            "<div class=\"hiroi-example\" data-source=\"tatoeba\"><div class=\"hiroi-example-sentence\" lang=\"ja\">",
            "アイス<ruby><rb>食</rb><rt>た</rt></ruby>べる？<template class=\"hiroi-example-plain\">アイス<b>食べる</b>？</template></div>",
            "<div class=\"hiroi-example-translation\">Do you want some ice cream?</div><div class=\"hiroi-example-source\"><a href=\"https://tatoeba.org/sentences/show/3\">"
        )),
        "{tatoeba_boxes}"
    );
    // Without furigana, the sentence as it is, the word in bold as it's inflected
    assert!(tatoeba_boxes.contains("<div class=\"hiroi-example-sentence\" lang=\"ja\">もう<b>食べた</b>？<template"), "{tatoeba_boxes}");
    assert!(!tatoeba_boxes.contains("hiroi_tatoeba_5"));
    // Each source's, in their order
    let sources = Regex::new("data-source=\"([a-z-]+)\"").unwrap();
    assert_eq!(
        vec!["tatoeba", "tatoeba", "immersion-kit"],
        sources.captures_iter(&filled["All"]).map(|m| m.get(1).unwrap().as_str()).collect::<Vec<_>>()
    );
    // One of each, if the settings say so
    let one = CardData {
        examples: examples(Some(&tatoeba_answer), Some(IMMERSION_KIT_ANSWER), None),
        examples_per_source: 1,
        ..CardData::new(term(), "", 0, 0)
    };
    assert_eq!(1, markers(&[("T", "{tatoeba-sentences}")], &one).await.0["T"].matches("hiroi-example\" ").count());
    // None: empty, and no error
    let none = CardData { examples: examples(Some(&tatoeba(&[])), None, None), ..CardData::new(term(), "", 0, 0) };
    let none = markers(&[("T", "{tatoeba-sentences}")], &none).await;
    assert_eq!("", none.0["T"]);
    assert_eq!(None, none.1);
}

#[tokio::test]
async fn stores_each_listed_examples_audio_once() {
    let tatoeba_answer = tatoeba(&[
        tatoeba_sentence(3, "アイス食べる？", "", Some("CC BY 2.0 FR")),
        tatoeba_sentence(4, "もう食べた？", "", Some("CC BY 2.0 FR")),
    ]);
    let mut data = CardData { examples: examples(Some(&tatoeba_answer), Some(IMMERSION_KIT_ANSWER), None), ..CardData::new(term(), "", 0, 0) };
    let (stored, fields) =
        add_card(&[("Word", "{expression}"), ("Audio", "{tatoeba-sentence-audio}"), ("Examples", "{example-sentences}")], &mut data).await;
    // The first Tatoeba recording once, though two fields have it; then the second one's, Immersion Kit's recording and screenshot
    assert_eq!(
        vec![
            "hiroi_tatoeba_3.mp3",
            "hiroi_tatoeba_4.mp3",
            "hiroi_immersionkit_anime_my_neighbor_totoro_000000172.mp3",
            "hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg"
        ],
        stored.iter().map(|s| s.split('?').next().unwrap()).collect::<Vec<_>>()
    );
    assert_eq!("[sound:hiroi_tatoeba_3.mp3]", fields["Audio"]);
    let examples = &fields["Examples"];
    assert!(examples.contains("[sound:hiroi_tatoeba_3.mp3]</div>") && examples.contains("[sound:hiroi_tatoeba_4.mp3]</div>"), "{examples}");
    assert!(
        examples.contains(
            "<div class=\"hiroi-example-image image tappable\"><img src=\"hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg\"></div>"
        ),
        "{examples}"
    );
}

#[tokio::test]
async fn keeps_the_last_answers_so_a_card_neednt_ask_again() {
    let asked = asked_list();
    let sources = examples(Some(&tatoeba(&[])), Some(IMMERSION_KIT_ANSWER), Some(asked.clone()));
    // The panel's examples, then the card's
    sources.find_all(IMMERSION_KIT, "食べる", 10, None).await.unwrap();
    CardData { examples: sources, ..CardData::new(term(), "", 0, 0) }.example(IMMERSION_KIT).await.unwrap();
    assert_eq!(1, asked.lock().unwrap().iter().filter(|u| u.contains("immersionkit")).count());
}

/// An Immersion Kit answer with an example of 食べる for each of `ids`, their files at …/{id}.mp3 and .jpg
fn kit_examples(ids: &[i32]) -> String {
    let examples: Vec<String> = ids
        .iter()
        .map(|id| {
            format!(
                r#"{{"id":"anime_a_{id}","sentence":"食べて{id}","word_list":["食べ","て","{id}"],"title":"a",
            "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/A/media/{id}.mp3",
            "image":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/A/media/{id}.jpg"}}"#
            )
        })
        .collect();
    format!(r#"{{"examples":[{}]}}"#, examples.join(","))
}

/// Answers as [examples] does, but not with the files whose names end in one of `missing`
fn examples_without(immersion_kit_answer: String, missing: &[&str]) -> Arc<ExampleSentences<impl Fetch + use<>>> {
    let missing: Vec<String> = missing.iter().map(|m| m.to_string()).collect();
    Arc::new(ExampleSentences::with_corpus(
        move |url: &str| -> Option<Vec<u8>> {
            if url.starts_with("https://api.tatoeba.org/v1/sentences") {
                Some(tatoeba(&[]).into_bytes())
            } else if url.starts_with("https://apiv2.immersionkit.com/search") {
                Some(immersion_kit_answer.clone().into_bytes())
            } else if missing.iter().any(|m| url.ends_with(m.as_str())) {
                None
            } else {
                Some(format!("file at {url}").into_bytes())
            }
        },
        no_corpus,
    ))
}

#[tokio::test]
async fn takes_the_next_example_when_ones_files_cant_be_downloaded() {
    let fields = [("Sentence", "{example-sentence}"), ("Audio", "{example-sentence-audio}"), ("Image", "{example-sentence-image}")];
    // The first's recording and the second's picture are gone: the third, with both
    let mut data = CardData { examples: examples_without(kit_examples(&[1, 2, 3]), &["/1.mp3", "/2.jpg"]), ..CardData::new(term(), "", 0, 0) };
    let (stored, filled) = add_card(&fields, &mut data).await;
    assert_eq!("<b>食べて</b>3", filled["Sentence"]);
    assert_eq!("[sound:hiroi_immersionkit_anime_a_3.mp3]", filled["Audio"]);
    assert_eq!("<img src=\"hiroi_immersionkit_anime_a_3.jpg\">", filled["Image"]);
    assert!(stored.contains(&"hiroi_immersionkit_anime_a_3.mp3".to_string()) && stored.contains(&"hiroi_immersionkit_anime_a_3.jpg".to_string()), "{stored:?}");
    assert_eq!(None, markers(&fields, &data).await.1);
    // In a list, the next takes the place of one whose file is gone
    let mut list = CardData { examples: examples_without(kit_examples(&[1, 2, 3]), &["/1.mp3"]), ..CardData::new(term(), "", 0, 0) };
    let (_, listed) = add_card(&[("Examples", "{immersion-kit-sentences}")], &mut list).await;
    let examples = &listed["Examples"];
    assert!(examples.contains("食べて</b>2") && examples.contains("食べて</b>3") && !examples.contains("食べて</b>1"), "{examples}");
    // None's can be had: the first, saying why it has no recording
    let mut none = CardData { examples: examples_without(kit_examples(&[1, 2]), &[".mp3"]), ..CardData::new(term(), "", 0, 0) };
    let (_, without) = add_card(&[("Sentence", "{example-sentence}"), ("Audio", "{example-sentence-audio}")], &mut none).await;
    assert_eq!("<b>食べて</b>1", without["Sentence"]);
    assert_eq!("", without["Audio"]);
    assert!(markers(&[("Audio", "{example-sentence-audio}")], &none).await.1.unwrap().contains("couldn't download"));
}
