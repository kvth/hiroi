//! A zip read as it comes, entry by entry, as Java's `ZipInputStream` reads it (Kotlin's
//! `DictionaryDb.importCollection`): no Kotlin file of its own. The zip crate's
//! `read_zipfile_from_stream` can't read entries whose sizes come after their data (a data
//! descriptor), which is how both Kotlin's `ZipOutputStream` and the zip crate's
//! `ZipWriter::new_stream` write collections, as neither can go back to write the sizes. Deflated,
//! such an entry ends where its deflate stream does; stored, it can't be read this way (as in Java).

use std::io::{self, BufRead, Read};

use flate2::{Crc, Decompress, FlushDecompress, Status};

const LOCAL_HEADER: u32 = 0x0403_4b50;
const CENTRAL_HEADER: u32 = 0x0201_4b50;
const END_OF_CENTRAL: u32 = 0x0605_4b50;
const DESCRIPTOR: u32 = 0x0807_4b50;
const ZIP64_EXTRA: u16 = 0x0001;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap_or_default())
}

/// The entry being read: how its data ends, and what it should come to
struct Current {
    /// Deflated (its decoder), else stored with this many bytes left
    inflate: Option<Decompress>,
    left: u64,
    /// Its sizes and CRC follow its data
    descriptor: bool,
    /// Its sizes are zip64's (8 bytes each) in its descriptor too
    zip64: bool,
    crc: u32,
    size: u64,
    read: Crc,
    /// How much of its data was read
    produced: u64,
    done: bool,
}

/// The zip in `input`, its entries one after another ([ZipStream::next_entry])
pub struct ZipStream<R: BufRead> {
    input: R,
    current: Option<Current>,
}

impl<R: BufRead> ZipStream<R> {
    pub fn new(input: R) -> Self {
        ZipStream { input, current: None }
    }

    /// The next entry's name, None after the last; what's left of the one before is read past.
    /// Its data is then read from this ZipStream ([Read]).
    pub fn next_entry(&mut self) -> io::Result<Option<String>> {
        if self.current.is_some() {
            io::copy(self, &mut io::sink())?;
            self.finish()?;
        }
        let mut signature = [0u8; 4];
        if let Err(e) = self.input.read_exact(&mut signature) {
            // A zip cut off before its central directory: its entries were all read
            return if e.kind() == io::ErrorKind::UnexpectedEof {
                Ok(None)
            } else {
                Err(e)
            };
        }
        match u32::from_le_bytes(signature) {
            LOCAL_HEADER => {}
            CENTRAL_HEADER | END_OF_CENTRAL => return Ok(None),
            _ => return Err(invalid("Not a zip entry")),
        }
        let mut header = [0u8; 26];
        self.input.read_exact(&mut header)?;
        let flags = u16_at(&header, 2);
        let method = u16_at(&header, 4);
        let crc = u32_at(&header, 10);
        let mut compressed = u64::from(u32_at(&header, 14));
        let mut size = u64::from(u32_at(&header, 18));
        let mut name = vec![0u8; usize::from(u16_at(&header, 22))];
        self.input.read_exact(&mut name)?;
        let mut extra = vec![0u8; usize::from(u16_at(&header, 24))];
        self.input.read_exact(&mut extra)?;
        let mut zip64 = false;
        let mut at = 0;
        while at + 4 <= extra.len() {
            let (id, length) = (u16_at(&extra, at), usize::from(u16_at(&extra, at + 2)));
            let data = extra.get(at + 4..at + 4 + length).unwrap_or_default();
            if id == ZIP64_EXTRA {
                zip64 = true;
                // Only those the header has as 0xFFFFFFFF, in this order
                let mut field = 0;
                if size == 0xFFFF_FFFF && data.len() >= field + 8 {
                    size = u64_at(data, field);
                    field += 8;
                }
                if compressed == 0xFFFF_FFFF && data.len() >= field + 8 {
                    compressed = u64_at(data, field);
                }
            }
            at += 4 + length;
        }
        let descriptor = flags & 0x08 != 0;
        let inflate = match method {
            DEFLATED => Some(Decompress::new(false)),
            STORED if descriptor => return Err(invalid("A stored zip entry with its size after it")),
            STORED => None,
            _ => return Err(invalid("A zip entry neither stored nor deflated")),
        };
        self.current = Some(Current {
            inflate,
            left: compressed,
            descriptor,
            zip64,
            crc,
            size,
            read: Crc::new(),
            produced: 0,
            done: false,
        });
        // Its name as UTF-8 (flag 11), else as Java reads one without it, also as UTF-8
        Ok(Some(String::from_utf8_lossy(&name).into_owned()))
    }

    /// After the entry's data: its descriptor read, and its CRC and size checked
    fn finish(&mut self) -> io::Result<()> {
        let Some(current) = self.current.take() else { return Ok(()) };
        let (mut crc, mut size) = (current.crc, current.size);
        if current.descriptor {
            let compressed = current.inflate.as_ref().map_or(0, Decompress::total_in);
            let wide = current.zip64 || compressed >= 0xFFFF_FFFF || current.produced >= 0xFFFF_FFFF;
            let mut first = [0u8; 4];
            self.input.read_exact(&mut first)?;
            // Its signature is optional
            let crc_bytes = if u32::from_le_bytes(first) == DESCRIPTOR {
                let mut b = [0u8; 4];
                self.input.read_exact(&mut b)?;
                b
            } else {
                first
            };
            crc = u32::from_le_bytes(crc_bytes);
            let mut sizes = vec![0u8; if wide { 16 } else { 8 }];
            self.input.read_exact(&mut sizes)?;
            size = if wide { u64_at(&sizes, 8) } else { u64::from(u32_at(&sizes, 4)) };
        }
        if crc != current.read.sum() || size != current.produced {
            return Err(invalid("A zip entry's data doesn't match its CRC or size"));
        }
        Ok(())
    }
}

impl<R: BufRead> Read for ZipStream<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(current) = self.current.as_mut() else { return Ok(0) };
        if current.done || buf.is_empty() {
            return Ok(0);
        }
        let n = match current.inflate.as_mut() {
            None => {
                let input = self.input.fill_buf()?;
                let n = input.len().min(buf.len()).min(usize::try_from(current.left).unwrap_or(usize::MAX));
                if n == 0 && current.left > 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                buf[..n].copy_from_slice(&input[..n]);
                self.input.consume(n);
                current.left -= n as u64;
                current.done = current.left == 0;
                n
            }
            Some(inflate) => loop {
                let input = self.input.fill_buf()?;
                if input.is_empty() {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                let (before_in, before_out) = (inflate.total_in(), inflate.total_out());
                let status = inflate.decompress(input, buf, FlushDecompress::None).map_err(io::Error::other)?;
                let consumed = (inflate.total_in() - before_in) as usize;
                let produced = (inflate.total_out() - before_out) as usize;
                self.input.consume(consumed);
                if status == Status::StreamEnd {
                    current.done = true;
                    break produced;
                }
                if produced > 0 {
                    break produced;
                }
                if consumed == 0 {
                    return Err(invalid("A zip entry's deflated data doesn't go on"));
                }
            },
        };
        current.read.update(&buf[..n]);
        current.produced += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
#[path = "zip_stream_tests.rs"]
mod tests;
