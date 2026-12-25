//! The self-test's overlay driven as a mouse and keys would, as the Kotlin app's
//! OverlaySnapshotTest: over a picture of the Help's example sentences (drawn here), with the
//! profile of the app in front (Okular's, with a translation service of the test's own, a local
//! HTTP server), a lookup, the arrows on into the next block, Join, the word under the mouse in
//! short, Share's menu, every block translated over it, one block right clicked, zoomed in and
//! stepped. A snapshot of each step in DIR (overlay-steps-N-NAME.png).

use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gtk::cairo;
use gtk::glib;
use hiroi_core::ocr::paddle_ocr::Picture;
use hiroi_core::screen_text::ScreenBlock;
use hiroi_core::settings::key_value_store::StringSet;
use hiroi_core::settings::profiles::Profiles;
use hiroi_core::translation::translation_service::TranslationService;
use hiroi_core::translation::translation_settings::TranslationSettings;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::hiroi_app::HiroiApp;
use crate::overlay::{Overlay, Placement};
use crate::self_test::{Event, Events, eval, snapshot};
use crate::{desktop, images, runtime};

const APP: &str = "org.kde.okular";

pub async fn run(hiroi: &Rc<HiroiApp>, dir: &Path, events: &mut Events, report: &mut String) -> Result<(), String> {
    let started = Instant::now();
    let port = runtime::run(translation_server()).await?;
    // A profile for the app in front, which the overlay uses, with its own translation service
    let store = desktop::profiles_store();
    let profiles = Profiles::new(&*store);
    let okular = match profiles.list().into_iter().find(|it| it.name == "Okular") {
        Some(it) => it,
        None => profiles.add("Okular"),
    };
    profiles.set_apps(okular.id, &StringSet::from_iter([APP.to_owned()]));
    TranslationSettings::new(&*desktop::preferences_of("translation", okular.id)).set_services(&[TranslationService {
        type_: "custom".into(),
        url: format!("http://127.0.0.1:{port}/?q={{text}}&to={{target}}"),
        key: String::new(),
    }]);
    let default = profiles.default();

    let picture = Arc::new(example_sentences()?);
    let bmp = images::bmp(&picture);
    events.forget(|it| matches!(it, Event::Read(_) | Event::OverlayShown | Event::OverlayLoaded));
    let overlay = hiroi.show_picture(
        picture,
        (glib::Bytes::from_owned(bmp), "image/bmp"),
        Placement::Window,
        "Hiroi test",
        None,
        Some(APP.to_owned()),
    );
    events.wait(Event::OverlayShown).await?;
    events.wait_for("Read", |it| matches!(it, Event::Read(_))).await?;
    glib::timeout_future(Duration::from_millis(1500)).await;
    let blocks = overlay.blocks().unwrap_or_default();
    writeln!(report, "overlay over the example sentences ({APP}'s profile):").unwrap();
    writeln!(report, "  blocks: {:?}", blocks.iter().map(|it| it.text.as_str()).collect::<Vec<_>>()).unwrap();
    if overlay.profile() != okular.id || desktop::active_profile() != okular.id {
        return Err(format!("the overlay's profile is {} (in use {}), not Okular's {}", overlay.profile(), desktop::active_profile(), okular.id));
    }
    step(&overlay, dir, "1-read").await?;

    // 友達 clicked
    let first = block_with(&overlay, "友達")?;
    click(&overlay, &first, index_of(&first, "友達"));
    until("友達's results", 20, || overlay.shown_word().is_some()).await?;
    writeln!(report, "  clicked: {:?}", overlay.shown_word()).unwrap();
    if overlay.shown_word().as_deref() != Some("友達") {
        return Err(format!("the click found {:?}, not 友達", overlay.shown_word()));
    }
    glib::timeout_future(Duration::from_millis(1500)).await;
    step(&overlay, dir, "2-lookup").await?;

    // → through the words, on past the block's end, until 届かなかった (Jitendex splits finer
    // than the Kotlin test's example dictionary, so it takes more steps than its 12)
    let mut words = Vec::new();
    let stepping = Instant::now();
    for _ in 0..24 {
        let before = overlay.shown_count();
        overlay.key("Right", false);
        until("the next word", 20, || overlay.shown_count() > before).await?;
        words.push(overlay.shown_word().unwrap_or_else(|| format!("({})", overlay.shown_text().unwrap_or_default())));
        if words.last().is_some_and(|it| it == "届かなかった") {
            break;
        }
    }
    writeln!(
        report,
        "  →: {words:?} in {:.0} ms; now in {:?}",
        stepping.elapsed().as_secs_f64() * 1000.0,
        overlay.shown_text()
    )
    .unwrap();
    // On through the blocks: the second line, the bubble apart
    for word in ["新しい", "早速", "届かなかった"] {
        if !words.iter().any(|it| it == word) {
            return Err(format!("→ didn't step to {word}: {words:?}"));
        }
    }
    if words.iter().any(|it| it == "、" || it == "。") {
        return Err(format!("→ stopped at punctuation: {words:?}"));
    }
    let before = overlay.shown_count();
    overlay.key("Left", false);
    until("the word before", 20, || overlay.shown_count() > before).await?;
    writeln!(report, "  ←: {:?} in {:?}", overlay.shown_word(), overlay.shown_text()).unwrap();
    step(&overlay, dir, "3-stepped").await?;

    // Join: the second line, then J and the bubble apart
    let second = block_with(&overlay, "早速")?;
    let third = block_with(&overlay, "通知")?;
    click(&overlay, &second, 2);
    until("早速's results", 20, || overlay.shown_text().as_deref() == Some(second.text.as_str())).await?;
    overlay.key("j", false);
    if !overlay.joining() {
        return Err("J didn't start joining".into());
    }
    step(&overlay, dir, "4-joining").await?;
    click(&overlay, &third, 1);
    let joined = format!("{}{}", second.text, third.text);
    until("the blocks joined", 20, || overlay.shown_text().as_deref() == Some(joined.as_str())).await?;
    writeln!(report, "  joined: {:?}", overlay.shown_text()).unwrap();
    overlay.key("Escape", false);
    glib::timeout_future(Duration::from_millis(1000)).await;
    step(&overlay, dir, "5-joined").await?;

    // The word under the mouse
    let last = block_with(&overlay, "野菜")?;
    let at = index_of(&last, "食べ");
    let c = character(&last, at)?;
    overlay.page.run(&format!("hiroi.post({{type: 'hover', x: {}, y: {}}})", (c.0 + c.2) / 2.0, (c.1 + c.3) / 2.0));
    until("the word in short", 20, || overlay.brief_shown().is_some()).await?;
    writeln!(report, "  word in short: {:?}", overlay.brief_shown()).unwrap();
    if !overlay.brief_shown().unwrap_or_default().contains("食べる") {
        return Err(format!("the word in short isn't 食べる's: {:?}", overlay.brief_shown()));
    }
    step(&overlay, dir, "6-brief").await?;

    // Share's menu
    overlay.page.run("hiroi.post({type: 'hoverOut'})");
    overlay.page.run("document.getElementById('share').click()");
    until("Share's menu", 10, || !overlay.share_sections().is_empty()).await?;
    let sections = overlay.share_sections();
    writeln!(
        report,
        "  Share: {:?}",
        sections.iter().map(|it| format!("{} → {}", it.label, it.items.join(", "))).collect::<Vec<_>>()
    )
    .unwrap();
    if !sections.iter().any(|it| it.label.starts_with("Word: ") && it.items.iter().any(|i| i == "DeepL")) {
        return Err("Share's menu has no word to send to DeepL".into());
    }
    step(&overlay, dir, "6b-share").await?;
    overlay.key("Escape", false);

    // Every block translated over it
    let translating = Instant::now();
    overlay.key_with("t", false, true);
    until("the joined block's translation", 20, || overlay.shown_translation().is_some()).await?;
    glib::timeout_future(Duration::from_millis(3000)).await;
    writeln!(
        report,
        "  Shift+T: the joined block's translation {:?} ({:.0} ms)",
        overlay.shown_translation(),
        translating.elapsed().as_secs_f64() * 1000.0
    )
    .unwrap();
    step(&overlay, dir, "7-translated").await?;
    overlay.key_with("t", false, true);

    // A right click: just that block
    let (rx, ry, _, _) = character(&last, 2)?;
    overlay.page.run(&format!("hiroi.post({{type: 'rightClick', x: {}, y: {}}})", rx + 1.0, ry + 1.0));
    glib::timeout_future(Duration::from_millis(1500)).await;
    step(&overlay, dir, "8-one-translated").await?;

    // 文A right clicked: every block by LFM2, one after another (where it's here: the self-test's
    // translation step downloaded it, $HIROI_SELF_TEST_TRANSLATION)
    if crate::offline_translation::lfm2_usable() {
        let started = Instant::now();
        overlay
            .page
            .run("document.getElementById('translate-all').dispatchEvent(new MouseEvent('contextmenu', {bubbles: true, cancelable: true}))");
        until("LFM2's translations", 120, || {
            let (made, waiting) = overlay.lfm2_translations();
            waiting == 0 && !made.is_empty()
        })
        .await?;
        let (made, _) = overlay.lfm2_translations();
        writeln!(
            report,
            "  文A right clicked: {} blocks by LFM2 in {:.0} ms, e.g. {:?}",
            made.len(),
            started.elapsed().as_secs_f64() * 1000.0,
            made.first()
        )
        .unwrap();
        step(&overlay, dir, "8b-lfm2").await?;
        overlay.key_with("t", false, true);
    }

    // Zoomed in on the column, then → follows the words
    let column = block_with(&overlay, "勉強")?;
    let (l, t, r, b) = character(&column, 0)?;
    for _ in 0..6 {
        eval(
            &overlay.page,
            &format!("(() => {{ const [x, y] = overlay.viewOf({}, {}); overlay.zoomAt(1.25, x, y); return overlay.zoom(); }})()", (l + r) / 2.0, (t + b) / 2.0),
        )
        .await?;
    }
    until("the zoom told", 5, || overlay.zoomed_in() > 2.0).await?;
    writeln!(report, "  zoom: {:.2}", overlay.zoomed_in()).unwrap();
    step(&overlay, dir, "9-zoomed").await?;
    click(&overlay, &column, 0);
    until("毎日's results", 20, || overlay.shown_text().as_deref() == Some(column.text.as_str())).await?;
    for _ in 0..4 {
        let before = overlay.shown_count();
        overlay.key("Right", false);
        until("the next word", 20, || overlay.shown_count() > before).await?;
    }
    writeln!(report, "  zoomed, stepped to {:?}", overlay.shown_word()).unwrap();
    step(&overlay, dir, "10-zoomed-stepped").await?;

    overlay.close();
    if desktop::active_profile() != default {
        return Err(format!("the profile in use is {} after the overlay, not {default}", desktop::active_profile()));
    }
    writeln!(
        report,
        "  closed: the profile in use is the default one again; all in {:.1} s",
        started.elapsed().as_secs_f64()
    )
    .unwrap();
    Ok(())
}

async fn step(overlay: &Overlay, dir: &Path, name: &str) -> Result<(), String> {
    glib::timeout_future(Duration::from_millis(300)).await;
    snapshot(&overlay.page, &dir.join(format!("overlay-steps-{name}.png"))).await
}

/// Waits up to `seconds` for `test`
async fn until(what: &str, seconds: u64, test: impl Fn() -> bool) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < until {
        if test() {
            return Ok(());
        }
        glib::timeout_future(Duration::from_millis(100)).await;
    }
    Err(format!("waited for {what}"))
}

fn block_with(overlay: &Overlay, text: &str) -> Result<ScreenBlock, String> {
    overlay
        .blocks()
        .unwrap_or_default()
        .into_iter()
        .find(|it| it.text.contains(text))
        .ok_or_else(|| format!("no block has {text}"))
}

/// Where `word` starts in `block`'s text (a char index)
fn index_of(block: &ScreenBlock, word: &str) -> usize {
    block.text.find(word).map_or(0, |at| block.text[..at].chars().count())
}

/// `block`'s character `i`'s box: left, top, right, bottom
fn character(block: &ScreenBlock, i: usize) -> Result<(f32, f32, f32, f32), String> {
    let c = block
        .characters
        .as_ref()
        .and_then(|it| it.get(block.text_offset + i).copied().flatten())
        .ok_or_else(|| format!("{}'s character {i} has no box", block.text))?;
    Ok((c.left, c.top, c.right, c.bottom))
}

/// A click on `block`'s character `i`, as the canvas posts it
fn click(overlay: &Overlay, block: &ScreenBlock, i: usize) {
    if let Ok((l, t, r, b)) = character(block, i) {
        overlay.page.run(&format!("hiroi.post({{type: 'click', x: {}, y: {}, scale: 1}})", (l + r) / 2.0, (t + b) / 2.0));
    }
}

/// The example sentences: two lines, the second's sentence cut over two bubbles apart, a column
/// on the right, a line at the bottom (as the Kotlin test's picture)
fn example_sentences() -> Result<Picture, String> {
    let (width, height) = (1600, 1000);
    let mut surface = cairo::ImageSurface::create(cairo::Format::Rgb24, width, height).map_err(|it| it.to_string())?;
    {
        let cr = cairo::Context::new(&surface).map_err(|it| it.to_string())?;
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().map_err(|it| it.to_string())?;
        cr.select_font_face("Noto Sans CJK JP", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size(40.0);
        let text = |s: &str, x: f64, y: f64| {
            cr.move_to(x, y);
            let _ = cr.show_text(s);
        };
        cr.set_source_rgb(30.0 / 255.0, 30.0 / 255.0, 30.0 / 255.0);
        text("昨日、友達に新しいアプリを教えてもらいました。", 80.0, 120.0);
        text("早速使ってみたけど、設定を変えなかったので、", 80.0, 330.0);
        text("通知が届かなかった。", 700.0, 520.0);
        for (i, c) in "毎日、日本語を勉強しています。".chars().enumerate() {
            text(&c.to_string(), 1450.0, 120.0 + i as f64 * 50.0);
        }
        cr.set_source_rgb(20.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0);
        text("子供の頃は野菜を食べさせられた。", 80.0, 900.0);
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().map_err(|it| it.to_string())?;
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for row in 0..height as usize {
        for column in 0..width as usize {
            let at = row * stride + column * 4;
            // Cairo's RGB24: a native-endian 0xXXRRGGBB per pixel
            let value = u32::from_ne_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
            pixels.push((0xff00_0000 | (value & 0x00ff_ffff)) as i32);
        }
    }
    Ok(Picture::new(width, height, pixels))
}

/// A translation service of the test's own: "translates" the example sentences it knows, and
/// anything else as [itself], after 300 ms; its port
async fn translation_server() -> Result<u16, String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|it| it.to_string())?;
    let port = listener.local_addr().map_err(|it| it.to_string())?.port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                while !request.windows(4).any(|it| it == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&buffer[..n]),
                    }
                }
                let request = String::from_utf8_lossy(&request);
                let query = request.split_whitespace().nth(1).unwrap_or_default();
                let text = query.split_once("q=").map(|it| it.1).unwrap_or_default();
                let text = decode(text.split('&').next().unwrap_or_default());
                let english = [
                    ("昨日", "Yesterday a friend told me about a new app."),
                    ("早速", "I tried it right away, but since I didn't change the settings, the notifications didn't arrive."),
                    ("毎日", "I study Japanese every day."),
                    ("子供", "As a child I was made to eat vegetables."),
                ]
                .iter()
                .find(|(start, _)| text.starts_with(start))
                .map_or_else(|| format!("[{text}]"), |it| it.1.to_owned());
                tokio::time::sleep(Duration::from_millis(300)).await;
                let body = serde_json::json!({ "translatedText": english }).to_string();
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
            });
        }
    });
    Ok(port)
}

/// A URL's %-encoded (and +) text
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|it| u8::from_str_radix(it, 16).ok()) {
                    Some(b) => out.push(b),
                    None => out.extend_from_slice(&bytes[i..i + 3]),
                }
                i += 3;
                continue;
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
