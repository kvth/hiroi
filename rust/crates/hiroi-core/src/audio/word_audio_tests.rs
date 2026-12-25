use std::io;
use std::sync::Mutex;

use super::*;
use crate::translation::online_translation::HttpResponse;

/// Kotlin's `fetch` and `post` lambdas as an [Http]: given the URL and the form posted (None for
/// a GET), the bytes, or None for a failed request
pub(crate) struct FnHttp {
    answer: Box<dyn Fn(&str, Option<&str>) -> Option<Vec<u8>> + Send + Sync>,
}

impl FnHttp {
    pub(crate) fn new(answer: impl Fn(&str, Option<&str>) -> Option<Vec<u8>> + Send + Sync + 'static) -> Self {
        FnHttp { answer: Box::new(answer) }
    }
}

impl Http for FnHttp {
    async fn request(&self, url: &str, _headers: &[(&str, &str)], body: Option<&str>) -> io::Result<HttpResponse> {
        match (self.answer)(url, body) {
            Some(bytes) => Ok(HttpResponse::new(200, bytes)),
            None => Err(io::Error::other("failed")),
        }
    }
}

#[test]
fn asks_japanese_pod101_as_yomitan_does() {
    assert_eq!(
        "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kanji=%E9%A3%9F%E3%81%B9%E3%82%8B&kana=%E3%81%9F%E3%81%B9%E3%82%8B",
        jpod101_url("食べる", "たべる")
    );
    // A word in kana alone goes by its reading only
    assert_eq!(
        "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kana=%E3%81%BE%E3%81%BE",
        jpod101_url("まま", "まま")
    );
}

#[test]
fn fills_custom_urls() {
    assert_eq!(
        "http://localhost:5050/?term=猫&reading=ねこ&lang=ja&x={x}",
        custom_url(
            "http://localhost:5050/?term={term}&reading={reading}&lang={language}&x={x}",
            "猫",
            "ねこ"
        )
    );
}

#[test]
fn reads_custom_json_lists() {
    let source = AudioSource::with_url("custom-json", "http://localhost/{term}");
    let infos = custom_json(
        &source,
        r#"{"type":"audioSourceList","audioSources":[{"url":"http://a/1.mp3","name":"NHK"},{"url":"http://a/2.ogg"}]}"#,
    )
    .unwrap();
    let pairs: Vec<(Option<&str>, Option<&str>)> = infos.iter().map(|i| (i.url.as_deref(), i.name.as_deref())).collect();
    assert_eq!(vec![(Some("http://a/1.mp3"), Some("NHK")), (Some("http://a/2.ogg"), None)], pairs);
}

#[test]
fn finds_jishos_recording() {
    let html = r#"<div><audio id="audio_食べる:たべる"><source src="//d1vjc5dkcd3yh2.cloudfront.net/audio/abc.mp3" type="audio/mpeg"></audio></div>"#;
    assert_eq!(
        Some("https://d1vjc5dkcd3yh2.cloudfront.net/audio/abc.mp3".to_string()),
        jisho_audio(html, "食べる", "たべる", "https://jisho.org/search/%E9%A3%9F%E3%81%B9%E3%82%8B")
    );
    assert_eq!(None, jisho_audio(html, "食べる", "くう", "https://jisho.org/search/x"));
}

/// Two rows of JapanesePod101's dictionary answer, as it sends them
fn dictionary_row(audio: &str, word: &str, kana: &str) -> String {
    format!(
        r#"
        <div class="dc-box--white dc-result-row">
            <div class='dc-result-row__player-field'>
                <div class="di-player"><audio preload="none" controls><source src="{audio}" type="audio/mp3"></audio></div>
                <div class="di-player play05"><audio preload="none" controls data-speed="0.5"><source src="{audio}" type="audio/mp3"></audio></div>
            </div>
            <div class="dc-result-row__vocab-field" lang=ja>
                <span class="dc-vocab-wrap"><span  class='dc-vocab'>{word}</span></span>
                <span class='dc-vocab_kana'>{kana}</span><span class='dc-vocab_romanization'>x</span>
            </div>
        </div>"#
    )
}

#[tokio::test]
async fn finds_language_pod101s_recordings_as_yomitan() {
    let html = format!(
        r#"<div class="dc-box--f4f5f8 dc-result-header"></div>{}{}"#,
        dictionary_row("https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3", "食べる", "たべる"),
        dictionary_row("/audio/700.mp3", "食べる", "くう")
    );
    let page = LANGUAGEPOD101_DICTIONARY;
    // The rows with the word's reading, each recording once
    assert_eq!(
        vec!["https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3"],
        language_pod101_audio(&html, "食べる", "たべる", page)
    );
    // A word in kana alone takes every row
    assert_eq!(
        vec![
            "https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3",
            "https://www.japanesepod101.com/audio/700.mp3"
        ],
        language_pod101_audio(&html, "たべる", "たべる", page)
    );
    assert_eq!(Vec::<String>::new(), language_pod101_audio(&html, "食べる", "のむ", page));

    // Asked with the form Yomitan posts
    let posted = std::sync::Arc::new(Mutex::new(None));
    let kept = posted.clone();
    let answer = html.clone();
    let audio = WordAudio::new(FnHttp::new(move |url, form| {
        let form = form?;
        *kept.lock().unwrap() = Some((url.to_string(), form.to_string()));
        Some(answer.clone().into_bytes())
    }));
    let infos = audio.infos(&AudioSource::new("language-pod-101"), "食べる", "たべる").await;
    assert_eq!(
        vec![Some("https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3")],
        infos.iter().map(|i| i.url.as_deref()).collect::<Vec<_>>()
    );
    assert_eq!(
        Some((
            page.to_string(),
            "post=dictionary_reference&match_type=exact&search_query=%E9%A3%9F%E3%81%B9%E3%82%8B&vulgar=true".to_string()
        )),
        *posted.lock().unwrap()
    );
}

#[tokio::test]
async fn finds_lingua_libre_and_wiktionary_recordings_on_commons() {
    let search = r#"{"query":{"search":[{"title":"File:LL-Q5287 (jpn)-葵心-猫.wav"},{"title":"File:LL-Q5287 (jpn)-葵心-猫又.wav"}]}}"#;
    let files = r#"{"query":{"pages":{
        "1":{"title":"File:LL-Q5287 (jpn)-葵心-猫.wav","imageinfo":[{"user":"葵心","url":"https://upload.wikimedia.org/a/LL-Q5287_(jpn)-葵心-猫.wav"}]},
        "2":{"title":"File:LL-Q5287 (jpn)-葵心-猫又.wav","imageinfo":[{"user":"葵心","url":"https://upload.wikimedia.org/a/LL-Q5287_(jpn)-葵心-猫又.wav"}]}}}}"#;
    let asked = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
    let kept = asked.clone();
    let audio = WordAudio::new(FnHttp::new(move |url, _| {
        kept.lock().unwrap().push(url.to_string());
        Some(if url.contains("list=search") { search } else { files }.as_bytes().to_vec())
    }));
    // Only the word's own file, named by who recorded it
    let infos = audio.infos(&AudioSource::new("lingua-libre"), "猫", "ねこ").await;
    let pairs: Vec<(Option<&str>, Option<&str>)> = infos.iter().map(|i| (i.url.as_deref(), i.name.as_deref())).collect();
    assert_eq!(
        vec![(Some("https://upload.wikimedia.org/a/LL-Q5287_(jpn)-葵心-猫.wav"), Some("葵心"))],
        pairs
    );
    // A search, then one request for all the files it found
    let asked = asked.lock().unwrap();
    assert_eq!(2, asked.len());
    assert!(
        asked[0].contains("srsearch=intitle%3A%2F-%E7%8C%AB.wav%2Fi+incategory%3A%22Lingua_Libre_pronunciation-jpn%22"),
        "{}",
        asked[0]
    );
    assert!(
        asked[1].contains("titles=File%3ALL-Q5287+%28jpn%29-%E8%91%B5%E5%BF%83-%E7%8C%AB.wav%7CFile%3A"),
        "{}",
        asked[1]
    );

    // Wiktionary's names: ja-{word}.ogg, a number after it, or a region before it
    assert_eq!(Some("Someone".to_string()), wiktionary_name("File:Ja-猫.ogg", "Someone", "猫"));
    assert_eq!(Some("Someone".to_string()), wiktionary_name("File:ja-猫2.ogg", "Someone", "猫"));
    assert_eq!(
        Some("(Japan) Someone".to_string()),
        wiktionary_name("File:ja-jp-猫.ogg", "Someone", "猫")
    );
    assert_eq!(None, wiktionary_name("File:ja-猫又.ogg", "Someone", "猫"));
    assert_eq!(None, lingua_libre_name("File:LL-Q5287 (jpn)-Other-猫.wav", "葵心", "猫"));
}

#[tokio::test]
async fn skips_japanese_pod101s_no_audio_clip_and_tries_the_next_source() {
    let no_audio = b"the clip saying there's no audio".to_vec();
    let real = vec![1u8, 2, 3];
    let hash = sha256_hex(&no_audio);
    let (clip, recording) = (no_audio.clone(), real.clone());
    let audio = WordAudio::new(FnHttp::new(move |url, _| {
        Some(if url.contains("languagepod101") {
            clip.clone()
        } else {
            recording.clone()
        })
    }))
    .with_no_audio(&hash);
    let sources = [AudioSource::new("jpod101"), AudioSource::with_url("custom", "http://custom/{term}")];
    let found = audio.first(&sources, "猫", "ねこ", true).await.unwrap();
    assert_eq!("custom", found.info.source.type_);
    assert_eq!(Some(real.clone()), found.bytes);
    // A real JapanesePod101 recording plays
    let recording = real.clone();
    let plays = WordAudio::new(FnHttp::new(move |_, _| Some(recording.clone()))).with_no_audio(&hash);
    assert_eq!(
        "jpod101",
        plays.first(&sources, "猫", "ねこ", true).await.unwrap().info.source.type_
    );
    // None anywhere
    assert_eq!(
        None,
        WordAudio::new(FnHttp::new(|_, _| None)).first(&sources, "猫", "ねこ", true).await
    );
}

#[tokio::test]
async fn speaks_only_when_allowed() {
    let sources = [
        AudioSource::new("text-to-speech-reading"),
        AudioSource::with_url("custom", "http://x/{term}"),
    ];
    let audio = WordAudio::new(FnHttp::new(|_, _| Some(vec![9])));
    assert_eq!(
        Some("ねこ"),
        audio.first(&sources, "猫", "ねこ", true).await.unwrap().info.speak.as_deref()
    );
    // For a card: text-to-speech can't be stored, so the next source
    assert_eq!(
        "custom",
        audio.first(&sources, "猫", "ねこ", false).await.unwrap().info.source.type_
    );
}

/// Not in Kotlin's tests: the SHA-256 (Kotlin has it from the JDK) and Java's URI resolution
#[test]
fn sha256_and_uris_as_java_has_them() {
    assert_eq!("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", sha256_hex(b""));
    assert_eq!(
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        sha256_hex(b"abc")
    );
    assert_eq!(
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")
    );
    assert_eq!("https://a.com/x/c.mp3", resolve("https://a.com/x/b", "c.mp3"));
    assert_eq!("https://a.com/c.mp3", resolve("https://a.com/x/y/b", "../../c.mp3"));
    assert_eq!("http://b.org/c", resolve("https://a.com/x/b", "http://b.org/c"));
    assert_eq!("https://a.com/x/b?q=1", resolve("https://a.com/x/b", "b?q=1"));
}

/// The network's futures can be spawned on a multi-threaded runtime (checked by compiling)
#[cfg(feature = "net")]
#[allow(dead_code)]
fn futures_are_send(
    audio: &WordAudio<crate::translation::online_translation::ReqwestHttp>,
    sources: &[AudioSource],
    translation: &crate::translation::online_translation::OnlineTranslation<crate::translation::online_translation::ReqwestHttp>,
    service: &crate::translation::translation_service::TranslationService,
    anki: &crate::anki::anki_connect::AnkiConnect<crate::anki::anki_connect::HttpTransport>,
) {
    use crate::anki::anki_backend::AnkiBackend;
    fn send<T: Send>(_: T) {}
    send(audio.first(sources, "", "", true));
    send(http_get(&audio_http(), ""));
    send(translation.translate_all(service, &[], "en", &Default::default()));
    send(anki.notes_in_deck("", "", &[]));
    send(anki.duplicate_notes(&[], |_| String::new()));
}
