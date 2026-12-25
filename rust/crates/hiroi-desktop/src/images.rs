//! Pictures between files (PNG, JPEG… through gdk-pixbuf; WebP through image-webp), what's shown
//! (served to the overlay's page) and core's [Picture] (what OCR reads), as the Kotlin app's
//! Images.kt. gdk-pixbuf's objects aren't `Send`: each is made and dropped on the thread that
//! uses it (callers run these off GTK's thread).

use std::io;

use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::gio;
use hiroi_core::anki::card_creator::Screenshot;
use hiroi_core::ocr::paddle_ocr::Picture;
use hiroi_core::screen_source::Box as PixelBox;

/// The picture in `bytes` (PNG, JPEG, WebP…), as ARGB pixels without alpha (over black, as Java
/// draws a picture with alpha into an RGB one)
pub fn decode(bytes: &[u8]) -> io::Result<Picture> {
    if is_webp(bytes) {
        return decode_webp(bytes);
    }
    let stream = gio::MemoryInputStream::from_bytes(&gtk::glib::Bytes::from(bytes));
    let pixbuf = Pixbuf::from_stream(&stream, None::<&gio::Cancellable>)
        .map_err(|it| io::Error::new(io::ErrorKind::InvalidData, format!("it isn't a picture Hiroi can read ({it})")))?;
    let pixbuf = pixbuf.apply_embedded_orientation().unwrap_or(pixbuf);
    let (width, height) = (pixbuf.width(), pixbuf.height());
    let channels = pixbuf.n_channels() as usize;
    let stride = pixbuf.rowstride() as usize;
    let data = pixbuf.read_pixel_bytes();
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height as usize {
        let row = &data[y * stride..];
        for x in 0..width as usize {
            let p = &row[x * channels..x * channels + channels];
            pixels.push(if channels == 4 {
                over_black(p[0], p[1], p[2], p[3])
            } else {
                rgb(p[0], p[1], p[2])
            });
        }
    }
    Ok(Picture::new(width, height, pixels))
}

pub fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn decode_webp(bytes: &[u8]) -> io::Result<Picture> {
    let invalid = |it: image_webp::DecodingError| io::Error::new(io::ErrorKind::InvalidData, it.to_string());
    let mut decoder = image_webp::WebPDecoder::new(io::Cursor::new(bytes)).map_err(invalid)?;
    let (width, height) = decoder.dimensions();
    let alpha = decoder.has_alpha();
    let mut data = vec![
        0;
        decoder
            .output_buffer_size()
            .ok_or_else(|| io::Error::other("the picture is too big"))?
    ];
    decoder.read_image(&mut data).map_err(invalid)?;
    let pixels = if alpha {
        data.as_chunks::<4>().0.iter().map(|p| over_black(p[0], p[1], p[2], p[3])).collect()
    } else {
        data.as_chunks::<3>().0.iter().map(|p| rgb(p[0], p[1], p[2])).collect()
    };
    let side = |it: u32| i32::try_from(it).map_err(|_| io::Error::other("the picture is too big"));
    Ok(Picture::new(side(width)?, side(height)?, pixels))
}

fn rgb(r: u8, g: u8, b: u8) -> i32 {
    (0xff00_0000_u32 | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)) as i32
}

fn over_black(r: u8, g: u8, b: u8, a: u8) -> i32 {
    let f = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
    rgb(f(r), f(g), f(b))
}

/// The part of `picture` in `area`, kept inside it and at least a pixel (Kotlin's `Images.crop`)
pub fn crop(picture: &Picture, area: PixelBox) -> Picture {
    let left = area.left.clamp(0, picture.width - 1);
    let top = area.top.clamp(0, picture.height - 1);
    let right = area.right.clamp(left + 1, picture.width);
    let bottom = area.bottom.clamp(top + 1, picture.height);
    let mut pixels = Vec::with_capacity(((right - left) * (bottom - top)) as usize);
    for y in top..bottom {
        let row = (y * picture.width) as usize;
        pixels.extend_from_slice(&picture.pixels[row + left as usize..row + right as usize]);
    }
    Picture::new(right - left, bottom - top, pixels)
}

/// `picture` as a BMP file (32-bit, top-down): what the overlay's page shows a screenshot as,
/// which takes no time to write, where a PNG of a 5K screen takes a second
pub fn bmp(picture: &Picture) -> Vec<u8> {
    let size = picture.pixels.len() * 4;
    let mut out = Vec::with_capacity(54 + 68 + size);
    let header = 14 + 108;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((header + size) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(header as u32).to_le_bytes());
    // BITMAPV4HEADER, so the masks say where B, G, R and the (unused) alpha are
    out.extend_from_slice(&108u32.to_le_bytes());
    out.extend_from_slice(&picture.width.to_le_bytes());
    out.extend_from_slice(&(-picture.height).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for mask in [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff, 0] {
        out.extend_from_slice(&mask.to_le_bytes());
    }
    out.extend_from_slice(b"BGRs"); // LCS_sRGB, little-endian
    out.extend_from_slice(&[0; 36 + 12]);
    for pixel in &picture.pixels {
        out.extend_from_slice(&pixel.to_le_bytes());
    }
    out
}

/// `picture` as RGB bytes for gdk-pixbuf
fn pixbuf(picture: &Picture) -> Pixbuf {
    let mut data = Vec::with_capacity(picture.pixels.len() * 3);
    for &p in &picture.pixels {
        data.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    Pixbuf::from_mut_slice(data, Colorspace::Rgb, false, 8, picture.width, picture.height, picture.width * 3)
}

/// `picture` as a PNG, or a JPEG at `quality` (1–100), for a card ([Screenshot]). gdk-pixbuf
/// writes no WebP: a WebP asked for is a JPEG (lossy) or a PNG (lossless), which Anki shows the
/// same, as the Kotlin app does ([screenshot_format]).
pub fn encode(picture: &Picture, format: &str, quality: i32) -> io::Result<Vec<u8>> {
    let pixbuf = pixbuf(picture);
    let written = if format == "jpeg" || format == "webp" {
        let quality = quality.clamp(1, 100).to_string();
        pixbuf.save_to_bufferv("jpeg", &[("quality", quality.as_str())])
    } else {
        pixbuf.save_to_bufferv("png", &[])
    };
    written.map_err(|it| io::Error::other(it.to_string()))
}

/// The format a card's screenshot really is in ([encode]): what Anki's file is named with
pub fn screenshot_format(format: &str) -> &str {
    match format {
        "webp" => "jpeg",
        "webp-lossless" => "png",
        other => other,
    }
}

/// `picture` for a card's {screenshot}, encoded when the card asks for it
pub fn screenshot(picture: std::sync::Arc<Picture>) -> std::sync::Arc<dyn Screenshot> {
    std::sync::Arc::new(move |format: &str, quality: i32| match encode(&picture, format, quality) {
        Ok(bytes) => bytes,
        Err(error) => {
            log::error!("Can't write the screenshot: {error}");
            Vec::new()
        }
    })
}

/// A PNG's, JPEG's, GIF's, WebP's or BMP's width and height, from its header (what the
/// dictionaries' images are, for their size in the results)
pub fn raster_size(bytes: &[u8]) -> Option<(i32, i32)> {
    let u16be = |at: usize| Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as i32);
    let u16le = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as i32);
    let u32be = |at: usize| i32::try_from(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?)).ok();
    let i32le = |at: usize| Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((u32be(16)?, u32be(20)?));
    }
    if bytes.starts_with(b"GIF8") {
        return Some((u16le(6)?, u16le(8)?));
    }
    if bytes.starts_with(b"BM") {
        return Some((i32le(18)?, i32le(22)?.abs()));
    }
    if is_webp(bytes) {
        let decoder = image_webp::WebPDecoder::new(io::Cursor::new(bytes)).ok()?;
        let (w, h) = decoder.dimensions();
        return Some((i32::try_from(w).ok()?, i32::try_from(h).ok()?));
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        // The markers up to a start of frame, which has the size
        let mut at = 2;
        while at + 9 < bytes.len() {
            if bytes[at] != 0xff {
                return None;
            }
            let marker = bytes[at + 1];
            if marker == 0xff {
                at += 1;
                continue;
            }
            let length = u16be(at + 2)? as usize;
            if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                return Some((u16be(at + 7)?, u16be(at + 5)?));
            }
            at += 2 + length;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/ocr/p1.png");

    #[test]
    fn a_png_is_read_and_written() {
        let bytes = std::fs::read(P1).unwrap();
        assert_eq!(raster_size(&bytes), Some((1080, 2010)));
        let picture = decode(&bytes).unwrap();
        assert_eq!((picture.width, picture.height), (1080, 2010));
        let part = crop(&picture, PixelBox::new(-10, 100, 200, 150));
        assert_eq!((part.width, part.height), (200, 50));
        assert_eq!(part.get(0, 0), picture.get(0, 100));
        let png = encode(&part, "png", 0).unwrap();
        assert_eq!(decode(&png).unwrap().pixels, part.pixels);
        let jpeg = encode(&part, "webp", 80).unwrap();
        assert_eq!(raster_size(&jpeg), Some((200, 50)));
        assert_eq!(screenshot_format("webp"), "jpeg");
    }

    #[test]
    fn a_bmp_has_the_pixels() {
        let picture = Picture::new(2, 1, vec![0xffff0000_u32 as i32, 0xff0000ff_u32 as i32]);
        let bmp = bmp(&picture);
        assert_eq!(raster_size(&bmp), Some((2, 1)));
        let back = decode(&bmp).unwrap();
        assert_eq!(back.pixels, picture.pixels);
    }
}
