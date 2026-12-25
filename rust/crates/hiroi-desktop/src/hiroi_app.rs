//! Hiroi on the desktop, as the Kotlin app's HiroiApp: its window ([MainWindow]) when asked for,
//! and the overlays over the screen ([Overlay]). It keeps running after its window is closed,
//! listening for the next `hiroi --capture` ([instance]), until Quit. As it starts it loads the
//! OCR models in the background, asks the desktop for its colour scheme, opens Tatoeba's
//! sentences if they're kept, syncs the marks when due and puts its icon in the tray.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use hiroi_core::ocr::paddle_ocr::Picture;
use hiroi_core::screen_json;
use hiroi_core::screen_source::Box as PixelBox;
use hiroi_core::screen_text::ScreenBlock;

use crate::active_screen::{self, Rect};
use crate::command::Command;
use crate::instance::{self, Listening};
use crate::main_window::{Action, MainWindow};
use crate::overlay::{self, Overlay, Placement};
use crate::{active_app, anki_templates, images, offline_examples, marks, ocr, runtime, screen_grabber, self_test, theme, tray, web};

/// The app's id: its desktop entry's name and the windows' Wayland app id
pub const APP_ID: &str = "io.github.kvth.hiroi";

/// What a Hiroi starts with
pub enum Start {
    Command(Command),
    /// `--import-dictionary ZIP` (main.rs, without GTK)
    Import(PathBuf),
    /// `--self-test DIR [PICTURE]` ([self_test])
    SelfTest {
        dir: PathBuf,
        picture: Option<PathBuf>,
    },
}

pub struct HiroiApp {
    pub app: gtk::Application,
    window: RefCell<Option<Rc<MainWindow>>>,
    overlays: RefCell<Vec<Rc<Overlay>>>,
    listening: RefCell<Option<Listening>>,
    capturing: Cell<bool>,
    /// Keeps GTK running with no window open
    hold: RefCell<Option<gio::ApplicationHoldGuard>>,
}

/// WebKit scales its pages by the text's DPI as GTK has it (gtk-xft-dpi, which the desktop sets
/// through its settings portal or GSettings), else by the monitor's own DPI from its size: a page
/// on a 110 dpi screen 15% bigger than GTK's own text, and in a headless compositor (25 dots an inch,
/// a pixel a millimetre) a quarter as big. Where the desktop says nothing, GTK's 96, as its own text.
fn font_dpi() {
    if let Some(settings) = gtk::Settings::default()
        && settings.gtk_xft_dpi() <= 0
    {
        settings.set_gtk_xft_dpi(96 * 1024);
    }
}

/// Runs Hiroi until it quits
pub fn run(start: Start) -> ExitCode {
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        // One Hiroi at a time is the socket's doing (instance), not D-Bus's
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let start = Cell::new(Some(start));
    app.connect_activate(move |app| {
        let Some(start) = start.take() else { return };
        font_dpi();
        web::register_scheme();
        runtime::runtime();
        theme::preload();
        theme::apply_to_gtk();
        anki_templates::install();
        let hiroi = Rc::new(HiroiApp {
            app: app.clone(),
            window: RefCell::default(),
            overlays: RefCell::default(),
            listening: RefCell::default(),
            capturing: Cell::new(false),
            hold: RefCell::default(),
        });
        match start {
            Start::Command(command) => {
                hiroi.hold.replace(Some(app.hold()));
                hiroi.start_background();
                hiroi.listen();
                hiroi.handle(command);
            }
            Start::SelfTest { dir, picture } => self_test::start(hiroi, dir, picture),
            Start::Import(_) => unreachable!("imported without GTK"),
        }
    });
    // GTK doesn't see the command line, which is Hiroi's (main.rs)
    let code = app.run_with_args::<&str>(&[]);
    if self_test::failed() { ExitCode::FAILURE } else { code.into() }
}

impl HiroiApp {
    /// What runs beside the windows: the models loading, Tatoeba's sentences, the marks' sync, the tray
    fn start_background(self: &Rc<Self>) {
        let (width, height) = monitor_pixels().first().copied().unwrap_or((1920, 1080));
        ocr::preload(width, height);
        // Tatoeba's sentences for the results' examples, downloaded once in the background
        runtime::runtime().spawn_blocking(offline_examples::start);
        marks::sync_when_due();
        let weak = Rc::downgrade(self);
        tray::show(move |action| {
            let Some(hiroi) = weak.upgrade() else { return };
            match action {
                tray::Action::Capture => hiroi.capture(),
                tray::Action::Show => {
                    hiroi.show_window();
                }
                tray::Action::OpenPicture => hiroi.choose_picture(),
                tray::Action::Quit => hiroi.quit(),
            }
        });
    }

    fn listen(self: &Rc<Self>) {
        let hiroi = self.clone();
        match instance::listen(move |command| hiroi.handle(command)) {
            Ok(listening) => {
                self.listening.replace(Some(listening));
            }
            Err(error) => log::error!("Can't listen for other Hirois: {error}"),
        }
    }

    pub fn handle(self: &Rc<Self>, command: Command) {
        log::debug!("{command:?}");
        match command {
            Command::Show => {
                self.show_window();
            }
            Command::Capture => self.capture(),
            Command::Open(files) => files.iter().for_each(|it| self.open(it)),
            Command::Search(text) => self.show_window().search(&text),
            Command::Quit => self.quit(),
        }
    }

    pub fn show_window(self: &Rc<Self>) -> Rc<MainWindow> {
        let existing = self.window.borrow().clone();
        let window = match existing {
            Some(window) => window,
            None => {
                let weak = Rc::downgrade(self);
                let window = MainWindow::new(&self.app, move |action| {
                    if let Some(hiroi) = weak.upgrade() {
                        hiroi.window_asked(action);
                    }
                });
                self.window.replace(Some(window.clone()));
                window
            }
        };
        window.show();
        window
    }

    /// What the window's pages ask for
    fn window_asked(self: &Rc<Self>, action: Action) {
        match action {
            Action::Capture => self.capture(),
            Action::Open(files) => files.iter().for_each(|it| self.open(it)),
            Action::Quit => self.quit(),
            Action::ReopenWindow => {
                self.reopen_window();
            }
        }
    }

    /// A new window in place of the one there was, after the profile in use changed (or the theme)
    pub fn reopen_window(self: &Rc<Self>) -> Rc<MainWindow> {
        if let Some(old) = self.window.take() {
            old.close();
        }
        crate::theme::apply_to_gtk();
        self.show_window()
    }

    pub fn quit(&self) {
        if let Some(window) = self.window.take() {
            window.close();
        }
        for overlay in self.overlays.take() {
            overlay.close();
        }
        if let Some(listening) = self.listening.take() {
            listening.stop();
        }
        self.hold.take();
        self.app.quit();
    }

    /// Takes a screenshot and shows it with its text in an overlay, full screen on the screen KWin
    /// has in front (KDE), else the first. An overlay already open closes first, so it isn't in the
    /// screenshot. (The Kotlin app also goes by where the mouse is, which GTK 4 can't tell on
    /// Wayland unless it's over one of Hiroi's windows.)
    pub fn capture(self: &Rc<Self>) {
        if self.capturing.replace(true) {
            return;
        }
        let was_open = !self.overlays.borrow().is_empty();
        for overlay in self.overlays.take() {
            overlay.close();
        }
        let monitors = monitor_list();
        let screens: Vec<Rect> = monitors.iter().map(|it| rect(it.geometry())).collect();
        // Hiroi's own window in front uses the default profile, whatever the desktop calls it
        let own_window = self.app.windows().iter().any(|it| it.is_active());
        let hiroi = self.clone();
        glib::spawn_future_local(async move {
            if was_open {
                glib::timeout_future(Duration::from_millis(250)).await;
            }
            // The app in front, for its profile, asked while the screenshot is taken
            let in_front = (!own_window).then(|| runtime::runtime().spawn(active_app::current()));
            let others = screens.clone();
            let active = runtime::run(async move { active_screen::on_kde(&others).await }).await;
            let started = Instant::now();
            let method = screen_grabber::method();
            let shot = runtime::run(screen_grabber::grab(method)).await;
            log::info!("Screenshot in {} ms", started.elapsed().as_millis());
            let app = match in_front {
                None => Some(active_app::HIROI.to_owned()),
                Some(asked) => runtime::run(async move { tokio::time::timeout(Duration::from_secs(3), asked).await.ok().and_then(Result::ok).flatten() }).await,
            };
            if let Some(app) = app.as_deref().filter(|it| *it != active_app::HIROI) {
                active_app::recent_add(app);
            }
            hiroi.capturing.set(false);
            let image = match shot {
                Ok(image) => image,
                Err(error) => {
                    log::error!("Screenshot failed: {error}");
                    hiroi.show_window().error(&format!(
                        "Can't take a screenshot: {error}\n\nChoose another way to take it on the Screen page."
                    ));
                    return;
                }
            };
            let index = active.and_then(|a| screens.iter().position(|it| *it == a)).unwrap_or(0);
            let Some(monitor) = monitors.get(index).cloned() else {
                hiroi.show_window().error("There's no screen to show the screenshot on");
                return;
            };
            let picture = match Rect::union(&screens) {
                // The screenshot has the whole desktop in its pixels, which are more than GDK's with display scaling
                Some(desktop) if screens.len() > 1 => {
                    let screen = screens[index];
                    let sx = f64::from(image.width) / desktop.width;
                    let sy = f64::from(image.height) / desktop.height;
                    let part = PixelBox::new(
                        ((screen.x - desktop.x) * sx) as i32,
                        ((screen.y - desktop.y) * sy) as i32,
                        ((screen.max_x() - desktop.x) * sx) as i32,
                        ((screen.max_y() - desktop.y) * sy) as i32,
                    );
                    images::crop(&image, part)
                }
                _ => image,
            };
            hiroi.show_screenshot(Arc::new(picture), monitor, app).await;
        });
    }

    /// A screenshot (its pixels) full screen on `monitor`, read with OCR, with the profile of
    /// `app`, the app whose window was in front
    pub async fn show_screenshot(self: &Rc<Self>, picture: Arc<Picture>, monitor: gdk::Monitor, app: Option<String>) -> Rc<Overlay> {
        let pixels = picture.clone();
        let bmp = runtime::run(async move { tokio::task::spawn_blocking(move || images::bmp(&pixels)).await.unwrap_or_default() }).await;
        self.show_picture(
            picture,
            (glib::Bytes::from_owned(bmp), "image/bmp"),
            Placement::FullScreen(monitor),
            "Hiroi",
            None,
            app,
        )
    }

    /// A picture read with OCR, or a saved screen with what Hiroi read on it, in a window of its own
    pub fn open(self: &Rc<Self>, file: &Path) {
        let file = file.to_owned();
        let hiroi = self.clone();
        glib::spawn_future_local(async move {
            let name = file.file_name().map(|it| it.to_string_lossy().into_owned()).unwrap_or_default();
            match read_picture(file.clone()).await {
                Ok((picture, bytes, blocks)) => {
                    let media_type = overlay::media_type(&bytes);
                    hiroi.show_picture(
                        Arc::new(picture),
                        (glib::Bytes::from_owned(bytes), media_type),
                        Placement::Window,
                        &format!("{name} – Hiroi"),
                        blocks,
                        None,
                    );
                }
                Err(error) => {
                    log::error!("Can't open {}: {error}", file.display());
                    hiroi.show_window().error(&format!("Can't open {name}: {error}"));
                }
            }
        });
    }

    /// A picture chosen in a file dialog, opened ([HiroiApp::open])
    pub fn choose_picture(self: &Rc<Self>) {
        let window = self.show_window();
        let chooser = gtk::FileChooserNative::new(
            Some("Open a picture"),
            Some(window.gtk_window()),
            gtk::FileChooserAction::Open,
            Some("Open"),
            Some("Cancel"),
        );
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Pictures and saved screens"));
        for pattern in ["*.png", "*.jpg", "*.jpeg", "*.webp", "*.gif", "*.bmp"] {
            filter.add_pattern(pattern);
        }
        chooser.add_filter(&filter);
        let hiroi = self.clone();
        chooser.connect_response(move |chooser, response| {
            if response == gtk::ResponseType::Accept
                && let Some(path) = chooser.file().and_then(|it| it.path())
            {
                hiroi.open(&path);
            }
            chooser.destroy();
        });
        chooser.show();
    }

    /// Shows `picture` (displayed as `display`'s bytes) and its blocks (None: read with OCR) in a
    /// new overlay, using the profile of `app`, the app whose window was in front
    #[allow(clippy::too_many_arguments)]
    pub fn show_picture(
        self: &Rc<Self>,
        picture: Arc<Picture>,
        display: (glib::Bytes, &'static str),
        placement: Placement,
        title: &str,
        blocks: Option<Vec<ScreenBlock>>,
        app: Option<String>,
    ) -> Rc<Overlay> {
        let weak = Rc::downgrade(self);
        let again = Rc::downgrade(self);
        let overlay = Overlay::new(
            &self.app,
            picture,
            display,
            placement,
            title,
            blocks,
            app,
            move |closed| {
                if let Some(hiroi) = weak.upgrade() {
                    hiroi.overlays.borrow_mut().retain(|it| !std::ptr::eq(it.as_ref(), closed));
                }
            },
            move |reopen| {
                if let Some(hiroi) = again.upgrade() {
                    hiroi.show_picture(reopen.picture, reopen.display, reopen.placement, &reopen.title, reopen.blocks, reopen.app);
                }
            },
        );
        self.overlays.borrow_mut().push(overlay.clone());
        overlay
    }
}

/// A picture file's pixels, its bytes, and a saved screen's blocks (its blocks.json, those not removed)
pub async fn read_picture(file: PathBuf) -> Result<(Picture, Vec<u8>, Option<Vec<ScreenBlock>>), String> {
    runtime::run(async move {
        tokio::task::spawn_blocking(move || {
            let bytes = std::fs::read(&file).map_err(|it| it.to_string())?;
            let blocks = hiroi_core::saved::hiroi_webp::entries(&file)
                .ok()
                .flatten()
                .and_then(|entries| entries.get("blocks.json").cloned())
                .and_then(|json| serde_json::from_slice::<serde_json::Value>(&json).ok())
                .and_then(|json| screen_json::blocks_from_json(&json).ok())
                .map(|blocks| blocks.into_iter().filter(|it| !it.removed).collect());
            let picture = images::decode(&bytes).map_err(|it| it.to_string())?;
            Ok((picture, bytes, blocks))
        })
        .await
        .map_err(|it| it.to_string())?
    })
    .await
}

fn rect(geometry: gdk::Rectangle) -> Rect {
    Rect::new(
        f64::from(geometry.x()),
        f64::from(geometry.y()),
        f64::from(geometry.width()),
        f64::from(geometry.height()),
    )
}

/// GDK's monitors, in its order
pub fn monitor_list() -> Vec<gdk::Monitor> {
    let Some(display) = gdk::Display::default() else {
        return Vec::new();
    };
    let list = display.monitors();
    (0..list.n_items())
        .filter_map(|i| list.item(i).and_downcast::<gdk::Monitor>())
        .collect()
}

/// Each monitor's size in its own pixels (what a screenshot of it has)
fn monitor_pixels() -> Vec<(i32, i32)> {
    monitor_list()
        .iter()
        .map(|it| {
            let g = it.geometry();
            (g.width() * it.scale_factor(), g.height() * it.scale_factor())
        })
        .collect()
}
