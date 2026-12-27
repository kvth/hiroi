//! `hiroi --self-test DIR [PICTURE]`: runs Hiroi without anyone there, with settings and data of
//! its own (DIR/home, [crate::paths::set_root]): imports a dictionary there unless it has one
//! (`$HIROI_SELF_TEST_DICTIONARY`, else the repository's example dictionary), goes through the
//! window's pages ([crate::self_test_window]), checks the pages' policies, opens the overlay full screen on PICTURE
//! (core's OCR page p1) and reads it with OCR, clicks a word and waits for its results, steps to
//! the next word, turns furigana on, runs Yomitan's templates and a field script in their hidden
//! web views, saves a snapshot of each page in DIR, prints how long each step took and how much
//! memory Hiroi and WebKit's processes use, and quits (1 if a step failed). Windows note their
//! steps here ([note]); outside a self-test that does nothing.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use hiroi_core::anki::yomitan_renderer::TemplateCall;
use hiroi_core::screen_text::ScreenBlock;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use webkit6::prelude::*;
use webkit6::{SnapshotOptions, SnapshotRegion};

use crate::hiroi_app::{self, HiroiApp};
use crate::overlay::{self, Overlay, Placement};
use crate::web::Page;
use crate::{anki_templates, desktop, paths, runtime};

/// A step the windows went through
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    MainLoaded,
    MainPainted,
    /// The window's page shows tab N, painted
    TabShown(String),
    /// What the window's page posted for the self-test
    Page(String),
    /// The Dictionaries page's work ended, saying this
    DictionaryWorkDone(String),
    OverlayLoaded,
    /// The overlay's picture and boxes are on screen
    OverlayShown,
    /// The screen was read with OCR, in this long
    Read(Duration),
    /// The results page painted what it was given
    ResultsPainted,
    /// The furigana, brackets and marks over the blocks were drawn anew
    DecorDrawn,
    OverlayClosed,
}

/// When the process started (main's first line)
pub static STARTED: OnceLock<Instant> = OnceLock::new();

/// How long a self-test may take, after its dictionary is imported, before it fails
const TIMEOUT: Duration = Duration::from_secs(240);

thread_local! {
    static PROBE: RefCell<Option<UnboundedSender<Event>>> = const { RefCell::new(None) };
}

static FAILED: AtomicBool = AtomicBool::new(false);

/// Notes a step, for a self-test running
pub fn note(event: Event) {
    log::debug!("{event:?}");
    PROBE.with_borrow(|probe| {
        if let Some(probe) = probe {
            let _ = probe.send(event);
        }
    });
}

/// Whether a self-test ran and failed
pub fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}

pub fn start(hiroi: Rc<HiroiApp>, dir: PathBuf, picture: Option<PathBuf>) {
    let (probe, events) = unbounded_channel();
    PROBE.set(Some(probe));
    let app = hiroi.app.clone();
    let hold = app.hold();
    glib::spawn_future_local(async move {
        let mut report = String::new();
        let imported = import(&mut report).await;
        let timeout_app = app.clone();
        // Downloading the translation models takes a while more
        let timeout = if std::env::var_os("HIROI_SELF_TEST_TRANSLATION").is_some() { TIMEOUT * 4 } else { TIMEOUT };
        let timer = glib::timeout_add_local_once(timeout, move || {
            eprintln!("self-test: timed out after {} s", timeout.as_secs());
            FAILED.store(true, Ordering::Relaxed);
            timeout_app.quit();
        });
        let mut events = Events {
            received: events,
            early: Vec::new(),
        };
        let result = match imported {
            Ok(()) => run(&hiroi, &dir, picture, &mut events, &mut report).await,
            Err(error) => Err(error),
        };
        print!("{report}");
        if let Err(error) = result {
            eprintln!("self-test: failed: {error}");
            FAILED.store(true, Ordering::Relaxed);
        }
        timer.remove();
        drop(hold);
        hiroi.quit();
    });
}

/// The dictionary for the lookups, imported into the self-test's data unless it has one
async fn import(report: &mut String) -> Result<(), String> {
    let db = desktop::dictionaries();
    let had = runtime::run(async move { tokio::task::spawn_blocking(move || db.dictionaries()).await.unwrap_or_default() }).await;
    if !had.is_empty() {
        let titles: Vec<_> = had.iter().map(|it| it.title.clone()).collect();
        writeln!(
            report,
            "dictionaries (kept from before in {}): {}",
            paths::data().display(),
            titles.join(", ")
        )
        .unwrap();
        return Ok(());
    }
    let zip = std::env::var_os("HIROI_SELF_TEST_DICTIONARY")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/example-dictionary.zip")));
    let started = Instant::now();
    let file = zip.clone();
    let done = runtime::run(async move { tokio::task::spawn_blocking(move || desktop::import_dictionary(&file, &mut |_| {})).await })
        .await
        .map_err(|it| it.to_string())??;
    writeln!(report, "{done} ({}) in {:.1} s", zip.display(), started.elapsed().as_secs_f64()).unwrap();
    Ok(())
}

/// The steps noted, in order
pub struct Events {
    received: UnboundedReceiver<Event>,
    /// Noted before they were waited for
    early: Vec<Event>,
}

impl Events {
    /// Waits for an event `matches` takes and gives it, with when it came
    pub async fn wait_for(&mut self, what: &str, matches: impl Fn(&Event) -> bool) -> Result<(Event, Instant), String> {
        if let Some(i) = self.early.iter().position(&matches) {
            return Ok((self.early.remove(i), Instant::now()));
        }
        while let Some(received) = self.received.recv().await {
            if matches(&received) {
                return Ok((received, Instant::now()));
            }
            self.early.push(received);
        }
        Err(format!("{what} never came"))
    }

    pub async fn wait(&mut self, event: Event) -> Result<Instant, String> {
        let what = format!("{event:?}");
        Ok(self.wait_for(&what, |it| *it == event).await?.1)
    }

    /// Forgets the events of `kind` noted so far
    pub fn forget(&mut self, kind: impl Fn(&Event) -> bool) {
        while let Ok(event) = self.received.try_recv() {
            self.early.push(event);
        }
        self.early.retain(|it| !kind(it));
    }
}

pub async fn eval(page: &Page, script: &str) -> Result<String, String> {
    page.eval(script).await.map_err(|it| it.to_string())
}

async fn run(hiroi: &Rc<HiroiApp>, dir: &Path, picture: Option<PathBuf>, events: &mut Events, report: &mut String) -> Result<(), String> {
    let started = Instant::now();
    let since = |at: Instant| at.duration_since(started).as_secs_f64() * 1000.0;
    std::fs::create_dir_all(dir).map_err(|it| format!("can't make {}: {it}", dir.display()))?;

    if let Some(before) = before_main() {
        writeln!(report, "exec → main (from /proc, ±10 ms) {:6.0} ms", ms(before)).unwrap();
    }
    // The models load while the window comes up, as when Hiroi starts
    let loading = Instant::now();
    writeln!(report, "(times from here, after the dictionary's import)").unwrap();
    let models = runtime::run(async { tokio::task::spawn_blocking(crate::ocr::load).await.map_err(|it| it.to_string()) });
    let window = hiroi.show_window();
    let main_loaded = events.wait(Event::MainLoaded).await?;
    let main_painted = events.wait(Event::MainPainted).await?;
    writeln!(report, "window's page loaded           {:8.1} ms", since(main_loaded)).unwrap();
    writeln!(report, "window's page painted          {:8.1} ms", since(main_painted)).unwrap();

    // The window's pages: a search, each page light and dark, a dictionary imported and deleted
    // through the page's messages, a setting changed and its file, a settings backup out and in
    let window = crate::self_test_window::run(hiroi, &window, dir, events, report).await?;
    // Translation on this computer, with $HIROI_SELF_TEST_TRANSLATION: models downloaded and deleted
    // through the Settings page's messages, sentences translated
    crate::self_test_translation::run(&window, events, report).await?;

    // The Content-Security-Policy from the scheme's headers
    let eval_blocked = eval(
        &window.page,
        "(() => { try { eval('1'); return 'eval runs'; } catch (e) { return 'eval is blocked'; } })()",
    )
    .await?;
    let inline = eval(
        &window.page,
        "(() => { const s = document.createElement('script'); s.textContent = 'window.inlineRan = true'; \
         document.head.append(s); return window.inlineRan ? 'inline scripts run' : 'inline scripts are blocked'; })()",
    )
    .await?;
    writeln!(report, "CSP (app pages): {eval_blocked}, {inline}").unwrap();
    if eval_blocked != "eval is blocked" || inline != "inline scripts are blocked" {
        return Err(format!("the Content-Security-Policy isn't applied: {eval_blocked}, {inline}"));
    }
    // A development aid: the window's pages only (a debug build's OCR is slow)
    if std::env::var_os("HIROI_SELF_TEST_PAGES_ONLY").is_some() {
        writeln!(report, "the overlay left out ($HIROI_SELF_TEST_PAGES_ONLY)").unwrap();
        return Ok(());
    }

    let ocr = models.await?.map_err(|it| format!("no OCR: {it}"))?;
    writeln!(report, "OCR models loaded              {:8.1} ms", ms(loading.elapsed())).unwrap();
    let library = crate::ocr::onnxruntime_library().map(|it| it.canonicalize().unwrap_or(it));
    writeln!(report, "  run by ONNX Runtime: {}", library.map_or("?".into(), |it| it.display().to_string())).unwrap();
    drop(ocr);

    // The overlay, full screen on the first monitor, as for a screenshot, read with OCR
    let monitors = hiroi_app::monitor_list();
    for monitor in &monitors {
        let geometry = monitor.geometry();
        writeln!(
            report,
            "monitor {}: {}×{} at {},{} scale {}",
            monitor.connector().map(|it| it.to_string()).unwrap_or_default(),
            geometry.width(),
            geometry.height(),
            geometry.x(),
            geometry.y(),
            monitor.scale_factor()
        )
        .unwrap();
    }
    let monitor = monitors.into_iter().next().ok_or("no monitor")?;
    let path = picture.unwrap_or_else(|| PathBuf::from(TEST_PICTURE));
    let (image, bytes, _) = hiroi_app::read_picture(path.clone())
        .await
        .map_err(|it| format!("can't read {}: {it}", path.display()))?;
    let media_type = overlay::media_type(&bytes);
    let opened = Instant::now();
    let shown = hiroi.show_picture(
        std::sync::Arc::new(image),
        (glib::Bytes::from_owned(bytes), media_type),
        Placement::FullScreen(monitor.clone()),
        "Hiroi",
        None,
        None,
    );
    let overlay_loaded = events.wait(Event::OverlayLoaded).await?;
    let overlay_shown = events.wait(Event::OverlayShown).await?;
    writeln!(
        report,
        "overlay's page loaded          {:8.1} ms after it was asked for",
        ms(overlay_loaded - opened)
    )
    .unwrap();
    writeln!(
        report,
        "overlay's picture painted      {:8.1} ms after it was asked for",
        ms(overlay_shown - opened)
    )
    .unwrap();
    let (read, _) = events.wait_for("Read", |it| matches!(it, Event::Read(_))).await?;
    let Event::Read(took) = read else { unreachable!() };
    let blocks = shown.blocks().unwrap_or_default();
    writeln!(
        report,
        "OCR of {} (warm models)         {:8.1} ms, {} blocks:",
        path.file_name().unwrap_or_default().to_string_lossy(),
        ms(took),
        blocks.len()
    )
    .unwrap();
    for block in &blocks {
        writeln!(report, "  {}", block.text).unwrap();
    }
    let geometry = monitor.geometry();
    let window_size = (shown.window().width(), shown.window().height());
    writeln!(
        report,
        "overlay window: {}×{}, full screen: {}, page {}",
        window_size.0,
        window_size.1,
        shown.window().is_fullscreen(),
        eval(&shown.page, "`${innerWidth}×${innerHeight}`").await?
    )
    .unwrap();
    if !shown.window().is_fullscreen() || window_size != (geometry.width(), geometry.height()) {
        return Err("the overlay isn't full screen on its monitor".into());
    }

    // The clicks on p1, with a dictionary that has its words (Jitendex): the example dictionary
    // has only the Help's sentences' (the smoke tests' run, scripts/smoke-test-linux.sh)
    use hiroi_core::dictionary::translator::DictionaryStore;
    if desktop::dictionaries().find_terms(&["喫茶店"]).is_empty() {
        writeln!(report, "the dictionary hasn't 喫茶店 (the example one?): p1's clicks left out").unwrap();
    } else {
        clicks_on_p1(&shown, &blocks, dir, events, report).await?;
    }

    // Yomitan's templates and a field script, in their hidden web views
    let templates = Instant::now();
    let defaults = runtime::run(async {
        anki_templates::Templates
            .call("defaults", serde_json::json!({ "dictionaries": [] }))
            .await
            .map_err(|it| it.to_string())
    })
    .await?;
    let template_length = defaults.get("templates").and_then(|it| it.as_str()).map(str::len).unwrap_or(0);
    writeln!(
        report,
        "Yomitan's templates (anki.js): {template_length} characters of default templates in {:.1} ms",
        ms(templates.elapsed())
    )
    .unwrap();
    if template_length == 0 {
        return Err(format!("Yomitan's templates gave {defaults}"));
    }
    let script = runtime::run(anki_templates::run_field_script("JSON.stringify([1 + 1, typeof fetch])".into()))
        .await
        .map_err(|it| it.to_string())?;
    writeln!(report, "field script in the sandbox: {script}").unwrap();

    // Memory with the window, the overlay and the results open
    let processes = memory::tree(std::process::id());
    let (rss, pss) = processes.iter().fold((0, 0), |(rss, pss), it| (rss + it.rss_kb, pss + it.pss_kb));
    writeln!(
        report,
        "memory: RSS {:.1} MB, PSS {:.1} MB, in {} processes:",
        mb(rss),
        mb(pss),
        processes.len()
    )
    .unwrap();
    for process in &processes {
        writeln!(
            report,
            "  {:>7} {:<24} RSS {:7.1} MB  PSS {:7.1} MB",
            process.pid,
            process.name,
            mb(process.rss_kb),
            mb(process.pss_kb)
        )
        .unwrap();
        if log::log_enabled!(log::Level::Debug) {
            for (mapping, pss) in memory::largest(process.pid, 8) {
                log::debug!("{:>7} PSS {:7.1} MB  {mapping}", process.pid, mb(pss));
            }
        }
    }

    writeln!(report, "snapshots in {}", dir.display()).unwrap();

    // Esc closes the results, then the overlay
    close(&shown, events, report).await?;

    // The overlay over the example sentences, driven as by a mouse and keys
    crate::self_test_overlay::run(hiroi, dir, events, report).await?;
    // The translation models deleted through the Settings page
    crate::self_test_translation::finish(&window, events, report).await
}

/// A click on 喫茶店 in p1's title and its results, the title read again by a drag, → to the next
/// word, furigana over the blocks
async fn clicks_on_p1(shown: &Rc<Overlay>, blocks: &[ScreenBlock], dir: &Path, events: &mut Events, report: &mut String) -> Result<(), String> {
    // A click on 喫 of the title, posted by the page as a click on the canvas posts it
    let (block, index) = find(blocks, "喫茶店").ok_or("OCR didn't read 喫茶店")?;
    let c = block
        .characters
        .as_ref()
        .and_then(|it| it.get(block.text_offset + index).copied().flatten())
        .ok_or("喫 has no box")?;
    let clicked = Instant::now();
    shown.page.run(&format!(
        "hiroi.post({{type: 'click', x: {}, y: {}, scale: 1}})",
        (c.left + c.right) / 2.0,
        (c.top + c.bottom) / 2.0
    ));
    let results = events.wait(Event::ResultsPainted).await?;
    writeln!(report, "click → results painted        {:8.1} ms", ms(results - clicked)).unwrap();
    let headword = eval(
        &shown.results.page,
        "(document.querySelector('.headword, .expression, h1, h2') || document.body).innerText.slice(0, 40)",
    )
    .await?;
    let text = eval(&shown.results.page, "document.body.innerText").await?;
    writeln!(
        report,
        "  results: {} … ({} characters)",
        headword.replace('\n', " "),
        text.chars().count()
    )
    .unwrap();
    if !text.contains("喫茶店") {
        return Err(format!(
            "the results aren't 喫茶店's: {}",
            text.chars().take(200).collect::<String>()
        ));
    }
    writeln!(
        report,
        "  word: {:?}, results view shown: {}",
        shown.word(),
        shown.results.page.view.is_visible()
    )
    .unwrap();
    let results_csp = eval(
        &shown.results.page,
        "(() => { try { eval('1'); return 'eval runs'; } catch (e) { return 'eval is blocked'; } })()",
    )
    .await?;
    eval(
        &shown.results.page,
        "(() => { const i = new Image(); i.onload = () => { window.selfTestImage = 'images from the network load'; }; \
         i.onerror = () => { window.selfTestImage = 'images from the network are blocked'; }; i.src = 'https://example.org/a.png'; return 1; })()",
    )
    .await?;
    let mut network = String::new();
    for _ in 0..100 {
        glib::timeout_future(Duration::from_millis(20)).await;
        network = eval(&shown.results.page, "String(window.selfTestImage || '')").await?;
        if !network.is_empty() {
            break;
        }
    }
    writeln!(report, "CSP (results page): {results_csp}, {network}").unwrap();
    if results_csp != "eval is blocked" {
        return Err("the results page runs eval".into());
    }
    glib::timeout_future(Duration::from_millis(300)).await;
    snapshot(&shown.page, &dir.join("overlay.png")).await?;
    snapshot(&shown.results.page, &dir.join("results.png")).await?;
    match window_snapshot(shown.window(), &dir.join("overlay-window.png")) {
        Ok(()) => writeln!(
            report,
            "the overlay's window as GTK draws it (page and results): overlay-window.png"
        )
        .unwrap(),
        Err(error) => writeln!(report, "no snapshot of the overlay's window: {error}").unwrap(),
    }

    // A drag around the title reads that area again by itself, and looks its one block up
    let title = blocks.iter().find(|it| it.text.contains("駅前の喫茶店")).ok_or("no title")?.bounds;
    let dragged = Instant::now();
    shown.page.run(&format!(
        "hiroi.post({{type: 'area', left: {}, top: {}, right: {}, bottom: {}}})",
        title.left - 20,
        title.top - 20,
        title.right + 20,
        title.bottom + 20
    ));
    events.wait(Event::ResultsPainted).await?;
    let after = shown.blocks().unwrap_or_default();
    writeln!(
        report,
        "drag around the title → read again and looked up in {:.1} ms ({} blocks now)",
        ms(dragged.elapsed()),
        after.len()
    )
    .unwrap();

    // → steps to the next word
    let before = shown.word();
    let stepped = Instant::now();
    shown.key("Right", false);
    events.wait(Event::ResultsPainted).await?;
    writeln!(
        report,
        "→ next word: {before:?} → {:?} in {:.1} ms",
        shown.word(),
        ms(stepped.elapsed())
    )
    .unwrap();

    // Furigana over the blocks (the toolbar's あ, F)
    events.forget(|it| *it == Event::DecorDrawn);
    let decor = Instant::now();
    shown.key("f", false);
    events.wait(Event::DecorDrawn).await?;
    let readings = shown.readings_drawn();
    writeln!(
        report,
        "furigana on: {readings} readings over the blocks in {:.1} ms",
        ms(decor.elapsed())
    )
    .unwrap();
    if readings == 0 {
        return Err("no furigana were drawn".into());
    }
    glib::timeout_future(Duration::from_millis(300)).await;
    snapshot(&shown.page, &dir.join("overlay-furigana.png")).await?;
    shown.key("f", false);
    Ok(())
}

async fn close(shown: &Rc<Overlay>, events: &mut Events, report: &mut String) -> Result<(), String> {
    shown.key("Escape", false);
    if shown.results.page.view.is_visible() {
        return Err("Esc didn't close the results".into());
    }
    shown.key("Escape", false);
    events.wait(Event::OverlayClosed).await?;
    writeln!(report, "Esc closed the results, then the overlay").unwrap();
    Ok(())
}

/// The block with `word` in it and where it starts (a char index)
fn find<'a>(blocks: &'a [ScreenBlock], word: &str) -> Option<(&'a ScreenBlock, usize)> {
    blocks.iter().find_map(|block| {
        let at = block.text.find(word)?;
        Some((block, block.text[..at].chars().count()))
    })
}

/// The test page with the text in it (core's OCR test p1)
const TEST_PICTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/ocr/p1.png");

/// `window` as GTK draws it, its web views and all, rendered by its own renderer
pub fn window_snapshot(window: &gtk::Window, path: &Path) -> Result<(), String> {
    // The window's content (a paintable of a toplevel draws nothing at times; its child does)
    let widget: gtk::Widget = window.child().unwrap_or_else(|| window.clone().upcast());
    let (width, height) = (widget.width(), widget.height());
    let paintable = gtk::WidgetPaintable::new(Some(&widget));
    let snapshot = gtk::Snapshot::new();
    gtk::gdk::prelude::PaintableExt::snapshot(&paintable, &snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().ok_or_else(|| {
        format!(
            "nothing drawn ({width}×{height}, mapped {}, visible {})",
            window.is_mapped(),
            window.is_visible()
        )
    })?;
    let renderer = window.native().and_then(|it| it.renderer()).ok_or("no renderer")?;
    let texture = renderer.render_texture(node, None);
    texture.save_to_png(path).map_err(|it| it.to_string())
}

pub async fn snapshot(page: &Page, path: &Path) -> Result<(), String> {
    let texture = page
        .view
        .snapshot_future(SnapshotRegion::Visible, SnapshotOptions::NONE)
        .await
        .map_err(|it| format!("no snapshot: {it}"))?;
    texture
        .save_to_png(path)
        .map_err(|it| format!("can't save {}: {it}", path.display()))
}

/// How long the process ran before main (loading its libraries), as the kernel counts it in
/// clock ticks (100 a second on Linux's usual builds)
fn before_main() -> Option<Duration> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let start_ticks: f64 = stat[stat.rfind(')')? + 1..].split_whitespace().nth(19)?.parse().ok()?;
    let uptime: f64 = std::fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let age_now = uptime - start_ticks / 100.0;
    let since_main = STARTED.get()?.elapsed().as_secs_f64();
    Some(Duration::from_secs_f64((age_now - since_main).max(0.0)))
}

pub fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn mb(kb: u64) -> f64 {
    kb as f64 / 1024.0
}

/// The memory of a process and those it started (WebKit's web and network processes), from /proc
mod memory {
    use std::collections::HashMap;
    use std::fs;

    pub struct Process {
        pub pid: u32,
        pub name: String,
        pub rss_kb: u64,
        pub pss_kb: u64,
    }

    /// `root` and its descendants
    pub fn tree(root: u32) -> Vec<Process> {
        let mut parents = HashMap::new();
        let mut names = HashMap::new();
        for entry in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|it| it.parse::<u32>().ok()) else {
                continue;
            };
            let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
                continue;
            };
            // pid (name) state ppid …, and a name may hold spaces and parentheses
            let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
                continue;
            };
            let ppid = stat[close + 1..].split_whitespace().nth(1).and_then(|it| it.parse::<u32>().ok());
            names.insert(pid, stat[open + 1..close].to_owned());
            if let Some(ppid) = ppid {
                parents.insert(pid, ppid);
            }
        }
        let mut pids = vec![root];
        let mut i = 0;
        while i < pids.len() {
            let parent = pids[i];
            let mut children: Vec<u32> = parents.iter().filter(|&(_, &p)| p == parent).map(|(&c, _)| c).collect();
            children.sort();
            pids.extend(children);
            i += 1;
        }
        pids.into_iter()
            .map(|pid| Process {
                pid,
                name: names.remove(&pid).unwrap_or_default(),
                rss_kb: field_kb(&format!("/proc/{pid}/status"), "VmRSS:"),
                pss_kb: field_kb(&format!("/proc/{pid}/smaps_rollup"), "Pss:"),
            })
            .collect()
    }

    /// The process's mappings that take most memory (PSS, mappings of a file summed), for finding
    /// where it goes
    pub fn largest(pid: u32, count: usize) -> Vec<(String, u64)> {
        let mut by_name: HashMap<String, u64> = HashMap::new();
        let mut name = String::new();
        for line in fs::read_to_string(format!("/proc/{pid}/smaps")).unwrap_or_default().lines() {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.first().is_some_and(|it| it.contains('-') && !it.ends_with(':')) {
                name = fields
                    .get(5..)
                    .map(|it| it.join(" "))
                    .filter(|it| !it.is_empty())
                    .unwrap_or("[anonymous]".into());
            } else if fields.first() == Some(&"Pss:") {
                *by_name.entry(name.clone()).or_default() += fields.get(1).and_then(|it| it.parse().ok()).unwrap_or(0);
            }
        }
        let mut largest: Vec<_> = by_name.into_iter().collect();
        largest.sort_by_key(|it| std::cmp::Reverse(it.1));
        largest.truncate(count);
        largest
    }

    fn field_kb(path: &str, name: &str) -> u64 {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| {
                text.lines()
                    .find(|it| it.starts_with(name))
                    .and_then(|it| it.split_whitespace().nth(1)?.parse().ok())
            })
            .unwrap_or(0)
    }
}
