//! The pages' files, built into the binary and served at `hiroi://app/…` ([crate::web])

macro_rules! assets {
    ($($name:literal),* $(,)?) => {
        /// Each file's name and its bytes
        const ASSETS: &[(&str, &[u8])] = &[
            $(($name, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $name)))),*,
            // Yomitan's note building and fallback sounds, shared with the phone's app
            ("yomitan-anki.js", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../app/src/main/assets/yomitan/anki.js"))),
        ];
    };
}

assets![
    "hiroi.js",
    "hiroi.css",
    "main.html",
    "main.js",
    "main.css",
    "ui.js",
    "search.js",
    "kanji.js",
    "dictionaries.js",
    "anki-page.js",
    "marks.js",
    "screen.js",
    "settings.js",
    "vendor/htm-preact.js",
    "overlay.html",
    "overlay.js",
    "overlay.css",
    "anki.html",
    "anki-bridge.js",
    "sandbox.html",
];

/// Yomitan's sound for no audio ("click" or "bloop"), the app's MP3s
pub fn fallback_sound(name: &str) -> Option<&'static [u8]> {
    match name {
        "click" => Some(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../app/src/main/assets/audio/fallback-click.mp3"
        ))),
        "bloop" => Some(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../app/src/main/assets/audio/fallback-bloop.mp3"
        ))),
        _ => None,
    }
}

/// The file at `path` (`overlay.html`) and its media type
pub fn get(path: &str) -> Option<(&'static [u8], &'static str)> {
    let bytes = ASSETS.iter().find(|(name, _)| *name == path)?.1;
    Some((bytes, media_type(path)))
}

pub fn media_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, it)| it) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pages_are_there() {
        let (html, kind) = super::get("overlay.html").unwrap();
        assert!(html.starts_with(b"<!doctype html>"));
        assert_eq!(kind, "text/html; charset=utf-8");
        assert!(super::get("nothing.html").is_none());
    }
}
