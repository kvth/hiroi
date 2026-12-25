//! KWin's own screenshots (org.kde.KWin.ScreenShot2), as Spectacle takes them (the Kotlin app's
//! KWinScreenshot.kt): KWin writes the desktop's pixels into a pipe, in a tenth of the time
//! Spectacle takes to start. KWin lets only the programs whose menu entry says so
//! (X-KDE-DBUS-Restricted-Interfaces, which the installer writes for Hiroi's launcher) take one;
//! others get an error, and [crate::screen_grabber] takes Spectacle's then.

use std::collections::HashMap;
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::time::Duration;

use hiroi_core::ocr::paddle_ocr::Picture;
use zbus::zvariant::{Fd, OwnedValue, Value};

/// The desktop as it is now, in its pixels
pub async fn capture() -> io::Result<Picture> {
    let bus = zbus::Connection::session().await.map_err(io::Error::other)?;
    let (reader, writer) = io::pipe()?;
    // KWin writes after it answers: read all of it on a thread of its own, until it closes its end
    let reading = tokio::task::spawn_blocking(move || {
        let mut bytes = Vec::with_capacity(1 << 24);
        let mut reader = reader;
        reader.read_to_end(&mut bytes).map(|_| bytes)
    });
    let options: HashMap<&str, Value> = HashMap::from([("include-cursor", Value::from(false)), ("native-resolution", Value::from(true))]);
    let reply = bus
        .call_method(
            Some("org.kde.KWin"),
            "/org/kde/KWin/ScreenShot2",
            Some("org.kde.KWin.ScreenShot2"),
            "CaptureWorkspace",
            &(options, Fd::from(writer.as_fd())),
        )
        .await;
    // Its copy is KWin's now; ours goes, so the pipe ends when KWin's does
    drop(writer);
    let reply = reply.map_err(io::Error::other)?;
    let info: HashMap<String, OwnedValue> = reply.body().deserialize().map_err(io::Error::other)?;
    let bytes = tokio::time::timeout(Duration::from_secs(10), reading)
        .await
        .map_err(|_| io::Error::other("KWin's screenshot didn't come"))?
        .map_err(io::Error::other)??;
    let int = |key: &str| -> io::Result<usize> {
        let value = info
            .get(key)
            .ok_or_else(|| io::Error::other(format!("KWin's screenshot has no {key}")))?;
        match &**value {
            Value::U32(it) => Ok(*it as usize),
            Value::I32(it) => usize::try_from(*it).map_err(io::Error::other),
            Value::U64(it) => Ok(*it as usize),
            Value::I64(it) => usize::try_from(*it).map_err(io::Error::other),
            other => Err(io::Error::other(format!("KWin's screenshot's {key} is {other:?}"))),
        }
    };
    image(&bytes, int("width")?, int("height")?, int("stride")?, int("format")? as u32)
}

/// The pixels as QImage lays them out, in its `format`
pub fn image(data: &[u8], width: usize, height: usize, stride: usize, format: u32) -> io::Result<Picture> {
    if data.len() < stride * height || stride < width * 4 || width == 0 || height == 0 {
        return Err(io::Error::other(format!(
            "KWin's screenshot is {} bytes, not {}",
            data.len(),
            stride * height
        )));
    }
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        let row = &data[y * stride..y * stride + width * 4];
        for p in row.as_chunks::<4>().0 {
            let (r, g, b) = match format {
                // Format_RGB32, ARGB32, ARGB32_Premultiplied: 0xAARRGGBB in the machine's order (little-endian: B G R A)
                4..=6 => (p[2], p[1], p[0]),
                // Format_RGBX8888, RGBA8888, RGBA8888_Premultiplied: R G B A bytes
                16..=18 => (p[0], p[1], p[2]),
                _ => {
                    return Err(io::Error::other(format!(
                        "KWin's screenshot is in QImage format {format}, which Hiroi doesn't read"
                    )));
                }
            };
            pixels.push((0xff00_0000_u32 | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)) as i32);
        }
    }
    let side = |it: usize| i32::try_from(it).map_err(io::Error::other);
    Ok(Picture::new(side(width)?, side(height)?, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two pixels, red and blue, in a row padded to 12 bytes, as QImage lays them out
    fn row(a: [u8; 4], b: [u8; 4]) -> Vec<u8> {
        [a.as_slice(), b.as_slice(), &[0; 4]].concat()
    }

    #[test]
    fn argb32_is_read_in_the_machines_order() {
        // Format_ARGB32 on a little-endian machine: B G R A
        let image = image(&row([0, 0, 0xff, 0xff], [0xff, 0, 0, 0xff]), 2, 1, 12, 5).unwrap();
        assert_eq!(image.get(0, 0) & 0xffffff, 0xff0000);
        assert_eq!(image.get(1, 0) & 0xffffff, 0x0000ff);
    }

    #[test]
    fn rgba8888_is_read_byte_by_byte() {
        let image = image(&row([0xff, 0, 0, 0xff], [0, 0, 0xff, 0xff]), 2, 1, 12, 17).unwrap();
        assert_eq!(image.get(0, 0) & 0xffffff, 0xff0000);
        assert_eq!(image.get(1, 0) & 0xffffff, 0x0000ff);
    }

    #[test]
    fn short_data_and_other_formats_fail() {
        assert!(image(&[0; 8], 2, 1, 12, 5).is_err());
        assert!(image(&row([0; 4], [0; 4]), 2, 1, 12, 13).is_err());
    }
}
