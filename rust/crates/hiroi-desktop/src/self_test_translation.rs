//! The self-test's translation on this computer ([crate::self_test]), with
//! `$HIROI_SELF_TEST_TRANSLATION` (`firefox`, or `firefox,lfm2`): through the Settings page's
//! messages, Firefox's models for Japanese → English downloaded (and LFM2's), the services set to
//! them, then the Help's example sentences translated by them as the overlay's 文A and a card ask
//! (core's lookups not involved), timed, and LFM2's translation as it grows; the overlay's 文A
//! right clicked translates the screen with LFM2 then ([crate::self_test_overlay]); at the end
//! ([finish]) the models are deleted through the page again (so the next run downloads them anew;
//! `$HIROI_SELF_TEST_KEEP_MODELS` keeps them).

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gtk::glib;
use hiroi_core::translation::translation_service::{TargetLanguage, TranslationService};
use serde_json::Value as Json;

use crate::main_window::MainWindow;
use crate::self_test::{Events, ms};
use crate::self_test_window::ask;
use crate::translations::{self, Purpose};
use crate::{offline_translation, runtime};

const SENTENCES: [&str; 5] = [
    "昨日、友達に新しいアプリを教えてもらいました。",
    "早速使ってみたけど、設定を変えなかったので、",
    "通知が届かなかった。",
    "毎日、日本語を勉強しています。",
    "子供の頃は野菜を食べさせられた。",
];

/// How long a download may take here
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);

pub async fn run(window: &MainWindow, events: &mut Events, report: &mut String) -> Result<(), String> {
    let Some(wanted) = std::env::var("HIROI_SELF_TEST_TRANSLATION").ok().filter(|it| !it.is_empty()) else {
        return Ok(());
    };
    let lfm2 = wanted.split(',').any(|it| it.trim() == "lfm2");
    ask(window, events, "{type: 'set', section: 'translation', key: 'target', value: 'en'}").await?;
    let models = ask(window, events, "{type: 'translationModels'}").await?;
    writeln!(
        report,
        "translation models: {} | {}",
        models["firefox"]["text"], models["lfm2"]["text"]
    )
    .unwrap();
    let types = ask(window, events, "{type: 'translationServices'}").await?;
    writeln!(report, "  services offered: {}", types["types"]).unwrap();

    download(window, events, report, "firefox").await?;
    if lfm2 {
        download(window, events, report, "lfm2").await?;
    }
    let services = if lfm2 {
        "[{type: 'lfm2', url: '', key: ''}, {type: 'firefox', url: '', key: ''}]"
    } else {
        "[{type: 'firefox', url: '', key: ''}]"
    };
    ask(window, events, &format!("{{type: 'setTranslationServices', services: {services}}}")).await?;
    let saved = ask(window, events, "{type: 'translationServices'}").await?;
    writeln!(report, "  services set: {}", saved["services"]).unwrap();

    // As 文A translates the screen: every block by Firefox's models (LFM2 passed over)
    let texts: Vec<String> = SENTENCES.iter().map(|it| it.to_string()).collect();
    for round in ["first, with loading", "again"] {
        let all = texts.clone();
        let started = Instant::now();
        let translated = runtime::run(async move {
            let (services, target, _) = translations::settings();
            // Not from the cache, which would answer the second round
            let services: Vec<TranslationService> = services
                .into_iter()
                .map(|it| it.with_url(&format!("{:?}", Instant::now())))
                .collect();
            translations::translate_all(&all, &services, &target, TargetLanguage::JAPANESE, None, Purpose::Screen).await
        })
        .await;
        writeln!(
            report,
            "  Firefox's models, the screen's {} sentences ({round}): {:.1} ms",
            texts.len(),
            ms(started.elapsed())
        )
        .unwrap();
        for (text, result) in &translated {
            let translation = result.as_ref().map_err(|it| format!("{text}: {it}"))?;
            if translation.service.type_ != "firefox" {
                return Err(format!("{text} translated by {}, not Firefox's models", translation.service.type_));
            }
            if round == "again" {
                continue;
            }
            writeln!(report, "    {text} → {}", translation.text).unwrap();
        }
    }
    let started = Instant::now();
    let one = runtime::run(async { offline_translation::translate_firefox(vec![SENTENCES[3].to_string()], "ja", "en").await }).await?;
    writeln!(
        report,
        "  Firefox's models, one sentence: {:.1} ms ({})",
        ms(started.elapsed()),
        one.join("")
    )
    .unwrap();

    if lfm2 {
        #[cfg(feature = "lfm2")]
        writeln!(report, "  LFM2 runs ggml's {:?} CPU code", hiroi_translation::llm::cpu_code()).unwrap();
        // A sentence for a card or the panel: LFM2 first
        for round in ["first, with loading", "again"] {
            let started = Instant::now();
            let sentence = if round == "again" { SENTENCES[4] } else { SENTENCES[0] };
            let translated = runtime::run(async move { translations::translate(sentence, Purpose::Single).await }).await?;
            writeln!(
                report,
                "  LFM2, one sentence ({round}): {:.1} ms: {sentence} → {} (by {})",
                ms(started.elapsed()),
                translated.text,
                translated.service.type_
            )
            .unwrap();
            if translated.service.type_ != "lfm2" {
                return Err(format!("translated by {}, not LFM2", translated.service.type_));
            }
        }
        // As it grows
        let grown = Arc::new(Mutex::new(Vec::<(f64, String)>::new()));
        let seen = grown.clone();
        let started = Instant::now();
        let on_text: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |text: &str| {
            seen.lock().unwrap().push((ms(started.elapsed()), text.to_owned()));
        });
        let done = runtime::run(async move { translations::translate_lfm2(SENTENCES[1], Some(on_text)).await }).await?;
        let grown = grown.lock().unwrap();
        let first = grown.first().map(|it| it.0).unwrap_or_default();
        writeln!(
            report,
            "  LFM2 as it grows: {} steps, the first after {first:.1} ms, all in {:.1} ms: {}",
            grown.len(),
            ms(started.elapsed()),
            done
        )
        .unwrap();
        if grown.len() < 2 || grown.last().map(|it| it.1.as_str()) != Some(done.as_str()) {
            return Err(format!("LFM2's translation didn't grow to its end: {:?}", grown.last()));
        }
        // LFM2 into another language goes on with Firefox's models: not tried (another 40 MB)
    }

    // The default profile's services as they were (the overlay's own has its own)
    ask(window, events, "{type: 'setTranslationServices', services: []}").await?;
    Ok(())
}

/// The models deleted through the Settings page, after the overlay (which uses LFM2 if it's here)
pub async fn finish(window: &MainWindow, events: &mut Events, report: &mut String) -> Result<(), String> {
    let Some(wanted) = std::env::var("HIROI_SELF_TEST_TRANSLATION").ok().filter(|it| !it.is_empty()) else {
        return Ok(());
    };
    let lfm2 = wanted.split(',').any(|it| it.trim() == "lfm2");
    if std::env::var_os("HIROI_SELF_TEST_KEEP_MODELS").is_none() {
        for engine in if lfm2 { vec!["lfm2", "firefox"] } else { vec!["firefox"] } {
            ask(window, events, &format!("{{type: 'deleteModel', engine: '{engine}'}}")).await?;
        }
        let models = ask(window, events, "{type: 'translationModels'}").await?;
        writeln!(
            report,
            "translation models deleted: {} | {}",
            models["firefox"]["text"], models["lfm2"]["text"]
        )
        .unwrap();
        if models["firefox"]["ready"] == Json::Bool(true) || models["lfm2"]["deletable"] == Json::Bool(true) {
            return Err("a model is still there after Delete".into());
        }
    }
    Ok(())
}

/// `engine`'s model downloaded through the Settings page's Download, its state asked until it's there
async fn download(window: &MainWindow, events: &mut Events, report: &mut String, engine: &str) -> Result<(), String> {
    let started = Instant::now();
    ask(window, events, &format!("{{type: 'downloadModel', engine: '{engine}'}}")).await?;
    let last = loop {
        glib::timeout_future(Duration::from_millis(500)).await;
        let models = ask(window, events, "{type: 'translationModels'}").await?;
        let model = &models[engine];
        let last = model["text"].as_str().unwrap_or_default().to_owned();
        if model["ready"] == Json::Bool(true) && model["working"] == Json::Bool(false) {
            break last;
        }
        if model["working"] == Json::Bool(false) && started.elapsed() > Duration::from_secs(2) {
            return Err(format!("{engine}'s download stopped: {last}"));
        }
        if started.elapsed() > DOWNLOAD_TIMEOUT {
            return Err(format!("{engine}'s download took too long: {last}"));
        }
    };
    writeln!(
        report,
        "  {engine} downloaded through the page in {:.1} s: {last}",
        started.elapsed().as_secs_f64()
    )
    .unwrap();
    Ok(())
}
