//! xdg-desktop-portal over D-Bus (zbus, on tokio): its Screenshot (the Kotlin app's Portal.kt),
//! where the desktop takes the screenshot, saves it and answers with its file, which is read and
//! deleted (unless `interactive`, the desktop may still ask whether Hiroi may: KDE does); and its
//! Settings' colour scheme, for [crate::theme].

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// A screenshot of the whole desktop, as a picture file's bytes
pub async fn screenshot(interactive: bool) -> io::Result<Vec<u8>> {
    let bus = Connection::session().await.map_err(io::Error::other)?;
    let token = format!("hiroi{}{}", std::process::id(), now_nanos());
    // The request's object, known before the call, so its answer can't come before it's listened for
    let sender = bus
        .unique_name()
        .map(|it| it.trim_start_matches(':').replace('.', "_"))
        .ok_or_else(|| io::Error::other("no name on the bus"))?;
    let request = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .and_then(|it| it.member("Response"))
        .and_then(|it| it.path(request.as_str()))
        .map_err(io::Error::other)?
        .build();
    let mut answers = MessageStream::for_match_rule(rule, &bus, Some(4)).await.map_err(io::Error::other)?;
    let options: HashMap<&str, Value> = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("interactive", Value::from(interactive)),
    ]);
    bus.call_method(
        Some(DESKTOP),
        PATH,
        Some("org.freedesktop.portal.Screenshot"),
        "Screenshot",
        &("", options),
    )
    .await
    .map_err(io::Error::other)?;
    let wait = Duration::from_secs(if interactive { 120 } else { 30 });
    let answer = tokio::time::timeout(wait, answers.next())
        .await
        .map_err(|_| io::Error::other("The screenshot portal didn't answer: is it waiting for you to allow it?"))?
        .ok_or_else(|| io::Error::other("The screenshot portal went away"))?
        .map_err(io::Error::other)?;
    let (response, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize().map_err(io::Error::other)?;
    if response != 0 {
        return Err(io::Error::other("The screenshot was cancelled"));
    }
    let uri = results
        .get("uri")
        .and_then(|it| match &**it {
            Value::Str(s) => Some(s.to_string()),
            _ => None,
        })
        .ok_or_else(|| io::Error::other("The screenshot portal gave no picture"))?;
    let file = file_of(&uri).ok_or_else(|| io::Error::other(format!("The screenshot portal's picture isn't a file: {uri}")))?;
    let bytes = tokio::fs::read(&file).await;
    let _ = tokio::fs::remove_file(&file).await;
    bytes
}

fn now_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|it| it.as_nanos())
        .unwrap_or(0)
}

/// The path of a `file://` URI, its %XX read
pub fn file_of(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?;
    // file://host/path: only this machine's
    let path = if path.starts_with('/') { path } else { &path[path.find('/')?..] };
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(byte) = bytes
                .get(i + 1..i + 3)
                .and_then(|it| std::str::from_utf8(it).ok())
                .and_then(|it| u8::from_str_radix(it, 16).ok())
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

/// Whether the desktop prefers dark (the settings portal's org.freedesktop.appearance
/// color-scheme, which KDE and GNOME set: 1 prefer dark, 2 prefer light, 0 no preference)
pub async fn prefers_dark() -> io::Result<bool> {
    let bus = Connection::session().await.map_err(io::Error::other)?;
    let reply = bus
        .call_method(
            Some(DESKTOP),
            PATH,
            Some("org.freedesktop.portal.Settings"),
            "Read",
            &("org.freedesktop.appearance", "color-scheme"),
        )
        .await
        .map_err(io::Error::other)?;
    let value: OwnedValue = reply.body().deserialize().map_err(io::Error::other)?;
    let mut value: &Value = &value;
    while let Value::Value(inner) = value {
        value = inner;
    }
    Ok(matches!(value, Value::U32(1)) || matches!(value, Value::I32(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_uri_is_its_path() {
        assert_eq!(
            file_of("file:///tmp/Screenshot%20from%20today.png"),
            Some(PathBuf::from("/tmp/Screenshot from today.png"))
        );
        assert_eq!(file_of("file://localhost/tmp/a.png"), Some(PathBuf::from("/tmp/a.png")));
        assert_eq!(file_of("https://example.org/a.png"), None);
    }
}
