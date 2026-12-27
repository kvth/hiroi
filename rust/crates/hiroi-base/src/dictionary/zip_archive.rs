//! Zips read from anywhere in them ([ZipArchive], by their central directory) and written
//! ([ZipWriter]): Yomitan dictionaries, saved screens' data, settings exports and collections. No
//! Kotlin file of its own (Java's `ZipFile` and `ZipOutputStream`). Stored and deflated entries,
//! zip64 for big files and many entries; no encryption, no archives split over several files.
//! [ZipStream](super::zip_stream::ZipStream) reads a zip as it comes, without the central directory.

use std::collections::HashMap;
use std::io::{self, BufRead, Read, Seek, SeekFrom, Take, Write};
use std::sync::Arc;

use flate2::Crc;
use flate2::bufread::DeflateDecoder;
use flate2::write::DeflateEncoder;

const LOCAL_HEADER: u32 = 0x0403_4b50;
const CENTRAL_HEADER: u32 = 0x0201_4b50;
const END_OF_CENTRAL: u32 = 0x0605_4b50;
const ZIP64_END_OF_CENTRAL: u32 = 0x0606_4b50;
const ZIP64_LOCATOR: u32 = 0x0706_4b50;
const DESCRIPTOR: u32 = 0x0807_4b50;
const ZIP64_EXTRA: u16 = 0x0001;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// What a 4-byte size or offset is when the real one is in the zip64 extra field
const WIDE: u32 = 0xFFFF_FFFF;
/// Flags: encrypted, sizes after the data, name in UTF-8
const ENCRYPTED: u16 = 1;
const SIZES_AFTER: u16 = 1 << 3;
const UTF8_NAME: u16 = 1 << 11;
/// 1980-01-01 00:00, MS-DOS's first day: entries have no time of their own, so a zip written twice is the same
const DOS_DATE: u16 = (1 << 5) | 1;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn u16_at(b: &[u8], at: usize) -> io::Result<u16> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| invalid("A zip's header is cut short"))
}

fn u32_at(b: &[u8], at: usize) -> io::Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| invalid("A zip's header is cut short"))
}

fn u64_at(b: &[u8], at: usize) -> io::Result<u64> {
    b.get(at..at + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap_or_default()))
        .ok_or_else(|| invalid("A zip's header is cut short"))
}

/// An entry as the central directory has it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    pub name: String,
    /// Its size, and as stored
    pub size: u64,
    pub compressed_size: u64,
    pub crc: u32,
    method: u16,
    flags: u16,
    /// Where its local header is, from the start of the zip
    offset: u64,
}

impl ZipEntry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

/// A zip's entries, read from its central directory; each entry's data is read where it is
/// ([ZipArchive::by_index], [ZipArchive::by_name]).
pub struct ZipArchive<R> {
    input: R,
    entries: Arc<[ZipEntry]>,
    names: Arc<HashMap<String, usize>>,
    /// Bytes before the zip (a zip appended to something else): its offsets are from its own start
    base: u64,
}

impl<R: BufRead + Seek> ZipArchive<R> {
    /// The zip in `input`; an error if it isn't one (no end of central directory)
    pub fn new(mut input: R) -> io::Result<Self> {
        let length = input.seek(SeekFrom::End(0))?;
        // The end of central directory record: 22 bytes and a comment of at most 65535
        let tail_length = length.min(22 + 0xFFFF);
        input.seek(SeekFrom::Start(length - tail_length))?;
        let mut tail = vec![0u8; tail_length as usize];
        input.read_exact(&mut tail)?;
        let end = (0..tail.len().saturating_sub(21))
            .rev()
            .find(|&at| {
                u32_at(&tail, at).ok() == Some(END_OF_CENTRAL) && at + 22 + usize::from(u16_at(&tail, at + 20).unwrap_or(0)) <= tail.len()
            })
            .ok_or_else(|| invalid("Not a zip file"))?;
        let end_at = length - tail_length + end as u64;
        let mut directory_size = u64::from(u32_at(&tail, end + 12)?);
        let mut directory_at = u64::from(u32_at(&tail, end + 16)?);
        let mut record_at = end_at;
        // Zip64's record, which its locator just before points to
        if end >= 20 && u32_at(&tail, end - 20)? == ZIP64_LOCATOR {
            let at = u64_at(&tail, end - 12)?;
            input.seek(SeekFrom::Start(at))?;
            let mut record = [0u8; 56];
            input.read_exact(&mut record)?;
            if u32_at(&record, 0)? != ZIP64_END_OF_CENTRAL {
                return Err(invalid("A zip64 end of central directory that isn't one"));
            }
            directory_size = u64_at(&record, 40)?;
            directory_at = u64_at(&record, 48)?;
            record_at = at;
        }
        let base = record_at
            .checked_sub(directory_size)
            .and_then(|start| start.checked_sub(directory_at))
            .ok_or_else(|| invalid("A zip's central directory isn't where it says"))?;
        input.seek(SeekFrom::Start(base + directory_at))?;
        let mut directory = vec![0u8; usize::try_from(directory_size).map_err(|_| invalid("A zip's central directory is too big"))?];
        input.read_exact(&mut directory)?;
        let entries = central_directory(&directory)?;
        let mut names = HashMap::with_capacity(entries.len());
        for (i, e) in entries.iter().enumerate() {
            names.entry(e.name.clone()).or_insert(i);
        }
        Ok(ZipArchive {
            input,
            entries: entries.into(),
            names: Arc::new(names),
            base,
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[ZipEntry] {
        &self.entries
    }

    /// The first entry named `name`
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied()
    }

    /// The same zip read from `input` (another handle on its file), its central directory not read again
    pub fn with_input<S: BufRead + Seek>(&self, input: S) -> ZipArchive<S> {
        ZipArchive {
            input,
            entries: self.entries.clone(),
            names: self.names.clone(),
            base: self.base,
        }
    }

    pub fn by_name(&mut self, name: &str) -> io::Result<ZipEntryReader<'_, R>> {
        let i = self
            .index_of(name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("No {name} in the zip")))?;
        self.by_index(i)
    }

    /// Entry `i`'s data; its CRC and size are checked once it's read to its end
    pub fn by_index(&mut self, i: usize) -> io::Result<ZipEntryReader<'_, R>> {
        let entry = self.entries.get(i).ok_or_else(|| invalid("No such zip entry"))?.clone();
        if entry.flags & ENCRYPTED != 0 {
            return Err(invalid(format!("{} is encrypted", entry.name)));
        }
        self.input.seek(SeekFrom::Start(self.base + entry.offset))?;
        let mut header = [0u8; 30];
        self.input.read_exact(&mut header)?;
        if u32_at(&header, 0)? != LOCAL_HEADER {
            return Err(invalid(format!("{} isn't where the zip says", entry.name)));
        }
        let skip = i64::from(u16_at(&header, 26)?) + i64::from(u16_at(&header, 28)?);
        self.input.seek(SeekFrom::Current(skip))?;
        let data = (&mut self.input).take(entry.compressed_size);
        let data = match entry.method {
            STORED => Data::Stored(data),
            DEFLATED => Data::Deflated(DeflateDecoder::new(data)),
            m => return Err(invalid(format!("{} is compressed in a way that can't be read ({m})", entry.name))),
        };
        Ok(ZipEntryReader {
            data,
            crc: Crc::new(),
            read: 0,
            entry,
        })
    }
}

/// The entries in central directory `b`
fn central_directory(b: &[u8]) -> io::Result<Vec<ZipEntry>> {
    let mut entries = Vec::new();
    let mut at = 0;
    while at + 46 <= b.len() && u32_at(b, at)? == CENTRAL_HEADER {
        let flags = u16_at(b, at + 8)?;
        let method = u16_at(b, at + 10)?;
        let crc = u32_at(b, at + 16)?;
        let mut compressed_size = u64::from(u32_at(b, at + 20)?);
        let mut size = u64::from(u32_at(b, at + 24)?);
        let name_length = usize::from(u16_at(b, at + 28)?);
        let extra_length = usize::from(u16_at(b, at + 30)?);
        let comment_length = usize::from(u16_at(b, at + 32)?);
        let mut offset = u64::from(u32_at(b, at + 42)?);
        let name = b
            .get(at + 46..at + 46 + name_length)
            .ok_or_else(|| invalid("A zip's central directory is cut short"))?;
        let extra = b
            .get(at + 46 + name_length..at + 46 + name_length + extra_length)
            .unwrap_or_default();
        let mut e = 0;
        while e + 4 <= extra.len() {
            let (id, length) = (u16_at(extra, e)?, usize::from(u16_at(extra, e + 2)?));
            let data = extra.get(e + 4..e + 4 + length).unwrap_or_default();
            if id == ZIP64_EXTRA {
                // Only those the header has as 0xFFFFFFFF, in this order
                let mut field = 0;
                for value in [&mut size, &mut compressed_size, &mut offset] {
                    if *value == u64::from(WIDE) {
                        *value = u64_at(data, field)?;
                        field += 8;
                    }
                }
            }
            e += 4 + length;
        }
        entries.push(ZipEntry {
            name: entry_name(name, flags),
            size,
            compressed_size,
            crc,
            method,
            flags,
            offset,
        });
        at += 46 + name_length + extra_length + comment_length;
    }
    Ok(entries)
}

/// A name in UTF-8 (flagged or not, as Java reads it), else in code page 437, as zips were before UTF-8
fn entry_name(name: &[u8], flags: u16) -> String {
    match std::str::from_utf8(name) {
        Ok(s) => s.to_string(),
        Err(_) if flags & UTF8_NAME != 0 => String::from_utf8_lossy(name).into_owned(),
        Err(_) => name
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { CP437[usize::from(b - 0x80)] })
            .collect(),
    }
}

const CP437: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü',
    '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡',
    '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨',
    '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ',
    '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

enum Data<'a, R> {
    Stored(Take<&'a mut R>),
    Deflated(DeflateDecoder<Take<&'a mut R>>),
}

/// An entry's data ([ZipArchive::by_index])
pub struct ZipEntryReader<'a, R> {
    data: Data<'a, R>,
    crc: Crc,
    read: u64,
    entry: ZipEntry,
}

impl<R> ZipEntryReader<'_, R> {
    pub fn entry(&self) -> &ZipEntry {
        &self.entry
    }
}

impl<R: BufRead> Read for ZipEntryReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = match &mut self.data {
            Data::Stored(r) => r.read(buf)?,
            Data::Deflated(r) => r.read(buf)?,
        };
        if n == 0 {
            if self.read != self.entry.size || self.crc.sum() != self.entry.crc {
                return Err(invalid(format!("{} doesn't match its CRC or size", self.entry.name)));
            }
        } else {
            self.crc.update(&buf[..n]);
            self.read += n as u64;
        }
        Ok(n)
    }
}

// ---- Writing ---------------------------------------------------------------------------------

/// How an entry is written: stored or deflated (at a level from 0, the fastest, to 9, the
/// smallest), and whether its sizes are zip64's whatever they come to (a streamed entry that may
/// pass 4 GB)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileOptions {
    level: Option<u32>,
    large: bool,
}

impl FileOptions {
    pub fn stored() -> Self {
        FileOptions { level: None, large: false }
    }

    pub fn deflated(level: u32) -> Self {
        FileOptions {
            level: Some(level.min(9)),
            large: false,
        }
    }

    pub fn large(self) -> Self {
        FileOptions { large: true, ..self }
    }
}

/// Deflated at zlib's usual level
impl Default for FileOptions {
    fn default() -> Self {
        FileOptions::deflated(6)
    }
}

/// `inner`, counting what's written to it
struct Counting<W> {
    inner: W,
    written: u64,
}

impl<W: Write> Write for Counting<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// What the central directory says of an entry written
struct Written {
    name: String,
    options: FileOptions,
    flags: u16,
    crc: u32,
    size: u64,
    compressed_size: u64,
    offset: u64,
}

impl Written {
    fn method(&self) -> u16 {
        if self.options.level.is_some() { DEFLATED } else { STORED }
    }
}

enum State<W: Write> {
    /// Between entries
    Idle(Counting<W>),
    /// An entry kept in memory until it's whole, then written with its sizes before it
    Buffered {
        out: Counting<W>,
        name: String,
        options: FileOptions,
        data: Vec<u8>,
    },
    /// An entry deflated as it comes, its sizes after it
    Streamed {
        deflate: Box<DeflateEncoder<Counting<W>>>,
        written: Written,
        crc: Crc,
    },
    /// After an error
    Broken,
}

/// A zip written to `out` from start to end, which needn't seek. An entry is written whole
/// when the next starts ([ZipWriter::start_file]: in memory meanwhile, its sizes in its local
/// header, as most readers expect), or deflated as it comes ([ZipWriter::start_stream]: its sizes
/// after it, as Java's `ZipOutputStream` writes them, for entries too big for memory).
pub struct ZipWriter<W: Write> {
    state: State<W>,
    written: Vec<Written>,
}

impl<W: Write> ZipWriter<W> {
    pub fn new(out: W) -> Self {
        ZipWriter {
            state: State::Idle(Counting { inner: out, written: 0 }),
            written: Vec::new(),
        }
    }

    /// Starts entry `name`, written whole once the next starts or the zip is finished
    pub fn start_file(&mut self, name: &str, options: FileOptions) -> io::Result<()> {
        let out = self.end_entry()?;
        self.state = State::Buffered {
            out,
            name: name.to_string(),
            options,
            data: Vec::new(),
        };
        Ok(())
    }

    /// Starts entry `name`, deflated at `level` as it's written, its CRC and sizes after it (zip64's if `large`)
    pub fn start_stream(&mut self, name: &str, level: u32, large: bool) -> io::Result<()> {
        let mut out = self.end_entry()?;
        let options = FileOptions {
            large,
            ..FileOptions::deflated(level)
        };
        let mut written = Written {
            name: name.to_string(),
            options,
            flags: name_flag(name) | SIZES_AFTER,
            crc: 0,
            size: 0,
            compressed_size: 0,
            offset: out.written,
        };
        local_header(&mut out, &written)?;
        // What's deflated is counted from here
        written.compressed_size = out.written;
        self.state = State::Streamed {
            deflate: Box::new(DeflateEncoder::new(out, flate2::Compression::new(options.level.unwrap_or(6)))),
            written,
            crc: Crc::new(),
        };
        Ok(())
    }

    /// A folder's entry (its name ends in /)
    pub fn add_directory(&mut self, name: &str) -> io::Result<()> {
        let name = if name.ends_with('/') {
            name.to_string()
        } else {
            format!("{name}/")
        };
        self.start_file(&name, FileOptions::stored())
    }

    /// Writes the central directory after the last entry; gives `out` back
    pub fn finish(mut self) -> io::Result<W> {
        let mut out = self.end_entry()?;
        let directory_at = out.written;
        for w in &self.written {
            central_header(&mut out, w)?;
        }
        let directory_size = out.written - directory_at;
        let count = self.written.len() as u64;
        if count >= 0xFFFF || directory_at >= u64::from(WIDE) || directory_size >= u64::from(WIDE) {
            let record_at = out.written;
            let mut r = Vec::with_capacity(76);
            r.extend(ZIP64_END_OF_CENTRAL.to_le_bytes());
            r.extend(44u64.to_le_bytes());
            r.extend(VERSION_MADE_BY.to_le_bytes());
            r.extend(45u16.to_le_bytes());
            r.extend([0u8; 8]);
            r.extend(count.to_le_bytes());
            r.extend(count.to_le_bytes());
            r.extend(directory_size.to_le_bytes());
            r.extend(directory_at.to_le_bytes());
            r.extend(ZIP64_LOCATOR.to_le_bytes());
            r.extend(0u32.to_le_bytes());
            r.extend(record_at.to_le_bytes());
            r.extend(1u32.to_le_bytes());
            out.write_all(&r)?;
        }
        let mut r = Vec::with_capacity(22);
        r.extend(END_OF_CENTRAL.to_le_bytes());
        r.extend([0u8; 4]);
        let narrow_count = count.min(0xFFFF) as u16;
        r.extend(narrow_count.to_le_bytes());
        r.extend(narrow_count.to_le_bytes());
        r.extend((directory_size.min(u64::from(WIDE)) as u32).to_le_bytes());
        r.extend((directory_at.min(u64::from(WIDE)) as u32).to_le_bytes());
        r.extend(0u16.to_le_bytes());
        out.write_all(&r)?;
        out.flush()?;
        Ok(out.inner)
    }

    /// Writes what's left of the entry being written; the output, between entries
    fn end_entry(&mut self) -> io::Result<Counting<W>> {
        match std::mem::replace(&mut self.state, State::Broken) {
            State::Idle(out) => Ok(out),
            State::Buffered {
                mut out,
                name,
                options,
                data,
            } => {
                let mut crc = Crc::new();
                crc.update(&data);
                let compressed = match options.level {
                    Some(level) => {
                        let mut deflate = DeflateEncoder::new(Vec::with_capacity(data.len() / 2 + 64), flate2::Compression::new(level));
                        deflate.write_all(&data)?;
                        deflate.finish()?
                    }
                    None => Vec::new(),
                };
                let stored = options.level.is_none();
                let written = Written {
                    flags: name_flag(&name),
                    name,
                    options,
                    crc: crc.sum(),
                    size: data.len() as u64,
                    compressed_size: (if stored { data.len() } else { compressed.len() }) as u64,
                    offset: out.written,
                };
                local_header(&mut out, &written)?;
                out.write_all(if stored { &data } else { &compressed })?;
                self.written.push(written);
                Ok(out)
            }
            State::Streamed { deflate, mut written, crc } => {
                let size = deflate.total_in();
                let mut out = deflate.finish()?;
                written.compressed_size = out.written - written.compressed_size;
                written.size = size;
                written.crc = crc.sum();
                let wide = written.options.large;
                if !wide && (written.size >= u64::from(WIDE) || written.compressed_size >= u64::from(WIDE)) {
                    return Err(invalid(format!("{} is too big for a zip entry that isn't zip64's", written.name)));
                }
                let mut d = Vec::with_capacity(24);
                d.extend(DESCRIPTOR.to_le_bytes());
                d.extend(written.crc.to_le_bytes());
                if wide {
                    d.extend(written.compressed_size.to_le_bytes());
                    d.extend(written.size.to_le_bytes());
                } else {
                    d.extend((written.compressed_size as u32).to_le_bytes());
                    d.extend((written.size as u32).to_le_bytes());
                }
                out.write_all(&d)?;
                self.written.push(written);
                Ok(out)
            }
            State::Broken => Err(io::Error::other("The zip failed to be written before")),
        }
    }
}

impl<W: Write> Write for ZipWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match &mut self.state {
            State::Buffered { data, .. } => {
                data.extend_from_slice(buf);
                Ok(buf.len())
            }
            State::Streamed { deflate, crc, .. } => {
                let n = deflate.write(buf)?;
                crc.update(&buf[..n]);
                Ok(n)
            }
            State::Idle(_) => Err(io::Error::other("No zip entry was started")),
            State::Broken => Err(io::Error::other("The zip failed to be written before")),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Made by: Unix (3), zip 2.0, so that unzip gives the entries ordinary permissions
const VERSION_MADE_BY: u16 = (3 << 8) | 20;

fn name_flag(name: &str) -> u16 {
    if name.is_ascii() { 0 } else { UTF8_NAME }
}

fn version_needed(w: &Written, zip64: bool) -> u16 {
    if zip64 {
        45
    } else if w.method() == DEFLATED || w.name.ends_with('/') {
        20
    } else {
        10
    }
}

fn local_header(out: &mut impl Write, w: &Written) -> io::Result<()> {
    let after = w.flags & SIZES_AFTER != 0;
    let zip64 = w.options.large || w.size >= u64::from(WIDE) || w.compressed_size >= u64::from(WIDE);
    let mut h = Vec::with_capacity(30 + w.name.len() + 20);
    h.extend(LOCAL_HEADER.to_le_bytes());
    h.extend(version_needed(w, zip64).to_le_bytes());
    h.extend(w.flags.to_le_bytes());
    h.extend(w.method().to_le_bytes());
    h.extend(0u16.to_le_bytes());
    h.extend(DOS_DATE.to_le_bytes());
    h.extend(if after { 0 } else { w.crc }.to_le_bytes());
    if zip64 {
        h.extend(WIDE.to_le_bytes());
        h.extend(WIDE.to_le_bytes());
    } else {
        h.extend((w.compressed_size as u32).to_le_bytes());
        h.extend((w.size as u32).to_le_bytes());
    }
    h.extend((w.name.len() as u16).to_le_bytes());
    h.extend(if zip64 { 20u16 } else { 0 }.to_le_bytes());
    h.extend(w.name.as_bytes());
    if zip64 {
        h.extend(ZIP64_EXTRA.to_le_bytes());
        h.extend(16u16.to_le_bytes());
        // Its sizes come after it when it's streamed
        h.extend(if after { 0 } else { w.size }.to_le_bytes());
        h.extend(if after { 0 } else { w.compressed_size }.to_le_bytes());
    }
    out.write_all(&h)
}

fn central_header(out: &mut impl Write, w: &Written) -> io::Result<()> {
    // Zip64's sizes and offset for an entry written large, and for any that doesn't fit 4 bytes
    let wide = |value: u64| w.options.large || value >= u64::from(WIDE);
    let mut extra = Vec::new();
    for value in [w.size, w.compressed_size, w.offset] {
        if wide(value) {
            extra.extend(value.to_le_bytes());
        }
    }
    let narrow = |value: u64| if wide(value) { WIDE } else { value as u32 };
    let dir = w.name.ends_with('/');
    let mut h = Vec::with_capacity(46 + w.name.len() + 28);
    h.extend(CENTRAL_HEADER.to_le_bytes());
    h.extend(VERSION_MADE_BY.to_le_bytes());
    h.extend(version_needed(w, !extra.is_empty()).to_le_bytes());
    h.extend(w.flags.to_le_bytes());
    h.extend(w.method().to_le_bytes());
    h.extend(0u16.to_le_bytes());
    h.extend(DOS_DATE.to_le_bytes());
    h.extend(w.crc.to_le_bytes());
    h.extend(narrow(w.compressed_size).to_le_bytes());
    h.extend(narrow(w.size).to_le_bytes());
    h.extend((w.name.len() as u16).to_le_bytes());
    h.extend((if extra.is_empty() { 0 } else { extra.len() as u16 + 4 }).to_le_bytes());
    h.extend([0u8; 6]);
    // Unix permissions rw-r--r-- (a file) or rwxr-xr-x (a folder, also MS-DOS's folder bit)
    let attributes: u32 = if dir { (0o040755 << 16) | 0x10 } else { 0o100644 << 16 };
    h.extend(attributes.to_le_bytes());
    h.extend(narrow(w.offset).to_le_bytes());
    h.extend(w.name.as_bytes());
    if !extra.is_empty() {
        h.extend(ZIP64_EXTRA.to_le_bytes());
        h.extend((extra.len() as u16).to_le_bytes());
        h.extend(extra);
    }
    out.write_all(&h)
}

#[cfg(test)]
#[path = "zip_archive_tests.rs"]
mod tests;
