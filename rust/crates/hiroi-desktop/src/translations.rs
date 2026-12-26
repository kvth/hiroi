//! Translates with the services set up, in their order, until one has a translation, as the
//! phone's Translations.kt: Firefox's models and LFM2 on this computer ([offline_translation]),
//! DeepL, LibreTranslate and URLs of your own over the network (core's [OnlineTranslation]); the
//! phone's "app" (a translation app) is passed over. Translations are kept for a while (the last
//! [CACHE_SIZE]), so a block translated again, or a card made from it, asks no service again.
//! Awaited on tokio.

use std::sync::{Arc, LazyLock, Mutex};

use hiroi_core::translation::online_translation::{OnlineTranslation, Options};
use hiroi_core::translation::screen_translation;
use hiroi_core::translation::translation_service::{TargetLanguage, TranslationService};
use hiroi_core::translation::translation_settings::TranslationSettings;
use indexmap::IndexMap;

use crate::{desktop, offline_translation};

const CACHE_SIZE: usize = 200;

/// Translations by service, language and text, the least recently used first
static CACHE: LazyLock<Mutex<IndexMap<String, String>>> = LazyLock::new(Mutex::default);

static ONLINE: LazyLock<OnlineTranslation<hiroi_core::translation::online_translation::ReqwestHttp>> =
    LazyLock::new(OnlineTranslation::default);

/// A translation and the service it's by
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    pub text: String,
    pub service: TranslationService,
}

/// What a translation is for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// A single sentence: the results', a card's, a block's in the panel or right clicked
    Single,
    /// Every block on the screen (文A): LFM2 passed over, as it takes a while a block
    Screen,
    /// A block right clicked (long-pressed on the phone): LFM2 first where it's set up, even
    /// below Firefox's models
    Held,
}

/// The settings' services, the language to translate into and DeepL's formality
pub fn settings() -> (Vec<TranslationService>, String, String) {
    let store = desktop::preferences("translation");
    let settings = TranslationSettings::new(&*store);
    (settings.services(), settings.target(), settings.formality())
}

/// A service's name, for its reasons
pub fn label(service: &TranslationService) -> &'static str {
    match service.type_.as_str() {
        "firefox" => "Firefox's models",
        "lfm2" => "LFM2",
        "deepl" => "DeepL",
        "libretranslate" => "LibreTranslate",
        "custom" => "Custom URL",
        _ => "Send to a translation app",
    }
}

fn key(service: &TranslationService, source: &str, target: &str, text: &str, extra: &[&str]) -> String {
    let mut parts = vec![service.type_.as_str(), service.url.as_str(), source, target, text];
    parts.extend_from_slice(extra);
    parts.join("\u{0}")
}

fn cached(key: &str) -> Option<String> {
    let mut cache = CACHE.lock().unwrap_or_else(|it| it.into_inner());
    let value = cache.shift_remove(key)?;
    cache.insert(key.to_owned(), value.clone());
    Some(value)
}

fn keep(key: String, value: String) {
    let mut cache = CACHE.lock().unwrap_or_else(|it| it.into_inner());
    cache.shift_remove(&key);
    cache.insert(key, value);
    while cache.len() > CACHE_SIZE {
        cache.shift_remove_index(0);
    }
}

/// LFM2's translation of `text`, if it has made one: of the text as one piece
/// (ScreenTranslation.source), as the screen's blocks are translated, so a block's text with its
/// lines apart (the panel's) finds the same
pub fn cached_lfm2(text: &str, target: &str, source: &str) -> Option<String> {
    let lfm2 = TranslationService::new("lfm2");
    let whole = screen_translation::source(text);
    [text, whole.as_str()]
        .iter()
        .find_map(|it| cached(&key(&lfm2, source, target, it, &[])))
}

/// `text` from Japanese into the settings' language by the first service that has a translation
pub async fn translate(text: &str, purpose: Purpose) -> Result<Translated, String> {
    let (_, target, _) = settings();
    translate_into(text, &target, purpose).await
}

/// `text` from Japanese into `target` (one of the languages chosen) by the first service that has a translation
pub async fn translate_into(text: &str, target: &str, purpose: Purpose) -> Result<Translated, String> {
    let (services, _, _) = settings();
    let texts = [text.to_string()];
    translate_all(&texts, &services, target, TargetLanguage::JAPANESE, None, purpose)
        .await
        .shift_remove(text)
        .unwrap_or_else(|| Err("No translation".into()))
}

/// LFM2's translation of `text` alone (a block in the background), from Japanese into the
/// settings' language, kept as the services' are; `on_text` gets it as it grows
pub async fn translate_lfm2(text: &str, on_text: Option<Arc<dyn Fn(&str) + Send + Sync>>) -> Result<String, String> {
    let (_, target, _) = settings();
    let source = TargetLanguage::JAPANESE;
    let lfm2 = TranslationService::new("lfm2");
    let key = key(&lfm2, source, &target, text, &[]);
    if let Some(known) = cached(&key) {
        return Ok(known);
    }
    let translation = offline_translation::translate_lfm2(text, source, &target, on_text, true).await?;
    if translation.is_empty() {
        return Err("Empty translation".into());
    }
    keep(key, translation.clone());
    Ok(translation)
}

/// Each of `texts` from `source` into `target` by the first of `services` that has a
/// translation for it: DeepL translates those it's given in one request, Firefox's models in one
/// go, the others one at a time. DeepL also gets the `context` the texts are in. A text no
/// service could translate has each one's reason.
pub async fn translate_all(
    texts: &[String],
    services: &[TranslationService],
    target: &str,
    source: &str,
    context: Option<&str>,
    purpose: Purpose,
) -> IndexMap<String, Result<Translated, String>> {
    let (_, _, formality) = settings();
    let background = {
        let store = desktop::preferences("translation");
        TranslationSettings::new(&*store).background()
    };
    let mut done: IndexMap<String, Translated> = IndexMap::new();
    let mut errors: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut left: Vec<String> = Vec::new();
    for text in texts {
        if !left.contains(text) {
            left.push(text.clone());
        }
    }
    let mut services: Vec<&TranslationService> = services.iter().collect();
    if purpose == Purpose::Held {
        services.sort_by_key(|it| it.type_ != "lfm2");
    }
    for service in services
        .into_iter()
        .filter(|it| it.in_place() && !(purpose == Purpose::Screen && it.type_ == "lfm2"))
    {
        if left.is_empty() {
            break;
        }
        // DeepL's translation may differ with the text around it and the formality asked for
        let extra: Vec<&str> = if service.type_ == "deepl" {
            vec![context.unwrap_or_default(), formality.as_str()]
        } else {
            Vec::new()
        };
        // Translated by LFM2 already (in the background, or right clicked): that, better, rather
        // than Firefox's, even one kept from before (the panel's, LFM2's still coming then)
        if service.type_ == "firefox" && background {
            for text in &left {
                if let Some(known) = cached_lfm2(text, target, source) {
                    done.insert(
                        text.clone(),
                        Translated {
                            text: known,
                            service: TranslationService::new("lfm2"),
                        },
                    );
                }
            }
        }
        let mut asked: Vec<String> = Vec::new();
        let unknown: Vec<String> = left.iter().filter(|it| !done.contains_key(*it)).cloned().collect();
        for text in &unknown {
            match cached(&key(service, source, target, text, &extra)) {
                Some(known) => {
                    done.insert(
                        text.clone(),
                        Translated {
                            text: known,
                            service: service.clone(),
                        },
                    );
                }
                None => asked.push(text.clone()),
            }
        }
        let mut failed = |text: &str, error: &str| {
            errors
                .entry(text.to_owned())
                .or_default()
                .push(format!("{}: {error}", label(service)));
        };
        let answers: Vec<(String, Result<String, String>)> = match service.type_.as_str() {
            _ if asked.is_empty() => Vec::new(),
            "deepl" | "firefox" => {
                let all = if service.type_ == "deepl" {
                    let options = Options {
                        source,
                        context,
                        formality: &formality,
                    };
                    ONLINE
                        .translate_all(service, &asked, target, &options)
                        .await
                        .map_err(|it| it.message().to_owned())
                } else {
                    offline_translation::translate_firefox(asked.clone(), source, target).await
                };
                match all {
                    Ok(all) => asked.iter().cloned().zip(all.into_iter().map(Ok)).collect(),
                    Err(error) => asked.iter().map(|it| (it.clone(), Err(error.clone()))).collect(),
                }
            }
            "lfm2" => {
                // All at once, which LFM2 translates up to four of together
                let mut all = tokio::task::JoinSet::new();
                for (i, text) in asked.iter().enumerate() {
                    let (text, source, target) = (text.clone(), source.to_owned(), target.to_owned());
                    all.spawn(async move { (i, offline_translation::translate_lfm2(&text, &source, &target, None, false).await) });
                }
                let mut answers: Vec<Option<Result<String, String>>> = vec![None; asked.len()];
                while let Some(joined) = all.join_next().await {
                    if let Ok((i, answer)) = joined {
                        answers[i] = Some(answer);
                    }
                }
                let stopped = || Err("The translation stopped".to_string());
                asked
                    .iter()
                    .cloned()
                    .zip(answers.into_iter().map(|it| it.unwrap_or_else(stopped)))
                    .collect()
            }
            _ => {
                let options = Options {
                    source,
                    context: None,
                    formality: &formality,
                };
                let mut answers = Vec::new();
                for text in &asked {
                    let answer = ONLINE
                        .translate(service, text, target, &options)
                        .await
                        .map_err(|it| it.message().to_owned());
                    answers.push((text.clone(), answer));
                }
                answers
            }
        };
        for (text, answer) in answers {
            match answer {
                Ok(translation) if !translation.is_empty() => {
                    keep(key(service, source, target, &text, &extra), translation.clone());
                    done.insert(
                        text,
                        Translated {
                            text: translation,
                            service: service.clone(),
                        },
                    );
                }
                Ok(_) => failed(&text, "Empty translation"),
                Err(error) => {
                    log::warn!("{} couldn't translate: {error}", service.type_);
                    failed(&text, &error);
                }
            }
        }
        left.retain(|it| !done.contains_key(it));
    }
    texts
        .iter()
        .map(|text| {
            let result = match done.get(text) {
                Some(it) => Ok(it.clone()),
                None => Err(errors
                    .get(text)
                    .map(|it| it.join("\n"))
                    .unwrap_or_else(|| "No translation service is set up (Settings → Translation)".into())),
            };
            (text.clone(), result)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_keeps_the_last_used() {
        let service = TranslationService::new("firefox");
        let first = key(&service, "ja", "en", "キャッシュの最初", &[]);
        keep(first.clone(), "the first".into());
        for i in 0..CACHE_SIZE - 1 {
            keep(key(&service, "ja", "en", &format!("キャッシュ{i}"), &[]), i.to_string());
            if i == CACHE_SIZE / 2 {
                // Used again: kept longer
                assert_eq!(cached(&first).as_deref(), Some("the first"));
            }
        }
        keep(key(&service, "ja", "en", "キャッシュの最後", &[]), "the last".into());
        assert_eq!(cached(&first).as_deref(), Some("the first"));
        assert!(CACHE.lock().unwrap().len() <= CACHE_SIZE);
        // DeepL's context and formality are part of its key
        let deepl = TranslationService::new("deepl");
        assert_ne!(key(&deepl, "ja", "en", "文", &["前", "more"]), key(&deepl, "ja", "en", "文", &["前", "less"]));
    }

    #[test]
    fn lfm2s_translation_is_found_for_the_block_with_its_lines_apart() {
        let lfm2 = TranslationService::new("lfm2");
        let block = "通知が\n届かなかった。";
        keep(key(&lfm2, "ja", "de", &screen_translation::source(block), &[]), "Die Nachricht kam nicht an.".into());
        assert_eq!(cached_lfm2(block, "de", "ja").as_deref(), Some("Die Nachricht kam nicht an."));
        assert_eq!(cached_lfm2(block, "fr", "ja"), None);
    }

    #[test]
    fn services_have_the_phones_names() {
        assert_eq!(label(&TranslationService::new("firefox")), "Firefox's models");
        assert_eq!(label(&TranslationService::new("lfm2")), "LFM2");
        assert_eq!(label(&TranslationService::new("app")), "Send to a translation app");
    }

    /// `%XX` sequences decoded, as a query's text is sent
    fn percent_decoded(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            match (bytes[i], text.get(i + 1..i + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
                (b'%', Some(byte)) => {
                    out.push(byte);
                    i += 3;
                }
                (byte, _) => {
                    out.push(byte);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// A server of its own on 127.0.0.1: /down answers HTTP 500, anything else `{"translatedText": "[text]"}`
    fn translation_server() -> u16 {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
                // The rest of the request's head
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                        break;
                    }
                }
                let (status, body) = if path.starts_with("/down") {
                    ("500 Internal Server Error", "down".to_owned())
                } else {
                    let text = path.split("q=").nth(1).unwrap_or_default().split('&').next().unwrap_or_default();
                    ("200 OK", serde_json::json!({ "translatedText": format!("[{}]", percent_decoded(text)) }).to_string())
                };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        port
    }

    /// The services in the settings are tried in their order until one translates (the Kotlin
    /// desktop's TranslationTest.theFirstServiceThatAnswersTranslates; the desktop translates
    /// with Firefox's models itself now, so the one that fails is a URL that answers HTTP 500)
    #[test]
    fn the_first_service_that_answers_translates() {
        let _folders = crate::paths::test_folders();
        let port = translation_server();
        let down = TranslationService::new("custom").with_url(&format!("http://127.0.0.1:{port}/down?q={{text}}&to={{target}}"));
        let up = TranslationService::new("custom").with_url(&format!("http://127.0.0.1:{port}/?q={{text}}&to={{target}}"));
        let store = desktop::preferences("translation");
        let settings = TranslationSettings::new(&*store);
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();

        // The phone's translation app is passed over, the URL that fails tried first
        settings.set_services(&[down.clone(), TranslationService::new("app"), up.clone()]);
        let translated = runtime.block_on(translate("猫です", Purpose::Single)).unwrap();
        assert_eq!(Translated { text: "[猫です]".into(), service: up }, translated);

        settings.set_services(std::slice::from_ref(&down));
        let error = runtime.block_on(translate("犬です", Purpose::Single)).unwrap_err();
        assert!(error.starts_with(&format!("{}:", label(&down))), "{error}");

        settings.set_services(&[]);
        let error = runtime.block_on(translate("鳥です", Purpose::Single)).unwrap_err();
        assert_eq!("No translation service is set up (Settings → Translation)", error);
    }
}
