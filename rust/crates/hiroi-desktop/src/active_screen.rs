//! Which screen the overlay goes on, with several (the Kotlin app's ActiveScreen.kt): on KDE the
//! one KWin has in front (its active output, where the mouse or the window in use is), which
//! Wayland doesn't tell an app otherwise.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use crate::paths::HostCommand;

/// A rectangle on the desktop, in its coordinates (Kotlin's Rectangle2D)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect { x, y, width, height }
    }

    pub fn max_x(&self) -> f64 {
        self.x + self.width
    }

    pub fn max_y(&self) -> f64 {
        self.y + self.height
    }

    /// As JavaFX's Rectangle2D.contains: the right and bottom edges are outside
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.max_x() && y >= self.y && y < self.max_y()
    }

    pub fn union(all: &[Rect]) -> Option<Rect> {
        let first = *all.first()?;
        Some(all.iter().skip(1).fold(first, |a, b| {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            Rect::new(x, y, a.max_x().max(b.max_x()) - x, a.max_y().max(b.max_y()) - y)
        }))
    }
}

/// The outputs as `kscreen-doctor -j` has them: name to where they are on the desktop, in its coordinates
pub fn outputs(json: &str) -> BTreeMap<String, Rect> {
    let mut outputs = BTreeMap::new();
    let Ok(json) = serde_json::from_str::<Value>(json) else {
        return outputs;
    };
    for o in json.get("outputs").and_then(Value::as_array).into_iter().flatten() {
        if o.get("enabled").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let number = |v: Option<&Value>| v.and_then(Value::as_f64);
        let (Some(name), Some(x), Some(y), Some(w), Some(h)) = (
            o.get("name").and_then(Value::as_str),
            number(o.pointer("/pos/x")),
            number(o.pointer("/pos/y")),
            number(o.pointer("/size/width")),
            number(o.pointer("/size/height")),
        ) else {
            continue;
        };
        let scale = number(o.get("scale")).filter(|it| *it > 0.0).unwrap_or(1.0);
        outputs.insert(name.to_owned(), Rect::new(x, y, w / scale, h / scale));
    }
    outputs
}

/// Which of `screens` (GDK's monitors) is KWin's active output: the one with the output's middle
/// in it, each set of screens taken relative to all of them, as GDK's coordinates may be scaled
/// from KWin's. None if it's not KDE or it can't tell.
pub async fn on_kde(screens: &[Rect]) -> Option<Rect> {
    if screens.len() < 2 || !crate::paths::on_path("kscreen-doctor") {
        return None;
    }
    let bus = zbus::Connection::session().await.ok()?;
    let reply = bus
        .call_method(Some("org.kde.KWin"), "/KWin", Some("org.kde.KWin"), "activeOutputName", &())
        .await
        .ok()?;
    let name: String = reply.body().deserialize().ok()?;
    let doctor = tokio::process::Command::new("kscreen-doctor")
        .host_environment()
        .arg("-j")
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let json = tokio::time::timeout(Duration::from_secs(5), doctor).await.ok()?.ok()?;
    let outputs = outputs(&String::from_utf8_lossy(&json.stdout));
    let all: Vec<Rect> = outputs.values().copied().collect();
    pick(*outputs.get(&name)?, &all, screens)
}

pub fn pick(active: Rect, outputs: &[Rect], screens: &[Rect]) -> Option<Rect> {
    let kde = Rect::union(outputs)?;
    let gdk = Rect::union(screens)?;
    let x = gdk.x + (active.x + active.width / 2.0 - kde.x) / kde.width * gdk.width;
    let y = gdk.y + (active.y + active.height / 2.0 - kde.y) / kde.height * gdk.height;
    screens.iter().copied().find(|it| it.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"outputs": [
        {"name": "DP-1", "enabled": true, "pos": {"x": 0, "y": 0}, "size": {"width": 3840, "height": 2160}, "scale": 2},
        {"name": "HDMI-1", "enabled": true, "pos": {"x": 1920, "y": 0}, "size": {"width": 1920, "height": 1080}, "scale": 1},
        {"name": "eDP-1", "enabled": false, "pos": {"x": 0, "y": 0}, "size": {"width": 1, "height": 1}, "scale": 1}
    ]}"#;

    #[test]
    fn kscreen_doctors_outputs_in_the_desktops_coordinates() {
        let outputs = outputs(JSON);
        assert_eq!(outputs.keys().collect::<Vec<_>>(), ["DP-1", "HDMI-1"]);
        assert_eq!(outputs["DP-1"], Rect::new(0.0, 0.0, 1920.0, 1080.0));
    }

    #[test]
    fn the_active_output_is_the_screen_in_its_place() {
        let outputs = outputs(JSON);
        let all: Vec<Rect> = outputs.values().copied().collect();
        // GDK may see the screens in other, scaled coordinates
        let screens = [Rect::new(0.0, 0.0, 3840.0, 2160.0), Rect::new(3840.0, 0.0, 3840.0, 2160.0)];
        assert_eq!(pick(outputs["HDMI-1"], &all, &screens), Some(screens[1]));
        assert_eq!(pick(outputs["DP-1"], &all, &screens), Some(screens[0]));
    }
}
