//! Light or dark, as the desktop prefers (the settings portal's color-scheme, which KDE and GNOME
//! set: [crate::portal::prefers_dark]) or as chosen (the desktop settings' `theme`), as the Kotlin
//! app's Theme.kt: the pages' look ([page_theme]), GTK's own widgets and the results' colours.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use hiroi_core::results_html::Colors;
use hiroi_core::settings::key_value_store::KeyValueStore;

use crate::{desktop, portal, runtime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    System,
    Light,
    Dark,
}

/// The Settings page's choice
impl Mode {
    pub const ALL: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Mode::System => "SYSTEM",
            Mode::Light => "LIGHT",
            Mode::Dark => "DARK",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::System => "As the desktop",
            Mode::Light => "Light",
            Mode::Dark => "Dark",
        }
    }
}

const KEY: &str = "theme";

pub fn mode() -> Mode {
    match desktop::desktop().get_string(KEY, None).as_deref() {
        Some("LIGHT") => Mode::Light,
        Some("DARK") => Mode::Dark,
        _ => Mode::System,
    }
}

pub fn set_mode(mode: Mode) {
    desktop::desktop().edit().put_string(KEY, Some(mode.name())).apply();
}

/// Whether the desktop prefers dark: 0 not known yet, 1 light, 2 dark; asked once ([preload]
/// asks it in the background). Not a OnceLock: a tokio worker must never wait on GTK's thread
/// (which may be asking too), or the tasks the answer needs can be stuck behind it.
static DESKTOP_DARK: AtomicU8 = AtomicU8::new(0);

async fn ask() -> bool {
    match tokio::time::timeout(Duration::from_secs(2), portal::prefers_dark()).await {
        Ok(Ok(dark)) => dark,
        Ok(Err(error)) => {
            log::debug!("No colour scheme from the portal: {error}");
            false
        }
        Err(_) => false,
    }
}

/// Asks the desktop now, in the background, so the first window needn't wait
pub fn preload() {
    runtime::runtime().spawn(async {
        let dark = ask().await;
        let _ = DESKTOP_DARK.compare_exchange(0, if dark { 2 } else { 1 }, Ordering::SeqCst, Ordering::SeqCst);
    });
}

fn desktop_prefers_dark() -> bool {
    match DESKTOP_DARK.load(Ordering::SeqCst) {
        0 => {
            // Not on tokio's threads (block_on would panic there): a thread of its own
            let dark = std::thread::spawn(|| runtime::runtime().block_on(ask())).join().unwrap_or(false);
            let _ = DESKTOP_DARK.compare_exchange(0, if dark { 2 } else { 1 }, Ordering::SeqCst, Ordering::SeqCst);
            DESKTOP_DARK.load(Ordering::SeqCst) == 2
        }
        known => known == 2,
    }
}

pub fn dark() -> bool {
    match mode() {
        Mode::Dark => true,
        Mode::Light => false,
        Mode::System => desktop_prefers_dark(),
    }
}

/// What the pages' `theme` query says (hiroi.js puts it on the root element)
pub fn page_theme() -> &'static str {
    if dark() { "dark" } else { "light" }
}

/// GTK's own widgets (the dialogs) light or dark as the pages are
pub fn apply_to_gtk() {
    if let Some(settings) = gtk::Settings::default() {
        gtk::prelude::ObjectExt::set_property(&settings, "gtk-application-prefer-dark-theme", dark());
    }
}

/// The results page's colours, as the app's in a light or dark theme
pub fn result_colors() -> Colors {
    if dark() {
        Colors::with_background("#E6E1E5", "#CAC4D0", "#A8C7FA", "#1F1F23")
    } else {
        Colors::with_background("#1C1B1F", "#5F5B66", "#3A5F9E", "#FFFFFF")
    }
}
