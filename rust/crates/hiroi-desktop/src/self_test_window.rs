//! The self-test's steps through the window's pages ([crate::self_test]): a search for 食べた and
//! its results, each page's snapshot (DIR/page-NAME.png, then dark, DIR/page-NAME-dark.png, the
//! window as GTK draws it, with the web views over the page), a kanji's card from the kanji page,
//! a dictionary imported and deleted through the Dictionaries page's messages (not the file
//! dialog), a setting changed through its form and the JSON file on disk read back, and a settings
//! backup exported and imported through the Settings page's messages.

use std::cell::Cell;
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use hiroi_core::settings::profiles;
use serde_json::Value as Json;
use webkit6::prelude::*;

use crate::hiroi_app::HiroiApp;
use crate::main_window::MainWindow;
use crate::self_test::{Event, Events, eval, ms, window_snapshot};
use crate::{desktop, paths, theme};

/// The window's tabs, as the page names them
const TABS: [&str; 7] = ["search", "kanji", "dictionaries", "anki", "marks", "screen", "settings"];

/// A small dictionary to import through the page
const SMALL_DICTIONARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/example-dictionary.zip");
const SMALL_TITLE: &str = "Hiroi example dictionary";

thread_local! {
    static ASKED: Cell<u64> = const { Cell::new(0) };
}

/// Asks the window's page to ask Rust `question` (a JS object literal), as its scripts do, and
/// gives the answer as JSON (or the error)
pub async fn ask(window: &MainWindow, events: &mut Events, question: &str) -> Result<Json, String> {
    let n = ASKED.replace(ASKED.get() + 1) + 1;
    let tag = format!("ask-{n} ");
    window.page.run(&format!(
        "void hiroi.ask({question}).then((r) => hiroi.post({{type: 'selfTest', text: '{tag}ok ' + JSON.stringify(r === undefined ? null : r)}}), \
         (e) => hiroi.post({{type: 'selfTest', text: '{tag}error ' + e.message}}))"
    ));
    let (event, _) = events
        .wait_for(&format!("the answer to {question}"), |it| matches!(it, Event::Page(text) if text.starts_with(&tag)))
        .await?;
    let Event::Page(text) = event else { unreachable!() };
    let answer = &text[tag.len()..];
    match answer.strip_prefix("ok ") {
        Some(json) => serde_json::from_str(json).map_err(|it| it.to_string()),
        None => Err(answer.trim_start_matches("error ").to_owned()),
    }
}

async fn pause(millis: u64) {
    glib::timeout_future(Duration::from_millis(millis)).await;
}

/// Shows tab `name` and saves the window's picture as `file`
async fn snapshot_tab(window: &Rc<MainWindow>, events: &mut Events, name: &'static str, file: &Path) -> Result<(), String> {
    events.forget(|it| matches!(it, Event::TabShown(_)));
    window.select_tab(name);
    events.wait(Event::TabShown(name.into())).await?;
    if name == "kanji" {
        // Its pages load when it's first shown
        for _ in 0..200 {
            let loading = window
                .kanji()
                .is_none_or(|it| it.grid.view.is_loading() || it.radicals.view.is_loading());
            if !loading {
                break;
            }
            pause(50).await;
        }
    }
    // The page's questions answered, the views placed and painted
    pause(700).await;
    snapshot_window(window, file).await
}

/// The window's picture as `file`; GTK's paintable of the window draws nothing at times, under
/// load: again a moment later
async fn snapshot_window(window: &MainWindow, file: &Path) -> Result<(), String> {
    for _ in 0..20 {
        match window_snapshot(window.gtk_window(), file) {
            Err(error) if error.starts_with("nothing drawn") => pause(300).await,
            done => return done,
        }
    }
    window_snapshot(window.gtk_window(), file)
}

pub async fn run(
    hiroi: &Rc<HiroiApp>,
    window: &Rc<MainWindow>,
    dir: &Path,
    events: &mut Events,
    report: &mut String,
) -> Result<Rc<MainWindow>, String> {
    // The search for 食べた, typed into the search box (as hiroi --search does)
    let asked = Instant::now();
    events.forget(|it| *it == Event::ResultsPainted);
    window.search("食べた");
    events.wait(Event::ResultsPainted).await?;
    writeln!(report, "search 食べた → results painted  {:8.1} ms", ms(asked.elapsed())).unwrap();
    let text = eval(&window.results.page, "document.body.innerText").await?;
    let first = text.lines().map(str::trim).find(|it| !it.is_empty()).unwrap_or_default().to_owned();
    writeln!(
        report,
        "  results: {first} … ({} characters), shown over the page: {}",
        text.chars().count(),
        window.results.page.view.is_visible()
    )
    .unwrap();
    if !text.contains("食べる") {
        return Err(format!("the results of 食べた haven't 食べる: {}", text.chars().take(200).collect::<String>()));
    }
    let field = eval(&window.page, "document.querySelector('#search').value").await?;
    if field != "食べた" {
        return Err(format!("the search box says {field:?}"));
    }

    // Another search, and Back (the page's ←) to 食べた, from Rust's SearchSteps
    events.forget(|it| *it == Event::ResultsPainted);
    window.search("見る");
    events.wait(Event::ResultsPainted).await?;
    window.page.run("document.querySelector('.back').click()");
    events.wait(Event::ResultsPainted).await?;
    pause(100).await;
    let field = eval(&window.page, "document.querySelector('#search').value").await?;
    let text = eval(&window.results.page, "document.body.innerText").await?;
    writeln!(report, "search 見る, then ← : the box says {field}, results of 食べる: {}", text.contains("食べる")).unwrap();
    if field != "食べた" || !text.contains("食べる") {
        return Err(format!("Back didn't go back to 食べた: {field}"));
    }

    // Each page, light
    for name in TABS {
        let file = dir.join(format!("page-{name}.png"));
        snapshot_tab(window, events, name, &file).await?;
    }
    writeln!(report, "the window's pages: page-{{{}}}.png", TABS.join(",")).unwrap();

    // A kanji's card from the kanji page (a tap on 食 as its page posts it)
    window.select_tab("kanji");
    events.wait(Event::TabShown("kanji".into())).await?;
    let kanji = window.kanji().ok_or("no kanji page")?;
    events.forget(|it| *it == Event::ResultsPainted);
    let tapped = Instant::now();
    kanji.grid.run("hiroi({type: 'kanji', kanji: '食'})");
    events.wait(Event::ResultsPainted).await?;
    let card = eval(&kanji.results.page, "document.body.innerText").await?;
    writeln!(
        report,
        "kanji page: 食 tapped → its card in {:.1} ms ({} characters)",
        ms(tapped.elapsed()),
        card.chars().count()
    )
    .unwrap();
    if !card.contains('食') {
        return Err("the kanji card isn't 食's".into());
    }
    pause(500).await;
    snapshot_window(window, &dir.join("page-kanji-card.png")).await?;
    // The Kanken's levels, through the grid's own button, and back to the JLPT's
    for (label, first, file) in [("Kanken", "Kanken 10", Some("page-kanji-kanken.png")), ("JLPT", "N5", None)] {
        kanji.grid.run(&format!("[...document.querySelectorAll('.mode')].find(it => it.textContent === '{label}').click()"));
        let mut shown = String::new();
        for _ in 0..100 {
            pause(50).await;
            // Null while the page loads
            shown = eval(&kanji.grid, "document.querySelector('h2')?.textContent ?? ''").await.unwrap_or_default();
            if shown.starts_with(first) {
                break;
            }
        }
        if !shown.starts_with(first) {
            return Err(format!("the kanji page by {label} starts with {shown:?}"));
        }
        writeln!(report, "kanji page by {label}: {shown} first").unwrap();
        if let Some(file) = file {
            pause(500).await;
            snapshot_window(window, &dir.join(file)).await?;
        }
    }
    // The radicals, through the page's own button
    window.page.run("document.querySelectorAll('.subtabs button')[1].click()");
    for _ in 0..100 {
        if kanji.radicals.view.is_visible() {
            break;
        }
        pause(50).await;
    }
    pause(500).await;
    snapshot_window(window, &dir.join("page-kanji-radicals.png")).await?;
    if !kanji.radicals.view.is_visible() || kanji.grid.view.is_visible() {
        return Err("the Radicals button didn't show the radicals".into());
    }
    window.page.run("document.querySelectorAll('.subtabs button')[0].click()");

    // A dictionary imported and deleted through the Dictionaries page's messages
    window.select_tab("dictionaries");
    events.wait(Event::TabShown("dictionaries".into())).await?;
    let had = desktop::dictionaries().dictionaries().iter().any(|it| it.title == SMALL_TITLE);
    if had {
        writeln!(report, "{SMALL_TITLE} is there already: not imported again").unwrap();
    } else {
        let started = Instant::now();
        ask(window, events, &format!("{{type: 'importFiles', paths: [{}]}}", Json::from(SMALL_DICTIONARY))).await?;
        let (done, _) = events
            .wait_for("the import", |it| matches!(it, Event::DictionaryWorkDone(_)))
            .await?;
        let Event::DictionaryWorkDone(done) = done else { unreachable!() };
        writeln!(report, "Dictionaries page: importFiles → {done:?} in {:.1} ms", ms(started.elapsed())).unwrap();
        if !done.starts_with("Imported") {
            return Err(format!("the import said {done}"));
        }
        let list = ask(window, events, "{type: 'dictionaries'}").await?;
        let titles: Vec<String> = list["list"]
            .as_array()
            .map(|it| it.iter().filter_map(|d| d["title"].as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        writeln!(report, "  the page's list now: {}", titles.join(", ")).unwrap();
        pause(500).await;
        snapshot_window(window, &dir.join("page-dictionaries-imported.png")).await?;
        let id = list["list"]
            .as_array()
            .and_then(|it| it.iter().find(|d| d["title"] == SMALL_TITLE))
            .and_then(|d| d["id"].as_i64())
            .ok_or("the imported dictionary isn't in the page's list")?;
        ask(window, events, &format!("{{type: 'deleteDictionary', id: {id}}}")).await?;
        let (done, _) = events
            .wait_for("the deletion", |it| matches!(it, Event::DictionaryWorkDone(_)))
            .await?;
        let Event::DictionaryWorkDone(done) = done else { unreachable!() };
        writeln!(report, "  deleteDictionary → {done:?}").unwrap();
        if desktop::dictionaries().dictionaries().iter().any(|it| it.title == SMALL_TITLE) {
            return Err("the dictionary wasn't deleted".into());
        }
    }

    // A setting changed through its form, and its file as the Kotlin app writes it
    let file = paths::config().join(format!("{}.json", profiles::file("anki", desktop::active_profile())));
    let before = std::fs::read_to_string(&file).unwrap_or_default();
    let form = ask(window, events, "{type: 'form', section: 'cardFormat'}").await?;
    let current = form["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["key"] == "compactTags"))
        .and_then(|row| row["value"].as_bool())
        .ok_or("no Compact tags in the card format's form")?;
    ask(
        window,
        events,
        &format!("{{type: 'set', section: 'cardFormat', key: 'compactTags', value: {}}}", !current),
    )
    .await?;
    let after = std::fs::read_to_string(&file).map_err(|it| format!("can't read {}: {it}", file.display()))?;
    let json: Json = serde_json::from_str(&after).map_err(|it| it.to_string())?;
    let written = json.get("compact_tags").and_then(Json::as_bool);
    let keys: Vec<&String> = json.as_object().map(|it| it.keys().collect()).unwrap_or_default();
    let sorted = keys.windows(2).all(|it| it[0] <= it[1]);
    writeln!(
        report,
        "setting Compact tags {current} → {}: {} has \"compact_tags\": {written:?}, {} keys sorted: {sorted}, one space indented: {}",
        !current,
        file.display(),
        keys.len(),
        after.starts_with("{\n \"")
    )
    .unwrap();
    if written != Some(!current) || before == after || !sorted {
        return Err(format!("the setting's file isn't as it should be: {after}"));
    }
    ask(
        window,
        events,
        &format!("{{type: 'set', section: 'cardFormat', key: 'compactTags', value: {current}}}"),
    )
    .await?;

    // A settings backup out and back in through the Settings page's messages
    let backup = dir.join("hiroi-settings-self-test.zip");
    let exported = ask(
        window,
        events,
        &format!("{{type: 'exportBackup', path: {}, keys: false}}", Json::from(backup.to_string_lossy().as_ref())),
    )
    .await?;
    let size = std::fs::metadata(&backup).map(|it| it.len()).unwrap_or(0);
    let imported = ask(
        window,
        events,
        &format!("{{type: 'importBackup', path: {}}}", Json::from(backup.to_string_lossy().as_ref())),
    )
    .await?;
    writeln!(report, "settings backup: {exported} ({size} bytes); imported: {imported}").unwrap();
    if !imported.as_str().unwrap_or_default().starts_with("Imported") {
        return Err(format!("the backup wasn't imported: {imported}"));
    }
    let _ = std::fs::remove_file(&backup);

    // Each page dark, in a new window as the theme setting says
    let mode = theme::mode();
    theme::set_mode(theme::Mode::Dark);
    let dark = reopen(hiroi, events).await?;
    events.forget(|it| *it == Event::ResultsPainted);
    dark.search("食べた");
    events.wait(Event::ResultsPainted).await?;
    for name in TABS {
        snapshot_tab(&dark, events, name, &dir.join(format!("page-{name}-dark.png"))).await?;
    }
    writeln!(report, "the window's pages dark: page-{{{}}}-dark.png", TABS.join(",")).unwrap();
    theme::set_mode(mode);
    let window = reopen(hiroi, events).await?;
    Ok(window)
}

/// A new window, as after a change of profile, loaded and painted
async fn reopen(hiroi: &Rc<HiroiApp>, events: &mut Events) -> Result<Rc<MainWindow>, String> {
    events.forget(|it| matches!(it, Event::MainLoaded | Event::MainPainted | Event::TabShown(_)));
    let window = hiroi.reopen_window();
    events.wait(Event::MainLoaded).await?;
    events.wait(Event::MainPainted).await?;
    // The page's first questions answered
    pause(300).await;
    Ok(window)
}
