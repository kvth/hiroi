//! Port of the Kotlin core's `share/ZipStart.kt`.
//!
//! Hiroi's zips say what they are by their first entry, which is read without reading on.

use std::io::{self, Read, Seek, SeekFrom};

/// A zip entry's header before its name
const HEADER: usize = 30;

/// The name of the first entry of the zip `input` gives, None if it isn't a zip. Only that
/// entry's header is read, and `input` is put back where it was (Kotlin's mark and reset).
pub fn first_entry(input: &mut (impl Read + Seek)) -> io::Result<Option<String>> {
    let start = input.stream_position()?;
    let name = read_name(input);
    input.seek(SeekFrom::Start(start))?;
    name
}

fn read_name(input: &mut impl Read) -> io::Result<Option<String>> {
    let Some(header) = read_up_to(input, HEADER)? else {
        return Ok(None);
    };
    // A zip entry's header: "PK\u0003\u0004", then its name's length at 26
    if header[0..4] != *b"PK\x03\x04" {
        return Ok(None);
    }
    let length = usize::from(u16::from_le_bytes([header[26], header[27]]));
    Ok(read_up_to(input, length)?.map(|name| String::from_utf8_lossy(&name).into_owned()))
}

/// The next `n` bytes, or None if the stream ends first
fn read_up_to(input: &mut impl Read, n: usize) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = vec![0u8; n];
    match input.read_exact(&mut bytes) {
        Ok(()) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
        Err(e) => Err(e),
    }
}
