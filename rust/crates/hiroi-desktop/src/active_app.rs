//! The app whose window is in front, as the phone has the app the overlay is over, for the
//! profile the overlay uses (core's `Profiles::for_app`): its desktop file's name where the
//! desktop says it (org.kde.okular, firefox), else its window class, in lower case. KDE: a KWin
//! script that tells it over D-Bus; Sway: swaymsg; Hyprland: hyprctl; X11: xprop. None where it
//! can't tell (GNOME on Wayland lets no app see other windows). The Kotlin app's ActiveApp.kt.

use std::sync::Mutex;
use std::time::Duration;

use hiroi_core::settings::recent_apps::{self, RecentApps};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::paths::HostCommand;
use crate::{desktop, paths};

/// What Hiroi's own windows are, which use the default profile
pub const HIROI: &str = "hiroi";

/// The apps Hiroi was opened over lately (all profiles share them)
pub fn recent_add(app: &str) {
    RecentApps::new(&*desktop::store(recent_apps::PREFS)).add(app);
}

/// The app in front, or None where it can't tell
pub async fn current() -> Option<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland");
    let found = if desktop.contains("KDE") && wayland {
        kwin().await
    } else if std::env::var_os("SWAYSOCK").is_some() {
        sway().await
    } else if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        hyprland().await
    } else if !wayland && std::env::var_os("DISPLAY").is_some() {
        x11().await
    } else {
        Ok(None)
    };
    match found {
        Ok(app) => app.map(|it| clean(&it)).filter(|it| !it.is_empty()),
        Err(error) => {
            log::info!("Can't tell which app is in front: {error}");
            None
        }
    }
}

/// An app's name as kept: lower case, without a desktop file's .desktop
pub fn clean(app: &str) -> String {
    let app = app.trim();
    app.strip_suffix(".desktop").unwrap_or(app).to_lowercase()
}

/// Apps to pick from for a profile: `listed` ones first, then those Hiroi was opened over lately
pub fn choices(listed: &[String]) -> Vec<String> {
    let mut sorted = listed.to_vec();
    sorted.sort();
    let recent = RecentApps::new(&*desktop::store(recent_apps::PREFS)).list();
    let mut out: Vec<String> = Vec::new();
    for app in sorted.into_iter().chain(recent) {
        if app != HIROI && !out.contains(&app) {
            out.push(app);
        }
    }
    out
}

// ---- KDE ---------------------------------------------------------------------------------------

/// Where a KWin script's answer goes, the window's desktop file or else its class
struct Receiver {
    answer: Mutex<Option<oneshot::Sender<String>>>,
}

#[zbus::interface(name = "io.github.kvth.hiroi.ActiveWindow")]
impl Receiver {
    fn active(&self, desktop_file: String, resource_class: String) {
        let found = if desktop_file.trim().is_empty() { resource_class } else { desktop_file };
        if let Some(answer) = self.answer.lock().unwrap_or_else(|it| it.into_inner()).take() {
            let _ = answer.send(found);
        }
    }
}

/// KWin's active window, as kdotool asks for it: a script loaded into KWin calls back to
/// [Receiver] on this connection with the window's desktop file and class. Plasma 6's
/// workspace.activeWindow, Plasma 5's activeClient.
async fn kwin() -> Result<Option<String>, String> {
    let bus = zbus::Connection::session().await.map_err(|it| it.to_string())?;
    let (sender, answer) = oneshot::channel();
    bus.object_server()
        .at("/ActiveWindow", Receiver { answer: Mutex::new(Some(sender)) })
        .await
        .map_err(|it| it.to_string())?;
    let unique = bus.unique_name().map(|it| it.to_string()).unwrap_or_default();
    let script = std::env::temp_dir().join(format!("hiroi-active-window-{}.js", std::process::id()));
    std::fs::write(
        &script,
        format!(
            "var w = workspace.activeWindow || workspace.activeClient;\n\
             callDBus(\"{unique}\", \"/ActiveWindow\", \"io.github.kvth.hiroi.ActiveWindow\", \"active\",\n    \
             w && w.desktopFileName ? String(w.desktopFileName) : \"\", w && w.resourceClass ? String(w.resourceClass) : \"\");\n"
        ),
    )
    .map_err(|it| it.to_string())?;
    let name = format!("hiroi-active-window-{}", std::process::id());
    let _ = scripting(&bus, "unloadScript", &(name.as_str(),)).await;
    let found = async {
        let loaded = scripting(&bus, "loadScript", &(script.to_string_lossy().as_ref(), name.as_str())).await?;
        let id: i32 = loaded.body().deserialize().map_err(|it| it.to_string())?;
        // Plasma 6's path for it, else Plasma 5's
        let run = |path: String| {
            let bus = bus.clone();
            async move { bus.call_method(Some("org.kde.KWin"), path.as_str(), Some("org.kde.kwin.Script"), "run", &()).await }
        };
        if run(format!("/Scripting/Script{id}")).await.is_err() {
            run(format!("/{id}")).await.map_err(|it| it.to_string())?;
        }
        tokio::time::timeout(Duration::from_secs(2), answer)
            .await
            .map_err(|_| "KWin's script didn't answer".to_string())?
            .map_err(|it| it.to_string())
    }
    .await;
    let _ = scripting(&bus, "unloadScript", &(name.as_str(),)).await;
    let _ = std::fs::remove_file(&script);
    found.map(Some)
}

/// A method of KWin's scripting
async fn scripting<B>(bus: &zbus::Connection, method: &str, body: &B) -> Result<zbus::Message, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    bus.call_method(Some("org.kde.KWin"), "/Scripting", Some("org.kde.kwin.Scripting"), method, body)
        .await
        .map_err(|it| it.to_string())
}

// ---- Sway, Hyprland, X11 -----------------------------------------------------------------------

async fn sway() -> Result<Option<String>, String> {
    let Some(tree) = run(&["swaymsg", "-t", "get_tree", "-r"]).await else { return Ok(None) };
    let tree: Value = serde_json::from_str(&tree).map_err(|it| it.to_string())?;
    Ok(focused_in_sway(&tree))
}

/// The focused window in Sway's tree: its app_id (Wayland's), else its X11 class
pub fn focused_in_sway(node: &Value) -> Option<String> {
    let focused = node.get("focused").and_then(Value::as_bool).unwrap_or(false);
    if focused && (node.get("app_id").is_some() || node.get("window_properties").is_some()) {
        let app_id = node.get("app_id").and_then(Value::as_str).filter(|it| !it.trim().is_empty() && *it != "null");
        let class = || node.pointer("/window_properties/class").and_then(Value::as_str).filter(|it| !it.trim().is_empty());
        return app_id.or_else(class).map(str::to_owned);
    }
    for key in ["nodes", "floating_nodes"] {
        let Some(children) = node.get(key).and_then(Value::as_array) else { continue };
        if let Some(found) = children.iter().find_map(focused_in_sway) {
            return Some(found);
        }
    }
    None
}

async fn hyprland() -> Result<Option<String>, String> {
    Ok(run(&["hyprctl", "activewindow", "-j"]).await.and_then(|it| class_in_hyprland(&it)))
}

pub fn class_in_hyprland(json: &str) -> Option<String> {
    let o: Value = serde_json::from_str(json).ok()?;
    let string = |key: &str| o.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let initial = string("initialClass");
    let class = if initial.trim().is_empty() { string("class") } else { initial };
    (!class.trim().is_empty()).then_some(class)
}

async fn x11() -> Result<Option<String>, String> {
    let Some(root) = run(&["xprop", "-root", "_NET_ACTIVE_WINDOW"]).await else { return Ok(None) };
    let Some(id) = window_id(&root).filter(|it| it != "0x0") else { return Ok(None) };
    Ok(run(&["xprop", "-id", &id, "WM_CLASS"]).await.and_then(|it| class_in_xprop(&it)))
}

/// The window in xprop's "_NET_ACTIVE_WINDOW(WINDOW): window id # 0x4a00003"
fn window_id(line: &str) -> Option<String> {
    let after = &line[line.find("window id # ")? + "window id # ".len()..];
    let hex = after.strip_prefix("0x")?;
    let digits: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
    (!digits.is_empty()).then(|| format!("0x{digits}"))
}

/// WM_CLASS's class (its second string: Firefox in "Navigator", "firefox"… is its first)
pub fn class_in_xprop(line: &str) -> Option<String> {
    // The strings between quotes: every other piece between them
    let names: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
    let names = &names[..names.len() - usize::from(line.matches('"').count() % 2 == 1 && !names.is_empty())];
    names.get(1).or(names.first()).filter(|it| !it.trim().is_empty()).map(|it| it.to_string())
}

/// A command's output, if it's there and ends well within 3 seconds
async fn run(command: &[&str]) -> Option<String> {
    if !paths::on_path(command[0]) {
        return None;
    }
    let output = tokio::process::Command::new(command[0])
        .host_environment()
        .args(&command[1..])
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(Duration::from_secs(3), output).await.ok()?.ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focused_window_in_sways_tree() {
        let tree: Value = serde_json::from_str(
            r#"{"type":"root","nodes":[{"type":"output","nodes":[{"type":"workspace","nodes":[
                {"type":"con","app_id":"foot","focused":false},
                {"type":"con","app_id":null,"window_properties":{"class":"Anki"},"focused":false},
                {"type":"con","app_id":"org.mozilla.firefox","focused":true}
            ],"floating_nodes":[]}]}]}"#,
        )
        .unwrap();
        assert_eq!(Some("org.mozilla.firefox".to_string()), focused_in_sway(&tree));
        let x11: Value = serde_json::from_str(r#"{"nodes":[{"app_id":null,"window_properties":{"class":"Anki"},"focused":true}]}"#).unwrap();
        assert_eq!(Some("Anki".to_string()), focused_in_sway(&x11));
        let none: Value = serde_json::from_str(r#"{"nodes":[{"type":"workspace","focused":true,"nodes":[]}]}"#).unwrap();
        assert_eq!(None, focused_in_sway(&none));
    }

    #[test]
    fn hyprlands_and_x11s_class() {
        assert_eq!(Some("firefox".to_string()), class_in_hyprland(r#"{"class":"firefox","initialClass":"firefox","title":"x"}"#));
        assert_eq!(None, class_in_hyprland("{}"));
        assert_eq!(Some("firefox".to_string()), class_in_xprop(r#"WM_CLASS(STRING) = "Navigator", "firefox""#));
        assert_eq!(Some("xterm".to_string()), class_in_xprop(r#"WM_CLASS(STRING) = "xterm""#));
        assert_eq!(None, class_in_xprop("WM_CLASS:  not found."));
        assert_eq!(Some("0x4a00003".to_string()), window_id("_NET_ACTIVE_WINDOW(WINDOW): window id # 0x4a00003"));
    }

    #[test]
    fn names_are_kept_in_lower_case_without_dot_desktop() {
        assert_eq!("org.kde.okular", clean("org.kde.okular.desktop"));
        assert_eq!("anki", clean(" Anki "));
    }
}
