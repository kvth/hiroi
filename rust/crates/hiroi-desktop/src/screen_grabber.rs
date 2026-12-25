//! Takes a screenshot of the whole desktop, in its pixels (the Kotlin app's ScreenGrabber.kt).
//! Wayland lets an app see the screen only through the desktop's own tools: KWin's (KDE, through
//! [crate::kwin_screenshot]) or Spectacle, grim on wlroots desktops (Sway, Hyprland), GNOME's
//! screenshot tool, or the screenshot portal (which may ask each time). On X11 the Kotlin app reads
//! the screen with Java's Robot; GTK 4 can't, so this takes one with the first of `maim`, `scrot`
//! and ImageMagick's `import` there is.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hiroi_core::ocr::paddle_ocr::Picture;
use hiroi_core::settings::key_value_store::KeyValueStore;

use crate::paths::{HostCommand, on_path};
use crate::{desktop, images, kwin_screenshot, paths, portal};

/// How a screenshot is taken; [Method::Auto] picks one for the desktop it runs on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Auto,
    Kwin,
    Spectacle,
    Grim,
    Gnome,
    Portal,
    PortalInteractive,
    X11,
}

impl Method {
    pub const ALL: [Method; 8] = [
        Method::Auto,
        Method::Kwin,
        Method::Spectacle,
        Method::Grim,
        Method::Gnome,
        Method::Portal,
        Method::PortalInteractive,
        Method::X11,
    ];

    /// The Kotlin enum's name, as the setting has it
    pub fn name(self) -> &'static str {
        match self {
            Method::Auto => "AUTO",
            Method::Kwin => "KWIN",
            Method::Spectacle => "SPECTACLE",
            Method::Grim => "GRIM",
            Method::Gnome => "GNOME",
            Method::Portal => "PORTAL",
            Method::PortalInteractive => "PORTAL_INTERACTIVE",
            Method::X11 => "X11",
        }
    }

    /// What the Screen page offers (the next part of the port)
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Method::Auto => "Automatic",
            Method::Kwin => "KWin (KDE, fast; needs Hiroi installed)",
            Method::Spectacle => "Spectacle (KDE)",
            Method::Grim => "grim (Sway, Hyprland…)",
            Method::Gnome => "GNOME Screenshot",
            Method::Portal => "Screenshot portal",
            Method::PortalInteractive => "Screenshot portal, asking each time",
            Method::X11 => "X11",
        }
    }
}

const KEY: &str = "screenshot_method";

pub fn method() -> Method {
    let name = desktop::desktop().get_string(KEY, None);
    Method::ALL
        .into_iter()
        .find(|it| Some(it.name()) == name.as_deref())
        .unwrap_or(Method::Auto)
}

/// The Screen page's choice (the next part of the port)
#[allow(dead_code)]
pub fn set_method(method: Method) {
    desktop::desktop().edit().put_string(KEY, Some(method.name())).apply();
}

/// What [Method::Auto] takes here
pub fn automatic() -> Method {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let desktop = var("XDG_CURRENT_DESKTOP").to_uppercase();
    let wayland = var("XDG_SESSION_TYPE") == "wayland" || std::env::var_os("WAYLAND_DISPLAY").is_some();
    if !wayland && std::env::var_os("DISPLAY").is_some() {
        Method::X11
    } else if desktop.contains("KDE") {
        Method::Kwin
    } else if desktop.contains("GNOME") {
        Method::Portal
    } else if on_path("grim") {
        Method::Grim
    } else if on_path("spectacle") {
        Method::Spectacle
    } else {
        Method::Portal
    }
}

/// Once KWin said no, Spectacle's are taken from then on: KWin will keep saying no
static KWIN_REFUSED: AtomicBool = AtomicBool::new(false);

const SPECTACLE: &[&str] = &["spectacle", "-b", "-n", "-f", "-o"];

/// The desktop as it is now, by `method`; what went wrong, to show
pub async fn grab(method: Method) -> Result<Picture, String> {
    let method = if method == Method::Auto { automatic() } else { method };
    let picture = match method {
        Method::Kwin => kwin().await,
        Method::Spectacle => command(SPECTACLE).await,
        Method::Grim => command(&["grim"]).await,
        Method::Gnome => command(&["gnome-screenshot", "-f"]).await,
        Method::Portal => decode(portal::screenshot(false).await).await,
        Method::PortalInteractive => decode(portal::screenshot(true).await).await,
        Method::X11 => x11().await,
        Method::Auto => unreachable!("automatic() picks one"),
    };
    picture.map_err(|it| it.to_string())
}

/// KWin's own screenshot, if it lets Hiroi take one (it's installed, with its menu entry); else
/// Spectacle's, from then on
async fn kwin() -> io::Result<Picture> {
    if !KWIN_REFUSED.load(Ordering::Relaxed) {
        match kwin_screenshot::capture().await {
            Ok(picture) => return Ok(picture),
            Err(error) => {
                KWIN_REFUSED.store(true, Ordering::Relaxed);
                log::warn!("KWin's screenshot failed, taking Spectacle's from now on: {error}");
            }
        }
    }
    command(SPECTACLE).await
}

async fn x11() -> io::Result<Picture> {
    if on_path("maim") {
        command(&["maim"]).await
    } else if on_path("scrot") {
        command(&["scrot", "-o"]).await
    } else if on_path("import") {
        command(&["import", "-window", "root"]).await
    } else {
        Err(io::Error::other(
            "taking a screenshot on X11 needs maim, scrot or ImageMagick's import",
        ))
    }
}

async fn decode(bytes: io::Result<Vec<u8>>) -> io::Result<Picture> {
    let bytes = bytes?;
    tokio::task::spawn_blocking(move || images::decode(&bytes))
        .await
        .map_err(io::Error::other)?
}

/// Runs `command` with a PNG file to write as its last argument, and reads it
async fn command(command: &[&str]) -> io::Result<Picture> {
    let program = command[0];
    if !on_path(program) {
        return Err(io::Error::other(format!("{program} isn't installed")));
    }
    let folder = paths::cache().join("screenshots");
    tokio::fs::create_dir_all(&folder).await?;
    let file = folder.join(format!("screen-{}-{}.png", std::process::id(), next()));
    let result = async {
        let mut child = tokio::process::Command::new(program)
            .host_environment()
            .args(&command[1..])
            .arg(&file)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let status = tokio::time::timeout(Duration::from_secs(20), child.wait())
            .await
            .map_err(|_| io::Error::other(format!("{program} took too long")))??;
        let bytes = tokio::fs::read(&file).await.unwrap_or_default();
        if bytes.is_empty() {
            return Err(io::Error::other(format!(
                "{program} made no screenshot (exit {})",
                status.code().unwrap_or(-1)
            )));
        }
        decode(Ok(bytes)).await
    }
    .await;
    let _ = tokio::fs::remove_file(&file).await;
    result
}

fn next() -> u64 {
    use std::sync::atomic::AtomicU64;
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn methods_are_named_as_the_kotlin_apps() {
        for method in Method::ALL {
            assert_eq!(Method::ALL.into_iter().find(|it| it.name() == method.name()), Some(method));
        }
        assert_eq!(Method::PortalInteractive.name(), "PORTAL_INTERACTIVE");
    }

    #[test]
    fn a_missing_program_fails_gracefully() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let error = runtime.block_on(command(&["hiroi-no-such-screenshot-tool"])).unwrap_err();
        assert!(error.to_string().contains("isn't installed"), "{error}");
    }
}
