//! Port of the Kotlin core's `saved/HiroiWebp.kt`.
//!
//! A saved screen's file: a WebP picture of the screen, which any image viewer shows, with what
//! Hiroi read of it in a chunk of its own ([CHUNK]) after the picture, which viewers skip. The
//! chunk holds a zip of the files ([entries]), so one of them is read without the others.
//!
//! A WebP is a RIFF file: "RIFF", its size, "WEBP", then chunks, each a four-letter name, its
//! size and its bytes (padded to an even length). A chunk of its own needs the extended format,
//! whose first chunk (VP8X) says the picture's size and what else the file has; the simple one
//! Android writes, a single VP8 (lossy) or VP8L (lossless) chunk, gets one.

use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use indexmap::IndexMap;

pub const CHUNK: &str = "HIRO";

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// `image` (a WebP) with `entries` in the [CHUNK], written to `out`
pub fn write(image: &[u8], entries: &IndexMap<String, Vec<u8>>, out: &mut impl Write) -> io::Result<()> {
    let chunks: Vec<Chunk> = chunks(image)?.into_iter().filter(|c| c.name != CHUNK).collect();
    let Some(first) = chunks.first() else {
        return Err(invalid("Not a WebP picture"));
    };
    let mut body: Vec<u8> = Vec::new();
    if first.name != "VP8X" {
        put_chunk(&mut body, "VP8X", &extended_header(image, first)?);
    }
    for c in &chunks {
        put_chunk(&mut body, &c.name, &image[c.start..c.start + c.size]);
    }
    put_chunk(&mut body, CHUNK, &zip(entries)?);
    out.write_all(b"RIFF")?;
    out.write_all(&int32(body.len() as u32 + 4))?;
    out.write_all(b"WEBP")?;
    out.write_all(&body)
}

/// The files in `file`'s [CHUNK]; None if it isn't a WebP or has no such chunk
pub fn entries(file: &Path) -> io::Result<Option<IndexMap<String, Vec<u8>>>> {
    data(file)?.map(|d| unzip(&d)).transpose()
}

/// The bytes of `file`'s [CHUNK]; None if it isn't a WebP or has no such chunk
pub fn data(file: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut f = File::open(file)?;
    let length = f.metadata()?.len();
    let mut header = [0u8; 12];
    if length < 12 || f.read_exact(&mut header).is_err() || !is_webp(&header) {
        return Ok(None);
    }
    let mut chunk = [0u8; 8];
    let mut at = 12u64;
    while at + 8 <= length {
        f.read_exact(&mut chunk)?;
        at += 8;
        let size = u64::from(read_int32(&chunk, 4));
        if &chunk[0..4] == CHUNK.as_bytes() {
            if at + size > length {
                return Ok(None);
            }
            let mut bytes = vec![0u8; size as usize];
            f.read_exact(&mut bytes)?;
            return Ok(Some(bytes));
        }
        at += size + (size & 1);
        f.seek(SeekFrom::Start(at))?;
    }
    Ok(None)
}

/// Whether the file `input` gives is a WebP with a [CHUNK], skipping the other chunks' bytes
pub fn has_data(input: &mut impl Read) -> bool {
    let mut header = [0u8; 12];
    if input.read_exact(&mut header).is_err() || !is_webp(&header) {
        return false;
    }
    let mut chunk = [0u8; 8];
    while input.read_exact(&mut chunk).is_ok() {
        if &chunk[0..4] == CHUNK.as_bytes() {
            return true;
        }
        let size = u64::from(read_int32(&chunk, 4));
        let skip = size + (size & 1);
        if !matches!(io::copy(&mut input.by_ref().take(skip), &mut io::sink()), Ok(n) if n == skip) {
            return false;
        }
    }
    false
}

/// The size of the picture in WebP `image`: width and height
pub fn size(image: &[u8]) -> io::Result<(u32, u32)> {
    let chunks = chunks(image)?;
    let first = chunks.first().ok_or_else(|| invalid("Not a WebP picture"))?;
    let (width, height, _) = picture(image, first)?;
    Ok((width, height))
}

/// Whether `header`, a file's first 12 bytes or more, starts a WebP
pub fn is_webp(header: &[u8]) -> bool {
    header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP"
}

struct Chunk {
    name: String,
    start: usize,
    size: usize,
}

fn chunks(image: &[u8]) -> io::Result<Vec<Chunk>> {
    if !is_webp(image) {
        return Err(invalid("Not a WebP picture"));
    }
    let mut list = Vec::new();
    let mut at = 12usize;
    while at + 8 <= image.len() {
        let size = read_int32(image, at + 4) as usize;
        if size > i32::MAX as usize || at + 8 + size > image.len() {
            return Err(invalid("A broken WebP picture"));
        }
        list.push(Chunk {
            name: String::from_utf8_lossy(&image[at..at + 4]).into_owned(),
            start: at + 8,
            size,
        });
        at += 8 + size + (size & 1);
    }
    Ok(list)
}

/// The extended format's header for a simple WebP whose picture is `chunk`: its size, and whether it has alpha
fn extended_header(image: &[u8], chunk: &Chunk) -> io::Result<[u8; 10]> {
    let (width, height, alpha) = picture(image, chunk)?;
    let mut header = [0u8; 10];
    if alpha {
        header[0] = 0x10;
    }
    put_int24(&mut header, 4, width - 1);
    put_int24(&mut header, 7, height - 1);
    Ok(header)
}

/// The width, height and whether it has alpha of the picture in VP8X, VP8L or VP8 `chunk`
fn picture(image: &[u8], chunk: &Chunk) -> io::Result<(u32, u32, bool)> {
    let at = chunk.start;
    let u8_at = |i: usize| u32::from(image.get(at + i).copied().unwrap_or(0));
    match chunk.name.as_str() {
        "VP8X" => Ok((
            (u8_at(4) | (u8_at(5) << 8) | (u8_at(6) << 16)) + 1,
            (u8_at(7) | (u8_at(8) << 8) | (u8_at(9) << 16)) + 1,
            u8_at(0) & 0x10 != 0,
        )),
        "VP8L" => {
            // 0x2f, then 14 bits of width - 1, 14 of height - 1 and one saying there's alpha
            if chunk.size < 5 || u8_at(0) != 0x2f {
                return Err(invalid("A broken WebP picture"));
            }
            let bits = u8_at(1) | (u8_at(2) << 8) | (u8_at(3) << 16) | (u8_at(4) << 24);
            Ok(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1, (bits >> 28) & 1 == 1))
        }
        "VP8 " => {
            // A key frame: 3 bytes of frame tag, 9d 01 2a, then 14 bits of width and of height
            if chunk.size < 10 || u8_at(3) != 0x9d || u8_at(4) != 0x01 || u8_at(5) != 0x2a {
                return Err(invalid("A broken WebP picture"));
            }
            Ok(((u8_at(6) | (u8_at(7) << 8)) & 0x3fff, (u8_at(8) | (u8_at(9) << 8)) & 0x3fff, false))
        }
        other => Err(invalid(format!("Not a WebP picture ({})", other.trim()))),
    }
}

fn zip(entries: &IndexMap<String, Vec<u8>>) -> io::Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .map_err(io::Error::other)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish().map_err(io::Error::other)?.into_inner())
}

fn unzip(bytes: &[u8]) -> io::Result<IndexMap<String, Vec<u8>>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(io::Error::other)?;
    let mut entries = IndexMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(io::Error::other)?;
        let name = entry.name().map_err(io::Error::other)?.into_owned();
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        entries.insert(name, content);
    }
    Ok(entries)
}

fn put_chunk(out: &mut Vec<u8>, name: &str, bytes: &[u8]) {
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(&int32(bytes.len() as u32));
    out.extend_from_slice(bytes);
    if bytes.len() % 2 == 1 {
        out.push(0);
    }
}

fn int32(value: u32) -> [u8; 4] {
    value.to_le_bytes()
}

fn read_int32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn put_int24(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 3].copy_from_slice(&value.to_le_bytes()[..3]);
}

#[cfg(test)]
#[path = "hiroi_webp_tests.rs"]
mod tests;
