//! Port of the Kotlin core's `dictionary/DictionaryFile.kt`.
//!
//! One dictionary in a file of Hiroi's own format, written once ([Writer]) and only read after:
//! deleting a dictionary is deleting its file, and a collection is the files
//! ([DictionaryFile::write_portable]).
//!
//! A header lists the sections; each section only refers to places inside itself or inside
//! the data section, so sections can be copied from one file into another as they are.
//!
//! The data section comes first: the glossaries, in deflated blocks of about [BLOCK_SIZE] with a
//! dictionary of their typical text ([train_dictionary]) that every block starts from, which packs
//! them about as well as zipping a whole bank does, while a lookup only inflates the blocks of the
//! results it shows; and the images, as they are.
//!
//! The other sections are mapped into memory and searched in place. Sorted tables (`SortedTable`)
//! hold UTF-8 keys (in code point order) with their values, each key written as how much
//! it shares with the one before and the rest, with a restart every `INTERVAL` keys that binary
//! search goes by; a term key's value is its terms. A Bloom filter of the term keys (and one of the
//! term meta keys) lets lookups skip a dictionary that hasn't got a form without searching it.
//! A term's record starts with its sequence and where its glossary is, then its expression and
//! reading, then its tags and rules as numbers in a table of strings. The terms are sorted by
//! sequence, so finding a sequence's needs no index; the glossaries are in the order the terms
//! came, so where a term's glossary is says that order too, which lookups give their results in,
//! as Yomitan does. Frequencies and pitch accents are kept as their numbers and texts
//! (`meta_codec`), each checked to read back as it was; anything else as its JSON.
//!
//! Writing keeps little in memory: the term records go to a file beside as they come, the keys
//! and the rest through `ExternalSorter`, which sorts what doesn't fit in runs on disk.
//!
//! A dictionary whose definitions are in English, German or another language of Latin letters
//! (`meanings::in_latin_letters`) has its definitions' words as a sorted table too, each with its
//! terms and how well the word fits each ([DictionaryFile::find_terms_by_meaning]): "eat" finds 食べる.
//!
//! Suffix search's keys, made on its first use, are a file of their own beside it
//! ([DictionaryFile::build_reverse_keys]), so this one never changes. So are
//! the keys each kanji is in, which a search for words with a kanji anywhere in them goes by
//! instead of looking at every key ([DictionaryFile::build_kanji_keys]). For export,
//! [DictionaryFile::write_portable] leaves out what [restore] can make again from the term
//! records: the keys and their filter.
//!
//! Every number, varint, string, sort order, hash and filter is the Kotlin's, so files go both
//! ways between the Kotlin and this; only the deflated bytes may differ (another zlib).
//!
//! Lookups read the mapped file in place; a file that isn't what its writer wrote (cut short or
//! changed) can make them panic, where the Kotlin throws an IndexOutOfBoundsException.

use std::borrow::Cow;
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use indexmap::{IndexMap, IndexSet};
use memmap2::Mmap;
use serde_json::{Map, Value};

use super::dictionary_images::DictionaryMedia;
use super::meanings;
use super::translator::Wildcard;
use super::yomitan::{self, KanjiEntry, TagInfo, TermEntry, TermMeta};
use crate::japanese::japanese;
use crate::org_json::coerce_int;

/// What a dictionary file says about its dictionary: its index.json (`index`, verbatim, for its
/// update links), its styles.css, and how many rows of each kind it has.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct DictionaryFacts {
    pub title: String,
    pub revision: String,
    pub frequency_mode: Option<String>,
    pub index: Option<String>,
    pub styles: Option<String>,
    pub terms: i32,
    pub meta: i32,
    pub kanji: i32,
    pub frequencies: i32,
    pub images: i32,
    /// How many terms are forms of other words (`Yomitan.FormOf`); None if the file is older than this count
    pub forms: Option<i32>,
    /// How many of `meta` are kanji meta rows, and how many tags it explains; None if the file is older than these counts
    pub kanji_meta: Option<i32>,
    pub tags: Option<i32>,
}

impl DictionaryFacts {
    /// Facts with no rows counted yet
    pub fn new(
        title: impl Into<String>,
        revision: impl Into<String>,
        frequency_mode: Option<String>,
        index: Option<String>,
        styles: Option<String>,
    ) -> Self {
        DictionaryFacts {
            title: title.into(),
            revision: revision.into(),
            frequency_mode,
            index,
            styles,
            ..Default::default()
        }
    }
}

/// Whether `form` is no longer than `longest` code points
fn fits(form: &str, longest: i64) -> bool {
    form.len() as i64 <= longest || form.chars().count() as i64 <= longest
}

/// Those of `forms` no longer than `longest` code points; `forms` itself if they all are.
/// (Lookups go by [fits] form by form, which leaves out the same.)
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn fitting<S: AsRef<str> + Clone>(forms: &[S], longest: i64) -> Cow<'_, [S]> {
    if forms.iter().all(|f| fits(f.as_ref(), longest)) {
        Cow::Borrowed(forms)
    } else {
        Cow::Owned(forms.iter().filter(|f| fits(f.as_ref(), longest)).cloned().collect())
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// Not a dictionary file, of another format, an export, or without its info (Kotlin's IllegalArgumentException)
    Invalid(String),
    /// Its dictionary was deleted meanwhile (Kotlin's IllegalStateException)
    Closed(String),
    BrokenBlock(usize),
    /// Its bytes don't read as they were written (a file damaged on disk or cut short in a section)
    Damaged(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => std::fmt::Display::fmt(e, f),
            Error::Invalid(message) => f.write_str(message),
            Error::Closed(what) => write!(f, "{what} is closed"),
            Error::BrokenBlock(block) => write!(f, "Broken glossary block {block}"),
            Error::Damaged(what) => write!(f, "{what} is damaged"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

const MAGIC: &[u8; 8] = b"HIROIDIC";

/// The version of the layout
pub const FORMAT: i32 = 3;

const HEADER_SIZE: usize = 512;
const MAX_SECTIONS: usize = (HEADER_SIZE - 16) / 20;

/// About how much glossary text goes into a block, before deflating
pub const BLOCK_SIZE: usize = 4 * 1024;

const LEVEL: u32 = 6;

/// Inflated blocks kept, per dictionary
const BLOCK_CACHE: usize = 64;

/// Inflated first, for a block's glossaries' lengths
const HEADER_INFLATE: usize = 1024;

/// Keys between two restarts of a `SortedTable`
const INTERVAL: usize = 8;

/// Bits per key of a Bloom filter, and hashes: about 1% false positives
const BLOOM_BITS: u64 = 10;
const BLOOM_HASHES: i32 = 7;

/// What a sort keeps in memory before it goes on on disk
pub const SORT_MEMORY: usize = 8 << 20;

/// Deflate looks back at most 32 KB, so a dictionary for it is no longer.
const DICTIONARY_SIZE: usize = 32 * 1024;

const INFO: i32 = 1;
const STRINGS: i32 = 2;
const KEYS: i32 = 3;
const TERMS: i32 = 4;
const GLOSSARY_BLOCKS: i32 = 6;
const GLOSSARY_DICTIONARY: i32 = 7;
const TERM_META: i32 = 8;
const KANJI_META: i32 = 9;
const KANJI: i32 = 10;
const TAGS: i32 = 11;
const MEDIA: i32 = 12;
const DATA: i32 = 13;

/// Marks an export, which has no `KEYS`
const PORTABLE: i32 = 14;

/// The only section of a ".rev" file
const REVERSE_KEYS: i32 = 15;

/// The only section of a ".kanji" file: how many keys the dictionary has and how many kanji they're
/// written with; each of those kanji, in order, with where its keys start and end in what follows;
/// then each one's keys, as their numbers in the table of keys, each less the one before
const KANJI_KEYS: i32 = 19;

const KEY_FILTER: i32 = 16;
const META_FILTER: i32 = 17;

/// The words of the definitions, each with its terms ([DictionaryFile::find_terms_by_meaning])
const MEANINGS: i32 = 18;

/// What the last word searched by meaning has to be long for words starting with it to count, how many of those, and how much worse they fit
const SHORTEST_PREFIX: usize = 3;
const MOST_PREFIXED: usize = 200;
const PREFIXED: u32 = 256;

/// Fits are below this: a word's (a byte) and what the start of a word adds
const FITS: usize = 512;

/// A glossary block inflated as far as needed: its bytes (as long as the whole block), where
/// each glossary starts (and the last ends), and how much of it is inflated.
struct Block {
    bytes: Vec<u8>,
    starts: Vec<usize>,
    inflated: usize,
}

impl Block {
    fn has(&self, entry: usize) -> bool {
        entry + 1 < self.starts.len() && self.starts[entry + 1] <= self.inflated
    }
}

/// Inflated glossary blocks, the most recently used last, and what inflates them
struct BlockCache {
    blocks: Vec<(usize, Block)>,
    /// Reused for every block: making one and setting its dictionary costs more than inflating a block
    inflater: Decompress,
    header: Vec<u8>,
    /// Once closed (its dictionary deleted), lookups still running get [Error::Closed]
    closed: bool,
}

/// A dictionary file opened for lookups. It can be shared between threads.
pub struct DictionaryFile {
    name: String,
    map: Arc<Mmap>,
    sections: IndexMap<i32, (u64, u64)>,
    base_facts: DictionaryFacts,
    strings: Vec<String>,
    keys: Option<Range<usize>>,
    key_filter: Option<Range<usize>>,
    terms: Option<Range<usize>>,
    term_count: usize,
    term_meta: Option<Range<usize>>,
    meta_filter: Option<Range<usize>>,
    kanji: Option<Range<usize>>,
    kanji_meta: Option<Range<usize>>,
    media: Option<Range<usize>>,
    meanings: Option<Range<usize>>,
    glossary_dictionary: Option<Range<usize>>,
    /// Where the data section starts in the file
    data_start: usize,
    /// Each glossary block's offset in the data section, and where the last ends
    block_offsets: Vec<u64>,
    tags: OnceLock<Option<HashMap<String, Vec<TagInfo>>>>,
    longest_term_key: i64,
    longest_meta_key: i64,
    numbered: OnceLock<bool>,
    cache: Mutex<BlockCache>,
    reverse_file: PathBuf,
    reverse: OnceLock<(Mmap, Range<usize>)>,
    reverse_lock: Mutex<()>,
    kanji_file: PathBuf,
    kanji_keys: OnceLock<(Mmap, Range<usize>)>,
    kanji_lock: Mutex<()>,
}

/// Maps `file` into memory
#[allow(unsafe_code)]
fn map_file(file: &File) -> io::Result<Mmap> {
    // SAFETY: dictionary files (and their ".rev" and ".kanji" files, and the term records while writing) are
    // written once, beside, and moved into place; nothing changes them after, so the mapping's
    // bytes never change under us. A file deleted while mapped stays readable until it's unmapped.
    unsafe { Mmap::map(file) }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// The int at `at` of the header (whose size is fixed)
fn int_at(buf: &[u8; HEADER_SIZE], at: usize) -> i32 {
    i32::from_le_bytes(buf[at..at + 4].try_into().unwrap())
}

fn long_at(buf: &[u8; HEADER_SIZE], at: usize) -> i64 {
    i64::from_le_bytes(buf[at..at + 8].try_into().unwrap())
}

/// The int at `at` of a section, None past its end
fn int_in(buf: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(buf.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn long_in(buf: &[u8], at: usize) -> Option<i64> {
    Some(i64::from_le_bytes(buf.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// A count or an offset read from the file, None if it's negative
fn size(v: i32) -> Option<usize> {
    usize::try_from(v).ok()
}

fn utf8(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

impl DictionaryFile {
    pub fn open(path: impl AsRef<Path>) -> Result<DictionaryFile> {
        let path = path.as_ref();
        let name = file_name(path);
        let mut file = File::open(path)?;
        let sections = read_header(&mut file, &name)?;
        if sections.contains_key(&PORTABLE) {
            return Err(Error::Invalid(format!("{name} is an export; restore it first")));
        }
        let map = Arc::new(map_file(&file)?);
        // Every section in the file: one cut short fails here rather than in a lookup
        if sections.values().any(|&(offset, length)| offset.checked_add(length).is_none_or(|end| end > map.len() as u64)) {
            return Err(Error::Invalid(format!("{name} is cut short")));
        }
        let range = |id: i32| sections.get(&id).map(|&(offset, length)| offset as usize..(offset + length) as usize);
        let damaged = || Error::Damaged(name.clone());
        let info_range = range(INFO).ok_or_else(|| Error::Invalid(format!("{name} has no info")))?;
        let info = match serde_json::from_slice::<Value>(&map[info_range]) {
            Ok(Value::Object(o)) => o,
            _ => return Err(Error::Invalid(format!("{name} has a broken info"))),
        };
        let base_facts = facts_of(&info).ok_or_else(|| Error::Invalid(format!("{name}'s info has no title")))?;
        let strings = match range(STRINGS) {
            Some(r) => read_strings(&map[r]).ok_or_else(damaged)?,
            None => Vec::new(),
        };
        let terms = range(TERMS);
        let term_count = match &terms {
            Some(r) => {
                let t = &map[r.clone()];
                let count = int_in(t, 0).and_then(size).ok_or_else(damaged)?;
                // Then where each term's record starts, and where the records do
                if count.checked_add(2).and_then(|n| n.checked_mul(4)).is_none_or(|end| end > t.len()) {
                    return Err(damaged());
                }
                count
            }
            None => 0,
        };
        let data_start = sections.get(&DATA).map_or(0, |&(offset, _)| offset as usize);
        let block_offsets = match range(GLOSSARY_BLOCKS) {
            Some(r) => {
                let b = &map[r];
                let count = int_in(b, 0).and_then(size).ok_or_else(damaged)?;
                (0..=count).map(|i| long_in(b, 4 + 8 * i).map(|o| o as u64)).collect::<Option<Vec<_>>>().ok_or_else(damaged)?
            }
            None => vec![0],
        };
        for id in [KEYS, TERM_META, KANJI, KANJI_META, MEDIA, MEANINGS] {
            if range(id).is_some_and(|r| SortedTable::new(&map[r]).is_none()) {
                return Err(damaged());
            }
        }
        for id in [KEY_FILTER, META_FILTER] {
            if range(id).is_some_and(|r| BloomFilter::new(&map[r]).is_none()) {
                return Err(damaged());
            }
        }
        let longest = |key: &str| {
            info.get(key)
                .map_or(i32::MAX as i64, |v| coerce_int(Some(v), i32::MAX as i64) as i32 as i64)
        };
        Ok(DictionaryFile {
            keys: range(KEYS),
            key_filter: range(KEY_FILTER),
            term_meta: range(TERM_META),
            meta_filter: range(META_FILTER),
            kanji: range(KANJI),
            kanji_meta: range(KANJI_META),
            media: range(MEDIA),
            meanings: range(MEANINGS),
            glossary_dictionary: range(GLOSSARY_DICTIONARY),
            longest_term_key: longest("longest_term_key"),
            longest_meta_key: longest("longest_meta_key"),
            name,
            sections,
            base_facts,
            strings,
            terms,
            term_count,
            data_start,
            block_offsets,
            tags: OnceLock::new(),
            numbered: OnceLock::new(),
            cache: Mutex::new(BlockCache {
                blocks: Vec::with_capacity(BLOCK_CACHE + 1),
                inflater: Decompress::new(false),
                header: vec![0; HEADER_INFLATE],
                closed: false,
            }),
            reverse_file: beside(path, "rev"),
            reverse: OnceLock::new(),
            reverse_lock: Mutex::new(()),
            kanji_file: beside(path, "kanji"),
            kanji_keys: OnceLock::new(),
            kanji_lock: Mutex::new(()),
            map,
        })
    }

    fn bytes(&self, range: &Option<Range<usize>>) -> Option<&[u8]> {
        range.as_ref().map(|r| &self.map[r.clone()])
    }

    /// A table section's table (each was checked when the file was opened)
    fn table(&self, range: &Option<Range<usize>>) -> Option<SortedTable<'_>> {
        self.bytes(range).and_then(SortedTable::new)
    }

    fn filter(&self, range: &Option<Range<usize>>) -> Option<BloomFilter<'_>> {
        self.bytes(range).and_then(BloomFilter::new)
    }

    /// `found`, or the error of a file whose bytes don't read as written (None)
    fn checked<T>(&self, found: Option<T>) -> Result<T> {
        found.ok_or_else(|| Error::Damaged(self.name.clone()))
    }

    /// The tags by name; None if their section is damaged
    fn tag_map(&self) -> Option<&HashMap<String, Vec<TagInfo>>> {
        self.tags
            .get_or_init(|| {
                let mut out: HashMap<String, Vec<TagInfo>> = HashMap::new();
                let Some(&(offset, length)) = self.sections.get(&TAGS) else {
                    return Some(out);
                };
                let mut r = CheckedReader::new(self.map.get(offset as usize..(offset + length) as usize)?, 0);
                for _ in 0..r.varint()? {
                    let name = r.string()?.into_owned();
                    let category = r.string()?.into_owned();
                    let order = r.zigzag()? as i32;
                    let notes = r.string()?.into_owned();
                    let score = r.zigzag()? as i32;
                    let tag = TagInfo::new(name, category, order, notes, score);
                    out.entry(tag.name.clone()).or_default().push(tag);
                }
                Some(out)
            })
            .as_ref()
    }

    /// What the file says about the dictionary; counts that older files lack, and can be had from them, are counted
    /// (as 0 where the file is damaged).
    pub fn facts(&self) -> DictionaryFacts {
        let mut f = self.base_facts.clone();
        if f.kanji_meta.is_none() {
            f.kanji_meta = Some(self.kanji_meta_rows().unwrap_or(0));
        }
        if f.tags.is_none() {
            f.tags = Some(self.tag_map().map_or(0, |tags| tags.values().map(Vec::len).sum::<usize>() as i32));
        }
        f
    }

    /// The kanji meta rows, each key's group saying how many it has
    fn kanji_meta_rows(&self) -> Option<i32> {
        let Some(table) = self.table(&self.kanji_meta) else { return Some(0) };
        let mut cursor = table.cursor();
        let mut rows = 0i32;
        while cursor.next()? {
            rows = rows.wrapping_add(cursor.value().varint()?);
        }
        Some(rows)
    }

    // ---- Terms ---------------------------------------------------------------------------------

    /// Term `id`'s record; None if there's no such term
    fn record(&self, id: usize) -> Option<CheckedReader<'_>> {
        let t = self.bytes(&self.terms)?;
        if id >= self.term_count {
            return None;
        }
        let offset = size(int_in(t, 4 + 4 * id)?)?;
        Some(CheckedReader::new(t, (4 + 4 * (self.term_count + 1)).checked_add(offset)?))
    }

    /// One of the strings the records refer to by number
    fn string(&self, r: &mut CheckedReader<'_>) -> Option<String> {
        self.strings.get(size(r.varint()?)?).cloned()
    }

    /// Term `id`'s record; `dictionary` and `priority` go into it. Its glossary is left out.
    fn term(&self, id: usize, dictionary: &str, priority: i32) -> Option<TermEntry> {
        let mut r = self.record(id)?;
        let sequence = r.zigzag()?;
        r.varint()?; // glossary block
        r.varint()?; // and place in it
        let expression = r.string()?.into_owned();
        let reading = r.string()?;
        let reading = if reading.is_empty() {
            expression.clone()
        } else {
            reading.into_owned()
        };
        let definition_tags = self.string(&mut r)?;
        let rules = self.string(&mut r)?;
        let score = r.zigzag()? as i32;
        let term_tags = self.string(&mut r)?;
        Some(TermEntry {
            expression,
            reading,
            definition_tags,
            rules,
            score,
            glossary: String::new(),
            sequence,
            term_tags,
            dictionary: dictionary.to_string(),
            priority,
            id: id as i64,
        })
    }

    fn sequence(&self, id: usize) -> Option<i64> {
        self.record(id)?.zigzag()
    }

    /// Whether the terms' sequence numbers tell words apart: not if they all have the same one
    /// (0 in 和独辞典 and Wiktionary's, 1 in Bunpro's). They're sorted by it, so the first and
    /// last tell.
    pub fn numbered(&self) -> bool {
        *self
            .numbered
            .get_or_init(|| {
                // A damaged file's are taken as numbered, as most are
                self.term_count > 1 && self.sequence(0).zip(self.sequence(self.term_count - 1)).is_none_or(|(a, b)| a != b)
            })
    }

    /// Term `id`'s glossary block and its place in it, which sort as the terms came
    fn glossary_place(&self, id: usize) -> Option<u64> {
        let mut r = self.record(id)?;
        r.zigzag()?;
        let block = r.varint()? as u32 as u64;
        Some((block << 32) | r.varint()? as u32 as u64)
    }

    /// `ids` (no two the same) in the order the terms came
    fn in_order_they_came(&self, ids: &[u32]) -> Option<Vec<u32>> {
        let mut placed: Vec<(u64, u32)> = ids.iter().map(|&id| Some((self.glossary_place(id as usize)?, id))).collect::<Option<_>>()?;
        placed.sort_by_key(|p| p.0);
        Some(placed.into_iter().map(|p| p.1).collect())
    }

    /// The terms of a key's value: how many, then each one's number after the one before
    fn ids_of(r: &mut CheckedReader<'_>, mut each: impl FnMut(i32)) -> Option<()> {
        let mut id = 0i32;
        for _ in 0..r.varint()? {
            id = id.wrapping_add(r.varint()?);
            each(id);
        }
        Some(())
    }

    /// The terms whose expression or reading is one of `forms`, in the order they came
    pub fn find_terms<S: AsRef<str>>(&self, forms: impl IntoIterator<Item = S>, dictionary: &str, priority: i32) -> Result<Vec<TermEntry>> {
        self.checked(self.terms_of_forms(forms, dictionary, priority))
    }

    fn terms_of_forms<S: AsRef<str>>(&self, forms: impl IntoIterator<Item = S>, dictionary: &str, priority: i32) -> Option<Vec<TermEntry>> {
        let Some(keys) = self.table(&self.keys) else { return Some(Vec::new()) };
        let filter = self.filter(&self.key_filter);
        let mut cursor = keys.cursor();
        let mut ids: Vec<u32> = Vec::with_capacity(32);
        for form in forms {
            let form = form.as_ref();
            if !fits(form, self.longest_term_key) {
                continue;
            }
            let key = form.as_bytes();
            if !may_have(&filter, key) || !cursor.find(key)? {
                continue;
            }
            Self::ids_of(&mut cursor.value(), |id| ids.push(id as u32))?;
        }
        ids.sort();
        ids.dedup();
        self.in_order_they_came(&ids)?
            .into_iter()
            .map(|id| self.term(id as usize, dictionary, priority))
            .collect()
    }

    pub fn find_terms_by_sequence(&self, sequences: impl IntoIterator<Item = i64>, dictionary: &str, priority: i32) -> Result<Vec<TermEntry>> {
        self.checked(self.terms_of_sequences(sequences, dictionary, priority))
    }

    fn terms_of_sequences(&self, sequences: impl IntoIterator<Item = i64>, dictionary: &str, priority: i32) -> Option<Vec<TermEntry>> {
        let mut out = Vec::new();
        let mut lo = 0usize;
        for sequence in sequences.into_iter().collect::<BTreeSet<_>>() {
            // The first with `sequence` or more: the terms are sorted by sequence
            let mut hi = self.term_count;
            while lo < hi {
                let mid = (lo + hi) / 2;
                if self.sequence(mid)? < sequence {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            while lo < self.term_count && self.sequence(lo)? == sequence {
                out.push(self.term(lo, dictionary, priority)?);
                lo += 1;
            }
        }
        Some(out)
    }

    /// The table of keys, or with `suffix` of reversed keys (None until they're made)
    fn key_table(&self, suffix: bool) -> Result<Option<SortedTable<'_>>> {
        let Some(keys) = self.table(&self.keys) else { return Ok(None) };
        if suffix { self.reverse_keys() } else { Ok(Some(keys)) }
    }

    pub fn find_terms_by_affix(
        &self,
        affix: &str,
        suffix: bool,
        limit: usize,
        dictionary: &str,
        priority: i32,
    ) -> Result<Vec<(TermEntry, i32)>> {
        let Some(table) = self.key_table(suffix)? else {
            return Ok(Vec::new());
        };
        let from = if suffix { reversed(affix) } else { affix.to_string() };
        self.checked(self.terms_of_keys(table, from.as_bytes(), limit, dictionary, priority, |_| true))
    }

    /// Up to `limit` terms with a key (expression or reading) that `wildcard` matches, each with
    /// how long its shortest is, the shortest first. The keys starting with its prefix are looked
    /// at, else those ending with its suffix (once [build_reverse_keys](Self::build_reverse_keys)
    /// has made their table), else those with the kanji of its longest text ([Self::keys_of_kanji]),
    /// else all of them, those without that text skipped before they're read as text.
    pub fn find_terms_matching(&self, wildcard: &Wildcard, limit: usize, dictionary: &str, priority: i32) -> Result<Vec<(TermEntry, i32)>> {
        let by_suffix = wildcard.prefix().is_empty() && !wildcard.suffix().is_empty();
        let Some(table) = self.key_table(by_suffix)? else {
            return Ok(Vec::new());
        };
        let from = if by_suffix {
            reversed(wildcard.suffix())
        } else {
            wildcard.prefix().to_string()
        };
        if from.is_empty()
            && let Some(keys) = self.keys_of_kanji(wildcard.literal())
        {
            return self.checked((|| {
                let mut pairs = Vec::new();
                let mut c = table.cursor();
                for i in keys {
                    c.move_to(i)?;
                    if wildcard.matches(&utf8(c.key())) {
                        Self::pairs_of(&c, &mut pairs)?;
                    }
                }
                self.shortest_terms(pairs, limit, dictionary, priority)
            })());
        }
        let literal = wildcard.literal().as_bytes();
        self.checked(self.terms_of_keys(table, from.as_bytes(), limit, dictionary, priority, |c| {
            (!from.is_empty() || c.contains(literal)) && {
                let key = utf8(c.key());
                if by_suffix {
                    wildcard.matches(&reversed(&key))
                } else {
                    wildcard.matches(&key)
                }
            }
        }))
    }

    /// Up to `limit` terms of the keys of `table` starting with `from` that `accepts`, each with how long its shortest is, the shortest first
    fn terms_of_keys(
        &self,
        table: SortedTable<'_>,
        from: &[u8],
        limit: usize,
        dictionary: &str,
        priority: i32,
        mut accepts: impl FnMut(&Cursor<'_>) -> bool,
    ) -> Option<Vec<(TermEntry, i32)>> {
        // Each matching key's terms as (length, term), so that sorting puts each term's shortest first
        let mut pairs: Vec<u64> = Vec::with_capacity(1024);
        let mut c = table.cursor();
        let mut more = if from.is_empty() { c.seek(0)? } else { c.seek_at_least(from)? };
        while more && c.starts_with(from) {
            if accepts(&c) {
                Self::pairs_of(&c, &mut pairs)?;
            }
            more = c.next()?;
        }
        self.shortest_terms(pairs, limit, dictionary, priority)
    }

    /// The terms of the key `c` is at, as (the key's length, term), into `pairs`
    fn pairs_of(c: &Cursor<'_>, pairs: &mut Vec<u64>) -> Option<()> {
        let length = (c.code_points() as u64) << 32;
        Self::ids_of(&mut c.value(), |id| pairs.push(length | id as u32 as u64))
    }

    /// Up to `limit` of the terms of `pairs` ([Self::pairs_of]), each with its shortest length, the shortest first
    fn shortest_terms(&self, mut pairs: Vec<u64>, limit: usize, dictionary: &str, priority: i32) -> Option<Vec<(TermEntry, i32)>> {
        pairs.sort();
        // Each term once, with its shortest; then the shortest first, in the order they came
        let mut seen = vec![false; self.term_count];
        let mut ids: Vec<usize> = Vec::new();
        let mut lengths: Vec<i32> = Vec::new();
        for &p in &pairs {
            let id = (p & 0xffff_ffff) as usize;
            if *seen.get(id)? {
                continue;
            }
            seen[id] = true;
            ids.push(id);
            lengths.push((p >> 32) as i32);
        }
        if limit == 0 {
            return Some(Vec::new());
        }
        // Only those as short as the last that makes the cut can be in it
        let mut unique = ids.len();
        if unique > limit {
            let mut end = limit;
            while end < unique && lengths[end] == lengths[limit - 1] {
                end += 1;
            }
            unique = end;
        }
        let places: Vec<u64> = ids[..unique].iter().map(|&id| self.glossary_place(id)).collect::<Option<_>>()?;
        let order = sorted_indices(unique, |a, b| lengths[a].cmp(&lengths[b]).then(places[a].cmp(&places[b])));
        order
            .into_iter()
            .take(limit)
            .map(|i| Some((self.term(ids[i], dictionary, priority)?, lengths[i])))
            .collect()
    }

    /// Up to `limit` keys that start with `affix` (end with it, if `suffix`: only once
    /// [build_reverse_keys](Self::build_reverse_keys) has made their table) and that `accepts`, in their order.
    pub fn find_keys(&self, affix: &str, suffix: bool, limit: usize, mut accepts: impl FnMut(&str) -> bool) -> Result<Vec<String>> {
        let Some(table) = self.key_table(suffix)? else {
            return Ok(Vec::new());
        };
        let from = if suffix { reversed(affix) } else { affix.to_string() };
        let from = from.as_bytes();
        let mut out = Vec::new();
        let mut c = table.cursor();
        let mut more = self.checked(c.seek_at_least(from))?;
        while more && c.starts_with(from) && out.len() < limit {
            let key = utf8(c.key());
            let key = if suffix { reversed(&key) } else { key.into_owned() };
            if accepts(&key) {
                out.push(key);
            }
            more = self.checked(c.next())?;
        }
        Ok(out)
    }

    /// The keys with `text` in them, anywhere, in their order: those with its kanji are looked at
    /// ([Self::keys_of_kanji]), else every key, but only where it isn't as the one before it, and
    /// those without it not read as text.
    pub fn find_keys_with(&self, text: &str) -> Result<Vec<String>> {
        let Some(table) = self.key_table(false)? else {
            return Ok(Vec::new());
        };
        let Some((first, others)) = text.as_bytes().split_first() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        let mut c = table.cursor();
        if let Some(keys) = self.keys_of_kanji(text) {
            for i in keys {
                self.checked(c.move_to(i))?;
                if c.contains(text.as_bytes()) {
                    out.push(utf8(c.key()).into_owned());
                }
            }
            return Ok(out);
        }
        // Where `text` ends in the key, where it's there first
        let mut end: Option<usize> = None;
        while self.checked(c.next())? {
            if end.is_none_or(|end| end > c.shared) {
                let from = c.shared.saturating_sub(others.len());
                let new = &c.key()[from..];
                let found = new.iter().enumerate().position(|(i, b)| b == first && new[i + 1..].starts_with(others));
                end = found.map(|i| from + i + text.len());
            }
            if end.is_some() {
                out.push(utf8(c.key()).into_owned());
            }
        }
        Ok(out)
    }

    // ---- Glossaries ----------------------------------------------------------------------------

    /// The glossaries of terms `ids`, by id
    pub fn glossaries(&self, ids: impl IntoIterator<Item = i64>) -> Result<HashMap<i64, String>> {
        let mut out = HashMap::new();
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.closed {
            return Err(Error::Closed(self.name.clone()));
        }
        for id in ids {
            let place = self.checked(usize::try_from(id).ok().and_then(|id| self.glossary_place(id)))?;
            let k = (place & 0xffff_ffff) as usize;
            let block = self.block(&mut cache, (place >> 32) as usize, k)?;
            out.insert(id, utf8(&block.bytes[block.starts[k]..block.starts[k + 1]]).into_owned());
        }
        Ok(out)
    }

    /// Block `index`, inflated at least as far as its glossary `entry`
    fn block<'c>(&self, cache: &'c mut BlockCache, index: usize, entry: usize) -> Result<&'c Block> {
        if let Some(at) = cache.blocks.iter().position(|(i, _)| *i == index) {
            let hit = cache.blocks.remove(at);
            let has = hit.1.has(entry);
            cache.blocks.push(hit);
            if has {
                return Ok(&cache.blocks.last().unwrap().1);
            }
        }
        let block = self.inflate_block(cache, index, entry)?;
        cache.blocks.retain(|(i, _)| *i != index);
        cache.blocks.push((index, block));
        if cache.blocks.len() > BLOCK_CACHE {
            cache.blocks.remove(0);
        }
        Ok(&cache.blocks.last().unwrap().1)
    }

    fn inflate_block(&self, cache: &mut BlockCache, index: usize, entry: usize) -> Result<Block> {
        let broken = || Error::BrokenBlock(index);
        let at = |i: usize| self.block_offsets.get(i).and_then(|&o| self.data_start.checked_add(usize::try_from(o).ok()?));
        let (start, end) = (at(index).ok_or_else(broken)?, at(index + 1).ok_or_else(broken)?);
        let input = self.map.get(start..end).ok_or_else(broken)?;
        // Deflate makes at most 1032 bytes of one: a header saying more is damaged
        let most = input.len().saturating_mul(1032).max(HEADER_INFLATE);
        let BlockCache { inflater, header, .. } = cache;
        inflater.reset(false);
        if let Some(d) = self.bytes(&self.glossary_dictionary) {
            inflater.set_dictionary(d).map_err(|_| broken())?;
        }
        let mut stream = Inflating {
            inflater,
            input,
            at: 0,
            finished: false,
        };
        // The glossaries' lengths come first: from them, how long the block is
        let mut n = stream.inflate(header, 0, HEADER_INFLATE).map_err(|_| broken())?;
        let (starts, mut bytes) = match parse_block_header(&header[..n]) {
            Some(None) => return Err(broken()),
            Some(Some(starts)) => {
                if starts[starts.len() - 1] > most {
                    return Err(broken());
                }
                let mut bytes = vec![0u8; starts[starts.len() - 1]];
                let copied = n.min(bytes.len());
                bytes[..copied].copy_from_slice(&header[..copied]);
                n = copied;
                (starts, bytes)
            }
            None => {
                // A header longer than what was inflated (thousands of tiny glossaries): all of the block
                let mut all = header[..n].to_vec();
                while !stream.finished {
                    all.resize(n + HEADER_INFLATE, 0);
                    n = stream.inflate(&mut all, n, n + HEADER_INFLATE).map_err(|_| broken())?;
                    all.truncate(n);
                }
                let starts = parse_block_header(&all).flatten().ok_or_else(broken)?;
                let length = starts[starts.len() - 1].max(all.len());
                if length > most {
                    return Err(broken());
                }
                all.resize(length, 0);
                (starts, all)
            }
        };
        if entry + 1 >= starts.len() {
            return Err(broken());
        }
        // Then only as far as the glossary asked for
        let until = starts[entry + 1].max(n);
        n = stream.inflate(&mut bytes, n, until).map_err(|_| broken())?;
        Ok(Block {
            bytes,
            starts,
            inflated: n,
        })
    }

    // ---- Meta, kanji, tags, images -------------------------------------------------------------

    fn meta(
        &self,
        cursor: &mut Cursor<'_>,
        filter: &Option<BloomFilter<'_>>,
        key: &str,
        dictionary: &str,
        priority: i32,
        into: &mut Vec<TermMeta>,
    ) -> Option<()> {
        let bytes = key.as_bytes();
        if !may_have(filter, bytes) || !cursor.find(bytes)? {
            return Some(());
        }
        let mut r = cursor.value();
        for _ in 0..r.varint()? {
            let mode = self.strings.get(size(r.varint()?)?)?;
            into.push(meta_codec::decode(key, mode, &mut r, dictionary, priority)?);
        }
        Some(())
    }

    pub fn find_term_meta<S: AsRef<str>>(
        &self,
        expressions: impl IntoIterator<Item = S>,
        dictionary: &str,
        priority: i32,
    ) -> Result<Vec<TermMeta>> {
        let mut out = Vec::new();
        let Some(table) = self.table(&self.term_meta) else { return Ok(out) };
        let filter = self.filter(&self.meta_filter);
        let mut cursor = table.cursor();
        for expression in expressions {
            let expression = expression.as_ref();
            if fits(expression, self.longest_meta_key) {
                self.checked(self.meta(&mut cursor, &filter, expression, dictionary, priority, &mut out))?;
            }
        }
        Ok(out)
    }

    pub fn find_kanji_meta(&self, character: &str, dictionary: &str, priority: i32) -> Result<Vec<TermMeta>> {
        let mut out = Vec::new();
        if let Some(table) = self.table(&self.kanji_meta) {
            self.checked(self.meta(&mut table.cursor(), &None, character, dictionary, priority, &mut out))?;
        }
        Ok(out)
    }

    pub fn find_kanji(&self, character: &str, dictionary: &str) -> Result<Vec<KanjiEntry>> {
        self.checked(self.kanji_of(character, dictionary))
    }

    fn kanji_of(&self, character: &str, dictionary: &str) -> Option<Vec<KanjiEntry>> {
        let Some(table) = self.table(&self.kanji) else { return Some(Vec::new()) };
        let mut cursor = table.cursor();
        if !cursor.find(character.as_bytes())? {
            return Some(Vec::new());
        }
        let mut r = cursor.value();
        (0..r.varint()?)
            .map(|_| {
                let onyomi = r.string()?.into_owned();
                let kunyomi = r.string()?.into_owned();
                let tags = r.string()?.into_owned();
                let meanings = r.string()?.split('\n').filter(|m| !m.is_empty()).map(str::to_string).collect();
                let mut entry = KanjiEntry::new(character, onyomi, kunyomi, tags, meanings);
                entry.dictionary = dictionary.to_string();
                entry.stats = r.string()?.into_owned();
                Some(entry)
            })
            .collect()
    }

    pub fn find_tags<S: AsRef<str>>(&self, names: impl IntoIterator<Item = S>, dictionary: &str) -> Result<Vec<TagInfo>> {
        let tags = self.checked(self.tag_map())?;
        let names: IndexSet<String> = names.into_iter().map(|n| n.as_ref().to_string()).collect();
        Ok(names
            .iter()
            .flat_map(|n| tags.get(n).into_iter().flatten())
            .map(|t| TagInfo {
                dictionary: dictionary.to_string(),
                ..t.clone()
            })
            .collect())
    }

    /// How many of its terms have a name's tag (category "name", as JMnedict's fem, surname,
    /// place), as a share of `sample` terms spread over it (`DictionaryKind::detect`; Kotlin's default 200).
    pub fn name_share(&self, sample: usize) -> f64 {
        let Some(tags) = self.tag_map() else { return 0.0 };
        let names: HashSet<&str> = tags
            .values()
            .flatten()
            .filter(|t| t.category == "name")
            .map(|t| t.name.as_str())
            .collect();
        if names.is_empty() || self.term_count == 0 {
            return 0.0;
        }
        let n = sample.min(self.term_count);
        let named = (0..n)
            .filter(|&i| {
                self.term(i * self.term_count / n, "", 0)
                    .is_some_and(|term| term.definition_tags.split(' ').any(|t| names.contains(t)))
            })
            .count();
        named as f64 / n as f64
    }

    /// Its index.json's field `key` (org.json's optString), if it has an index that is a JSON object
    fn index_field(&self, key: &str) -> Option<String> {
        let index = self.base_facts.index.as_deref()?;
        match serde_json::from_str::<Value>(index) {
            Ok(v @ Value::Object(_)) => Some(crate::org_json::opt_string(&v, key)),
            _ => None,
        }
    }

    /// Its index.json's description, if it has one
    pub fn description(&self) -> String {
        self.index_field("description").unwrap_or_default()
    }

    pub fn find_media(&self, path: &str) -> Result<Option<DictionaryMedia>> {
        self.checked(self.media_of(path))
    }

    fn media_of(&self, path: &str) -> Option<Option<DictionaryMedia>> {
        let Some(table) = self.table(&self.media) else { return Some(None) };
        let mut cursor = table.cursor();
        if !cursor.find(path.as_bytes())? {
            return Some(None);
        }
        let mut r = cursor.value();
        let media_type = r.string()?.into_owned();
        let width = r.varint()?;
        let height = r.varint()?;
        let offset = usize::try_from(r.varlong()?).ok()?;
        let length = size(r.varint()?)?;
        let map = Arc::clone(&self.map);
        let start = self.data_start.checked_add(offset)?;
        let end = start.checked_add(length)?;
        Some(Some(DictionaryMedia::new(path, media_type, width, height, move || {
            map.get(start..end)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "The file ends early"))
        })))
    }

    // ---- Search by meaning ---------------------------------------------------------------------

    /// Whether its terms can be found by the words of their definitions ([find_terms_by_meaning](Self::find_terms_by_meaning))
    pub fn has_meanings(&self) -> bool {
        self.meanings.is_some()
    }

    /// The language its definitions are in, as its index.json says (targetLanguage), if it does
    pub fn target_language(&self) -> Option<String> {
        self.index_field("targetLanguage").filter(|l| !l.trim().is_empty())
    }

    /// How many terms' definitions have `word` (`meanings::words`), for telling common spellings from mistyped ones
    pub fn meaning_word_count(&self, word: &str) -> Result<i32> {
        let Some(table) = self.table(&self.meanings) else { return Ok(0) };
        let mut cursor = table.cursor();
        self.checked(match cursor.find(word.as_bytes()) {
            Some(true) => cursor.value().varint(),
            Some(false) => Some(0),
            None => None,
        })
    }

    /// Whether a term's expression or reading is `form`
    pub fn has_form(&self, form: &str) -> Result<bool> {
        let Some(keys) = self.table(&self.keys) else { return Ok(false) };
        if form.chars().count() as i64 > self.longest_term_key {
            return Ok(false);
        }
        let bytes = form.as_bytes();
        if !may_have(&self.filter(&self.key_filter), bytes) {
            return Ok(false);
        }
        self.checked(keys.cursor().find(bytes))
    }

    /// Up to `limit` terms whose definitions have all of `words` (`meanings::words`), the last as
    /// the start of a word too if `prefix` and it's long enough; each with how well they fit,
    /// lower fitting better: the definition's words' count and place ([meanings]), what was
    /// the start of a word after what was a word. The best first, then in the order they came.
    pub fn find_terms_by_meaning<S: AsRef<str>>(
        &self,
        words: &[S],
        prefix: bool,
        limit: usize,
        dictionary: &str,
        priority: i32,
    ) -> Result<Vec<(TermEntry, i32)>> {
        self.checked(self.terms_of_meaning(words, prefix, limit, dictionary, priority))
    }

    fn terms_of_meaning<S: AsRef<str>>(&self, words: &[S], prefix: bool, limit: usize, dictionary: &str, priority: i32) -> Option<Vec<(TermEntry, i32)>> {
        let Some(table) = self.table(&self.meanings) else {
            return Some(Vec::new());
        };
        if words.is_empty() {
            return Some(Vec::new());
        }
        let mut c = table.cursor();
        // The terms with every word so far, by number, each as well as its worst fitting word fits
        let mut ids: Vec<u32> = Vec::new();
        let mut fits: Vec<u32> = Vec::new();
        let mut pairs: Vec<u64> = Vec::with_capacity(64);
        let collect = |c: &Cursor<'_>, extra: u32, pairs: &mut Vec<u64>| -> Option<()> {
            let mut r = c.value();
            let mut id = 0i32;
            for _ in 0..r.varint()? {
                id = id.wrapping_add(r.varint()?);
                pairs.push(((id as u32 as u64) << 16) | u64::from(r.byte()? + extra));
            }
            Some(())
        };
        for (i, word) in words.iter().enumerate() {
            let bytes = word.as_ref().as_bytes();
            // This word's terms as (term, fit), each its best fit
            pairs.clear();
            if prefix && i == words.len() - 1 && bytes.len() >= SHORTEST_PREFIX {
                let mut more = c.seek_at_least(bytes)?;
                let mut keys = 0;
                while more && c.starts_with(bytes) && keys < MOST_PREFIXED {
                    keys += 1;
                    collect(&c, if c.key().len() == bytes.len() { 0 } else { PREFIXED }, &mut pairs)?;
                    more = c.next()?;
                }
                pairs.sort();
            } else if c.find(bytes)? {
                collect(&c, 0, &mut pairs)?; // in their order already, each once
            }
            pairs.dedup_by(|later, kept| *later >> 16 == *kept >> 16);
            if i == 0 {
                ids = pairs.iter().map(|p| (p >> 16) as u32).collect();
                fits = pairs.iter().map(|p| (p & 0xffff) as u32).collect();
            } else {
                // Both sorted by term: the terms of both
                let (mut a, mut b, mut both) = (0, 0, 0);
                while a < ids.len() && b < pairs.len() {
                    let term = (pairs[b] >> 16) as u32;
                    match ids[a].cmp(&term) {
                        Ordering::Less => a += 1,
                        Ordering::Greater => b += 1,
                        Ordering::Equal => {
                            ids[both] = term;
                            fits[both] = fits[a].max((pairs[b] & 0xffff) as u32);
                            both += 1;
                            a += 1;
                            b += 1;
                        }
                    }
                }
                ids.truncate(both);
                fits.truncate(both);
            }
            if ids.is_empty() {
                return Some(Vec::new());
            }
        }
        // The best fitting: those fitting as well as the `limit`th or better, then in the order they came
        let mut counts = [0usize; FITS];
        for &f in &fits {
            counts[(f as usize).min(FITS - 1)] += 1;
        }
        let mut worst = FITS - 1;
        let mut taken = 0;
        for (f, &count) in counts.iter().enumerate() {
            taken += count;
            if taken >= limit {
                worst = f;
                break;
            }
        }
        let kept: Vec<usize> = (0..ids.len()).filter(|&j| fits[j] as usize <= worst).collect();
        let places: Vec<u64> = kept.iter().map(|&j| self.glossary_place(ids[j] as usize)).collect::<Option<_>>()?;
        let order = sorted_indices(kept.len(), |a, b| fits[kept[a]].cmp(&fits[kept[b]]).then(places[a].cmp(&places[b])));
        order
            .into_iter()
            .take(limit)
            .map(|i| Some((self.term(ids[kept[i]] as usize, dictionary, priority)?, fits[kept[i]] as i32)))
            .collect()
    }

    // ---- Suffix search -------------------------------------------------------------------------

    fn reverse_keys(&self) -> Result<Option<SortedTable<'_>>> {
        if self.reverse.get().is_none() {
            let _lock = self.reverse_lock.lock().unwrap_or_else(|e| e.into_inner());
            if self.reverse.get().is_none() {
                if !self.reverse_file.exists() {
                    return Ok(None);
                }
                let mut f = File::open(&self.reverse_file)?;
                let name = file_name(&self.reverse_file);
                let &(offset, length) = read_header(&mut f, &name)?
                    .get(&REVERSE_KEYS)
                    .ok_or_else(|| Error::Invalid(format!("{name} has no keys")))?;
                let map = map_file(&f)?;
                if offset.checked_add(length).is_none_or(|end| end > map.len() as u64) {
                    return Err(Error::Invalid(format!("{name} is cut short")));
                }
                let range = offset as usize..(offset + length) as usize;
                if SortedTable::new(&map[range.clone()]).is_none() {
                    return Err(Error::Damaged(name));
                }
                let _ = self.reverse.set((map, range));
            }
        }
        let (map, range) = self.reverse.get().unwrap();
        Ok(SortedTable::new(&map[range.clone()]))
    }

    pub fn has_reverse_keys(&self) -> bool {
        self.reverse_file.exists()
    }

    /// Writes the ".rev" file: every key spelled backwards, sorted, with its terms.
    pub fn build_reverse_keys(&self) -> Result<()> {
        let _lock = self.reverse_lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.has_reverse_keys() {
            return Ok(());
        }
        let Some(keys) = self.table(&self.keys) else { return Ok(()) };
        let writing = beside(&self.reverse_file, "writing");
        let mut sorter = ExternalSorter::new(beside(&self.reverse_file, "sort"), SORT_MEMORY);
        let mut c = keys.cursor();
        let mut more = self.checked(c.seek(0))?;
        while more {
            let key = reversed(&utf8(c.key()));
            sorter.add(key.as_bytes(), c.index, c.value_bytes())?;
            more = self.checked(c.next())?;
        }
        let mut b = FileBuilder::new(&writing)?;
        let mut table = TableWriter::new(beside(&writing, "table"))?;
        sorter.for_each_sorted(|e| table.add(e.key, e.value))?;
        table.finish(&mut b, REVERSE_KEYS)?;
        b.finish()?;
        fs::rename(&writing, &self.reverse_file)
            .map_err(|e| io::Error::new(e.kind(), format!("Couldn't move {} into place", file_name(&self.reverse_file))))?;
        Ok(())
    }

    // ---- Words with a kanji ----------------------------------------------------------------------

    /// The ".kanji" file's section ([KANJI_KEYS]); None until it's made, or if it isn't this
    /// dictionary's keys'
    fn kanji_keys(&self) -> Option<&[u8]> {
        if self.kanji_keys.get().is_none() {
            let count = self.table(&self.keys)?.count;
            let mut f = File::open(&self.kanji_file).ok()?;
            let &(offset, length) = read_header(&mut f, &file_name(&self.kanji_file)).ok()?.get(&KANJI_KEYS)?;
            let map = map_file(&f).ok()?;
            let range = usize::try_from(offset).ok()?..usize::try_from(offset.checked_add(length)?).ok()?;
            let section = map.get(range.clone())?;
            let kanji = size(int_in(section, 4)?)?;
            if i64::from(int_in(section, 0)?) != count || kanji.checked_mul(12)?.checked_add(8)? > section.len() {
                return None;
            }
            let _ = self.kanji_keys.set((map, range));
        }
        self.kanji_keys.get().map(|(map, range)| &map[range.clone()])
    }

    /// The keys with `text`'s kanji, of those the one with the fewest, by their numbers, in order:
    /// all keys with `text` are among them. None if it has no kanji, or if every key is to be
    /// looked at as it isn't known ([build_kanji_keys](Self::build_kanji_keys) hasn't run).
    fn keys_of_kanji(&self, text: &str) -> Option<Vec<i64>> {
        if !text.chars().any(japanese::is_kanji) {
            return None;
        }
        let section = self.kanji_keys()?;
        let count = i64::from(int_in(section, 0)?);
        let kanji = size(int_in(section, 4)?)?;
        let lists = section.get(8 + 12 * kanji..)?;
        let mut fewest: Option<&[u8]> = None;
        for c in text.chars().filter(|&c| japanese::is_kanji(c)) {
            let (mut lo, mut hi) = (0, kanji);
            while lo < hi {
                let mid = (lo + hi) / 2;
                if int_in(section, 8 + 12 * mid)? < c as i32 {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            if lo == kanji || int_in(section, 8 + 12 * lo)? != c as i32 {
                return Some(Vec::new());
            }
            let list = lists.get(size(int_in(section, 12 + 12 * lo)?)?..size(int_in(section, 16 + 12 * lo)?)?)?;
            if fewest.is_none_or(|f| list.len() < f.len()) {
                fewest = Some(list);
            }
        }
        let mut r = CheckedReader::new(fewest?, 0);
        let mut keys = Vec::with_capacity(r.buf.len());
        let mut last = -1i64;
        while r.pos < r.buf.len() {
            let step = i64::from(r.varint()?);
            last += step;
            if step <= 0 || last >= count {
                return None;
            }
            keys.push(last);
        }
        Some(keys)
    }

    pub fn has_kanji_keys(&self) -> bool {
        self.kanji_keys().is_some()
    }

    /// Writes the ".kanji" file, if it isn't there or isn't right: which keys each kanji is in.
    pub fn build_kanji_keys(&self) -> Result<()> {
        let _lock = self.kanji_lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.has_kanji_keys() {
            return Ok(());
        }
        let Some(keys) = self.table(&self.keys) else { return Ok(()) };
        // Each kanji's keys so far, as they're written, and the last of them
        let mut lists: HashMap<char, (i64, Vec<u8>)> = HashMap::new();
        let mut c = keys.cursor();
        while self.checked(c.next())? {
            for kanji in utf8(c.key()).chars().filter(|&k| japanese::is_kanji(k)) {
                let (last, list) = lists.entry(kanji).or_insert((-1, Vec::new()));
                if *last != c.index {
                    list.put_varint((c.index - *last) as i32);
                    *last = c.index;
                }
            }
        }
        let mut lists: Vec<(char, Vec<u8>)> = lists.into_iter().map(|(kanji, (_, list))| (kanji, list)).collect();
        lists.sort_unstable_by_key(|(kanji, _)| *kanji);
        let mut head = Vec::with_capacity(8 + 12 * lists.len());
        head.put_int(keys.count as i32);
        head.put_int(lists.len() as i32);
        let mut end = 0;
        for (kanji, list) in &lists {
            head.put_int(*kanji as i32);
            head.put_int(end);
            end += list.len() as i32;
            head.put_int(end);
        }
        let writing = beside(&self.kanji_file, "writing");
        let mut b = FileBuilder::new(&writing)?;
        b.section(KANJI_KEYS, |b| {
            b.write(&head)?;
            lists.iter().try_for_each(|(_, list)| b.write(list))
        })?;
        b.finish()?;
        fs::rename(&writing, &self.kanji_file)
            .map_err(|e| io::Error::new(e.kind(), format!("Couldn't move {} into place", file_name(&self.kanji_file))))?;
        Ok(())
    }

    // ---- Export --------------------------------------------------------------------------------

    /// The sections an export keeps, in their order in the file
    fn portable_sections(&self) -> Vec<(i32, (u64, u64))> {
        let mut kept: Vec<(i32, (u64, u64))> = self
            .sections
            .iter()
            .filter(|(id, _)| **id != KEYS && **id != KEY_FILTER)
            .map(|(id, r)| (*id, *r))
            .collect();
        kept.sort_by_key(|(_, r)| r.0);
        kept
    }

    /// How long [write_portable](Self::write_portable) writes
    pub fn portable_size(&self) -> u64 {
        HEADER_SIZE as u64 + self.portable_sections().iter().map(|(_, r)| r.1).sum::<u64>()
    }

    /// Writes this dictionary for export to `out`: the file without what [restore] can make again (the keys and their filter)
    pub fn write_portable(&self, out: &mut impl Write) -> io::Result<()> {
        let kept = self.portable_sections();
        let mut header = Vec::with_capacity(HEADER_SIZE);
        header.extend_from_slice(MAGIC);
        header.put_int(FORMAT);
        header.put_int(kept.len() as i32 + 1);
        let mut at = HEADER_SIZE as u64;
        for (id, (_, length)) in &kept {
            header.put_int(*id);
            header.put_long(at as i64);
            header.put_long(*length as i64);
            at += length;
        }
        header.put_int(PORTABLE);
        header.put_long(at as i64);
        header.put_long(0);
        header.resize(HEADER_SIZE, 0);
        out.write_all(&header)?;
        for (_, (offset, length)) in &kept {
            out.write_all(&self.map[*offset as usize..(*offset + *length) as usize])?;
        }
        Ok(())
    }

    /// Once closed (its dictionary deleted), lookups of glossaries still running get [Error::Closed].
    /// The mapping itself stays until the file is dropped, so nothing still reading it fails.
    pub fn close(&self) {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
    }
}

/// An inflater going through one block's deflated bytes
struct Inflating<'a> {
    inflater: &'a mut Decompress,
    input: &'a [u8],
    at: usize,
    finished: bool,
}

impl Inflating<'_> {
    /// Inflates into `into` from `from` up to `until` (or the block's end); how far it got
    fn inflate(&mut self, into: &mut [u8], from: usize, until: usize) -> std::result::Result<usize, ()> {
        let mut n = from;
        let until = until.min(into.len());
        while n < until && !self.finished {
            let (before_in, before_out) = (self.inflater.total_in(), self.inflater.total_out());
            let status = self
                .inflater
                .decompress(&self.input[self.at..], &mut into[n..until], FlushDecompress::None)
                .map_err(|_| ())?;
            let consumed = (self.inflater.total_in() - before_in) as usize;
            let produced = (self.inflater.total_out() - before_out) as usize;
            self.at += consumed;
            n += produced;
            if status == Status::StreamEnd {
                self.finished = true;
            } else if consumed == 0 && produced == 0 {
                return Err(());
            }
        }
        Ok(n)
    }
}

/// Where each glossary of a block starts (and the last ends), from its header in `bytes`; None if
/// `bytes` ends inside the header, Some(None) if the header is damaged (a negative length)
fn parse_block_header(bytes: &[u8]) -> Option<Option<Vec<usize>>> {
    let mut r = CheckedReader::new(bytes, 0);
    let Some(count) = size(r.varint()?) else { return Some(None) };
    let mut starts: Vec<usize> = Vec::with_capacity(count.min(bytes.len()) + 1);
    starts.push(0);
    for _ in 0..count {
        let Some(length) = size(r.varint()?) else { return Some(None) };
        let Some(end) = starts[starts.len() - 1].checked_add(length) else { return Some(None) };
        starts.push(end);
    }
    Some(starts.into_iter().map(|s| s.checked_add(r.pos)).collect())
}

/// Reads varints and strings of a file's bytes at `pos` of `buf`: None for what would be read
/// past its end (a damaged or cut file)
struct CheckedReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> CheckedReader<'a> {
    fn new(buf: &'a [u8], pos: usize) -> Self {
        CheckedReader { buf, pos }
    }

    fn byte(&mut self) -> Option<u32> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(u32::from(b))
    }

    fn varint(&mut self) -> Option<i32> {
        self.varlong().map(|v| v as i32)
    }

    fn varlong(&mut self) -> Option<i64> {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let b = *self.buf.get(self.pos)?;
            self.pos += 1;
            result |= u64::from(b & 0x7f).wrapping_shl(shift);
            if b & 0x80 == 0 {
                return Some(result as i64);
            }
            shift = shift.saturating_add(7);
        }
    }

    fn zigzag(&mut self) -> Option<i64> {
        let v = self.varlong()? as u64;
        Some(((v >> 1) as i64) ^ -((v & 1) as i64))
    }

    /// The next `length` bytes
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let bytes = self.buf.get(self.pos..self.pos.checked_add(length)?)?;
        self.pos += length;
        Some(bytes)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = size(self.varint()?)?;
        self.take(length)
    }

    fn string(&mut self) -> Option<Cow<'a, str>> {
        self.bytes().map(utf8)
    }
}

/// Whether `filter` says `key` may be there, or there's no filter
fn may_have(filter: &Option<BloomFilter<'_>>, key: &[u8]) -> bool {
    filter.as_ref().is_none_or(|f| f.might_contain(key))
}

/// A section of sorted keys, each with a value. Its count, the restart interval, the number of
/// restarts and where each starts; then the entries: how many bytes the key shares with the one
/// before (none at a restart), the rest of it, and the value, each after its length.
#[derive(Clone, Copy)]
struct SortedTable<'a> {
    buffer: &'a [u8],
    count: i64,
    interval: i64,
    restarts: i64,
    entries: usize,
}

impl<'a> SortedTable<'a> {
    /// The table in `buffer`; None if its header doesn't fit it or says what can't be
    fn new(buffer: &'a [u8]) -> Option<Self> {
        let count = i64::from(int_in(buffer, 0)?);
        let interval = i64::from(int_in(buffer, 4)?);
        let restarts = i64::from(int_in(buffer, 8)?);
        // A restart every `interval` entries
        if count < 0 || interval <= 0 || restarts < (count + interval - 1) / interval {
            return None;
        }
        let entries = 12 + 4 * restarts as usize;
        if entries > buffer.len() {
            return None;
        }
        Some(SortedTable { buffer, count, interval, restarts, entries })
    }

    /// Where restart `r` (one of the table's) starts
    fn restart(&self, r: i64) -> Option<usize> {
        self.entries.checked_add(size(int_in(self.buffer, 12 + 4 * r as usize)?)?)
    }

    /// The first key of restart `r` against `key`, as unsigned bytes
    fn compare_restart(&self, r: i64, key: &[u8]) -> Option<Ordering> {
        let mut reader = CheckedReader::new(self.buffer, self.restart(r)?);
        reader.varint()?; // shares nothing
        Some(reader.bytes()?.cmp(key))
    }

    /// The last restart whose key is `key` or before it, or -1
    fn restart_for(&self, key: &[u8]) -> Option<i64> {
        let mut lo = -1i64;
        let mut hi = self.restarts - 1;
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if self.compare_restart(mid, key)?.is_le() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        Some(lo)
    }

    fn cursor(self) -> Cursor<'a> {
        Cursor {
            table: self,
            index: -1,
            key: Vec::with_capacity(64),
            shared: 0,
            position: 0,
            value_position: 0,
        }
    }
}

/// Goes through a table's entries; [key](Cursor::key) is the current one's key. Its moves are
/// None where the table's bytes don't read as written.
struct Cursor<'a> {
    table: SortedTable<'a>,
    index: i64,
    key: Vec<u8>,
    /// How many bytes the key shares with the one before it
    shared: usize,
    position: usize,
    value_position: usize,
}

impl<'a> Cursor<'a> {
    fn key(&self) -> &[u8] {
        &self.key
    }

    /// To the start of restart `r`, before its first entry
    fn go_to_restart(&mut self, r: i64) -> Option<()> {
        self.index = r * self.table.interval - 1;
        self.position = self.table.restart(r)?;
        Some(())
    }

    fn next(&mut self) -> Option<bool> {
        if self.index + 1 >= self.table.count {
            self.index = self.table.count;
            return Some(false);
        }
        self.index += 1;
        if self.index % self.table.interval == 0 {
            self.position = self.table.restart(self.index / self.table.interval)?;
        }
        let mut r = CheckedReader::new(self.table.buffer, self.position);
        let shared = size(r.varint()?)?;
        if shared > self.key.len() {
            return None;
        }
        let rest = size(r.varint()?)?;
        let rest = r.take(rest)?;
        self.key.truncate(shared);
        self.shared = shared;
        self.key.extend_from_slice(rest);
        let value_length = size(r.varint()?)?;
        self.value_position = r.pos;
        r.take(value_length)?;
        self.position = r.pos;
        Some(true)
    }

    /// To entry `i`
    fn seek(&mut self, i: i64) -> Option<bool> {
        if !(0..self.table.count).contains(&i) {
            return Some(false);
        }
        self.go_to_restart(i / self.table.interval)?;
        while self.index < i {
            self.next()?;
        }
        Some(true)
    }

    /// To entry `i`, one after the current one: on from there if it's near
    fn move_to(&mut self, i: i64) -> Option<()> {
        if self.index < 0 || i / self.table.interval != self.index / self.table.interval {
            return self.seek(i)?.then_some(());
        }
        while self.index < i {
            self.next()?;
        }
        Some(())
    }

    /// To `target`'s entry, if there is one
    fn find(&mut self, target: &[u8]) -> Option<bool> {
        let r = self.table.restart_for(target)?;
        if r < 0 {
            return Some(false);
        }
        self.go_to_restart(r)?;
        let end = self.table.count.min((r + 1) * self.table.interval);
        while self.index + 1 < end {
            self.next()?;
            match self.key.as_slice().cmp(target) {
                Ordering::Equal => return Some(true),
                Ordering::Greater => return Some(false),
                Ordering::Less => {}
            }
        }
        Some(false)
    }

    /// To the first entry at or after `target`; false if there's none
    fn seek_at_least(&mut self, target: &[u8]) -> Option<bool> {
        self.go_to_restart(self.table.restart_for(target)?.max(0))?;
        while self.next()? {
            if self.key.as_slice() >= target {
                return Some(true);
            }
        }
        Some(false)
    }

    fn starts_with(&self, prefix: &[u8]) -> bool {
        self.key.starts_with(prefix)
    }

    /// Whether the key has `bytes` in it, anywhere
    fn contains(&self, bytes: &[u8]) -> bool {
        bytes.is_empty() || self.key.windows(bytes.len()).any(|w| w == bytes)
    }

    /// The key's length in code points
    fn code_points(&self) -> usize {
        self.key.iter().filter(|&&b| b & 0xc0 != 0x80).count()
    }

    fn value(&self) -> CheckedReader<'a> {
        CheckedReader::new(self.table.buffer, self.value_position)
    }

    /// The current entry's value ([next](Cursor::next) found it within the table)
    fn value_bytes(&self) -> &'a [u8] {
        &self.table.buffer[self.value_position..self.position]
    }
}

/// A Bloom filter section: how many hashes, how many bits, then the bits
struct BloomFilter<'a> {
    buffer: &'a [u8],
    hashes: i32,
    bits: u64,
}

impl<'a> BloomFilter<'a> {
    /// The filter in `buffer`; None if its bits don't fit it, or it has none or too many hashes
    fn new(buffer: &'a [u8]) -> Option<Self> {
        let hashes = int_in(buffer, 0)?;
        let bits = long_in(buffer, 4)? as u64;
        let words = usize::try_from(bits.div_ceil(64)).ok()?;
        if bits == 0 || !(0..=64).contains(&hashes) || words.checked_mul(8)?.checked_add(12)? > buffer.len() {
            return None;
        }
        Some(BloomFilter { buffer, hashes, bits })
    }

    fn might_contain(&self, key: &[u8]) -> bool {
        let h = hash(key);
        (0..self.hashes).all(|i| {
            let bit = bloom_bit(h, i, self.bits);
            long_in(self.buffer, 12 + 8 * (bit >> 6) as usize).is_some_and(|word| word as u64 & (1u64 << (bit & 63)) != 0)
        })
    }
}

/// Reads varints and strings at `pos` of `buf`, bytes this process wrote ([CheckedReader] reads a file's)
struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8], pos: usize) -> Self {
        Reader { buf, pos }
    }

    fn byte(&mut self) -> u32 {
        let b = self.buf[self.pos];
        self.pos += 1;
        u32::from(b)
    }

    fn varint(&mut self) -> i32 {
        self.varlong() as i32
    }

    fn varlong(&mut self) -> i64 {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let b = self.buf[self.pos];
            self.pos += 1;
            result |= u64::from(b & 0x7f).wrapping_shl(shift);
            if b & 0x80 == 0 {
                return result as i64;
            }
            shift += 7;
        }
    }

    fn zigzag(&mut self) -> i64 {
        let v = self.varlong() as u64;
        ((v >> 1) as i64) ^ -((v & 1) as i64)
    }

    fn bytes(&mut self) -> &'a [u8] {
        let length = self.varint() as usize;
        let bytes = &self.buf[self.pos..self.pos + length];
        self.pos += length;
        bytes
    }

    fn string(&mut self) -> Cow<'a, str> {
        utf8(self.bytes())
    }
}

/// Little-endian numbers, varints and strings appended to bytes, as the Kotlin's `Bytes`
trait Put {
    fn put_int(&mut self, v: i32);
    fn put_long(&mut self, v: i64);
    fn put_varlong(&mut self, v: u64);
    fn put_varint(&mut self, v: i32) {
        self.put_varlong(v as u32 as u64);
    }
    fn put_zigzag(&mut self, v: i64) {
        self.put_varlong(((v << 1) ^ (v >> 63)) as u64);
    }
    fn put_bytes(&mut self, b: &[u8]);
    fn put_string(&mut self, s: &str) {
        self.put_varint(s.len() as i32);
        self.put_bytes(s.as_bytes());
    }
}

impl Put for Vec<u8> {
    fn put_int(&mut self, v: i32) {
        self.extend_from_slice(&v.to_le_bytes());
    }
    fn put_long(&mut self, v: i64) {
        self.extend_from_slice(&v.to_le_bytes());
    }
    fn put_varlong(&mut self, v: u64) {
        let mut rest = v;
        while rest & !0x7f != 0 {
            self.push(((rest & 0x7f) | 0x80) as u8);
            rest >>= 7;
        }
        self.push(rest as u8);
    }
    fn put_bytes(&mut self, b: &[u8]) {
        self.extend_from_slice(b);
    }
}

/// Term meta values kept as what they are where Yomitan's shapes allow it: a frequency as a
/// number, or a value and the text to show, either of them for a reading; a pitch accent as
/// its reading and positions, with its nasal and devoiced morae. Each row is checked to read
/// back as the same JSON value; one that doesn't, or of another shape, is kept as its JSON.
mod meta_codec {
    use super::*;
    use crate::org_json::quote;
    use crate::dictionary::yomitan::MetaData;

    const RAW: u32 = 0;
    const NUMBER: u32 = 1;
    const VALUE_AND_DISPLAY: u32 = 2;
    const PITCH: u32 = 3;

    /// A frequency inside {reading, frequency}
    const FOR_READING: u32 = 0x10;

    /// The reading is the expression, so it isn't written
    const READING_IS_EXPRESSION: u32 = 0x20;

    /// `data`'s value as stored: typed if it reads back the same, else its JSON
    pub(super) fn encode(expression: &str, mode: &str, data: &str) -> Vec<u8> {
        if let Ok(Value::Array(array)) = serde_json::from_str::<Value>(data)
            && let Some(typed) = typed(expression, mode, &array)
            && let Some(back) = decode(expression, mode, &mut CheckedReader::new(&typed, 0), "", 0)
            && let Ok(back) = serde_json::from_str::<Value>(&back.data)
            && same(&back, &Value::Array(array))
        {
            return typed;
        }
        let mut out = vec![RAW as u8];
        out.put_string(data);
        out
    }

    /// org.json's Integer, or a Long within an int's range
    fn int(value: &Value) -> Option<i32> {
        match value {
            Value::Number(n) => n.as_i64().and_then(|v| i32::try_from(v).ok()),
            _ => None,
        }
    }

    fn ints(value: &Value) -> Option<Vec<i32>> {
        match value {
            Value::Array(a) => a.iter().map(int).collect(),
            _ => None,
        }
    }

    fn has_keys(o: &Map<String, Value>, keys: &[&str]) -> bool {
        o.len() == keys.len() && keys.iter().all(|k| o.contains_key(*k))
    }

    fn reading(out: &mut Vec<u8>, tag: u32, reading: &str, expression: &str) {
        if reading == expression {
            out.push((tag | READING_IS_EXPRESSION) as u8);
        } else {
            out.push(tag as u8);
            out.put_string(reading);
        }
    }

    fn typed(expression: &str, mode: &str, array: &[Value]) -> Option<Vec<u8>> {
        if array.len() != 1 {
            return None;
        }
        let mut value = &array[0];
        match mode {
            "freq" => {
                let mut for_reading: Option<&str> = None;
                if let Value::Object(o) = value
                    && has_keys(o, &["reading", "frequency"])
                {
                    for_reading = Some(o["reading"].as_str()?);
                    value = &o["frequency"];
                }
                let wrapped = if for_reading.is_some() { FOR_READING } else { 0 };
                let mut out = Vec::new();
                if let Some(number) = int(value) {
                    match for_reading {
                        Some(r) => reading(&mut out, NUMBER | wrapped, r, expression),
                        None => out.push(NUMBER as u8),
                    }
                    out.put_zigzag(i64::from(number));
                    return Some(out);
                }
                if let Value::Object(o) = value
                    && has_keys(o, &["value", "displayValue"])
                {
                    let v = int(&o["value"])?;
                    let display = o["displayValue"].as_str()?;
                    match for_reading {
                        Some(r) => reading(&mut out, VALUE_AND_DISPLAY | wrapped, r, expression),
                        None => out.push(VALUE_AND_DISPLAY as u8),
                    }
                    out.put_zigzag(i64::from(v));
                    out.put_string(display);
                    return Some(out);
                }
                None
            }
            "pitch" => {
                let Value::Object(o) = value else { return None };
                if !has_keys(o, &["reading", "pitches"]) {
                    return None;
                }
                let for_reading = o["reading"].as_str()?;
                let Value::Array(pitches) = &o["pitches"] else { return None };
                let mut out = Vec::new();
                reading(&mut out, PITCH, for_reading, expression);
                out.put_varint(pitches.len() as i32);
                for pitch in pitches {
                    let Value::Object(pitch) = pitch else { return None };
                    if !pitch.keys().all(|k| k == "position" || k == "nasal" || k == "devoice") {
                        return None;
                    }
                    let position = pitch.get("position").and_then(int)?;
                    let nasal = match pitch.get("nasal") {
                        Some(v) => Some(ints(v)?),
                        None => None,
                    };
                    let devoice = match pitch.get("devoice") {
                        Some(v) => Some(ints(v)?),
                        None => None,
                    };
                    out.push(u8::from(nasal.is_some()) | (u8::from(devoice.is_some()) << 1));
                    out.put_zigzag(i64::from(position));
                    for list in [nasal, devoice].into_iter().flatten() {
                        out.put_varint(list.len() as i32);
                        for p in list {
                            out.put_zigzag(i64::from(p));
                        }
                    }
                }
                Some(out)
            }
            _ => None,
        }
    }

    /// The row at `r`: its JSON, and what it is if it's typed
    pub(super) fn decode(expression: &str, mode: &str, r: &mut CheckedReader<'_>, dictionary: &str, priority: i32) -> Option<TermMeta> {
        let meta = |data: String, parsed: Option<MetaData>| TermMeta {
            expression: expression.to_string(),
            mode: mode.to_string(),
            data,
            dictionary: dictionary.to_string(),
            priority,
            parsed,
        };
        let tag = r.byte()?;
        if tag == RAW {
            return Some(meta(r.string()?.into_owned(), None));
        }
        let kind = tag & 0x0f;
        let reading: Option<String> = if tag & READING_IS_EXPRESSION != 0 {
            Some(expression.to_string())
        } else if tag & FOR_READING != 0 || kind == PITCH {
            Some(r.string()?.into_owned())
        } else {
            None
        };
        let mut json = String::from("[");
        let parsed = match kind {
            NUMBER | VALUE_AND_DISPLAY => {
                let value = r.zigzag()? as i32;
                let display = if kind == VALUE_AND_DISPLAY { Some(r.string()?.into_owned()) } else { None };
                let inner = match &display {
                    None => value.to_string(),
                    Some(d) => format!("{{\"value\":{value},\"displayValue\":{}}}", quote(d)),
                };
                match &reading {
                    Some(reading) => json.push_str(&format!("{{\"reading\":{},\"frequency\":{inner}}}", quote(reading))),
                    None => json.push_str(&inner),
                }
                MetaData::Frequency { reading, value, display }
            }
            PITCH => {
                let reading = reading.unwrap_or_default();
                json.push_str(&format!("{{\"reading\":{},\"pitches\":[", quote(&reading)));
                let mut positions = Vec::new();
                for i in 0..r.varint()? {
                    let flags = r.byte()?;
                    let position = r.zigzag()? as i32;
                    positions.push(position);
                    if i > 0 {
                        json.push(',');
                    }
                    json.push_str(&format!("{{\"position\":{position}"));
                    for (bit, name) in [(1, "nasal"), (2, "devoice")] {
                        if flags & bit == 0 {
                            continue;
                        }
                        json.push_str(&format!(",\"{name}\":["));
                        for k in 0..r.varint()? {
                            if k > 0 {
                                json.push(',');
                            }
                            json.push_str(&r.zigzag()?.to_string());
                        }
                        json.push(']');
                    }
                    json.push('}');
                }
                json.push_str("]}");
                MetaData::Pitch { reading, positions }
            }
            // Not a row's type: damaged
            _ => return None,
        };
        json.push(']');
        Some(meta(json, Some(parsed)))
    }

    /// Whether two JSON values are the same: the same keys and values, numbers of the same kind
    fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w)),
            (Value::Number(x), Value::Number(y)) => {
                if int(a).is_some() || int(b).is_some() {
                    int(a) == int(b)
                } else {
                    x.to_string() == y.to_string()
                }
            }
            _ => a == b,
        }
    }
}

// ---- Writing -----------------------------------------------------------------------------------

/// `path` with ".`suffix`" after it
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".");
    p.push(suffix);
    PathBuf::from(p)
}

/// Writes a file of sections: the header's room first, then the sections, then the header.
struct FileBuilder {
    path: PathBuf,
    out: Option<BufWriter<File>>,
    position: u64,
    sections: Vec<(i32, u64, u64)>,
    finished: bool,
}

impl FileBuilder {
    fn new(path: &Path) -> io::Result<FileBuilder> {
        let _ = fs::remove_file(path);
        let mut b = FileBuilder {
            path: path.to_path_buf(),
            out: Some(BufWriter::with_capacity(1 << 16, File::create(path)?)),
            position: 0,
            sections: Vec::new(),
            finished: false,
        };
        b.write(&[0; HEADER_SIZE])?;
        Ok(b)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.out.as_mut().expect("a finished file").write_all(bytes)?;
        self.position += bytes.len() as u64;
        Ok(())
    }

    fn int(&mut self, v: i32) -> io::Result<()> {
        self.write(&v.to_le_bytes())
    }

    fn long(&mut self, v: i64) -> io::Result<()> {
        self.write(&v.to_le_bytes())
    }

    /// Section `id` is what `body` writes
    fn section(&mut self, id: i32, body: impl FnOnce(&mut FileBuilder) -> io::Result<()>) -> io::Result<()> {
        let start = self.position;
        body(self)?;
        self.add(id, start, self.position - start);
        Ok(())
    }

    fn section_bytes(&mut self, id: i32, bytes: &[u8]) -> io::Result<()> {
        self.section(id, |b| b.write(bytes))
    }

    /// Section `id` is `length` bytes at `offset`, already written
    fn add(&mut self, id: i32, offset: u64, length: u64) {
        self.sections.push((id, offset, length));
    }

    /// Copies the file at `from` here
    fn copy_file(&mut self, from: &Path) -> io::Result<()> {
        let mut input = File::open(from)?;
        let copied = io::copy(&mut input, self.out.as_mut().expect("a finished file"))?;
        self.position += copied;
        Ok(())
    }

    /// A Bloom filter section of the keys whose hashes are `hashes`
    fn bloom_filter(&mut self, id: i32, hashes: &[u64]) -> io::Result<()> {
        let bits = 64u64.max(hashes.len() as u64 * BLOOM_BITS);
        let mut words = vec![0u64; bits.div_ceil(64) as usize];
        for &h in hashes {
            for i in 0..BLOOM_HASHES {
                let bit = bloom_bit(h, i, bits);
                words[(bit >> 6) as usize] |= 1u64 << (bit & 63);
            }
        }
        self.section(id, |b| {
            b.int(BLOOM_HASHES)?;
            b.long(bits as i64)?;
            let mut chunk = Vec::with_capacity(8 * 1024 + 8);
            for w in words {
                chunk.put_long(w as i64);
                if chunk.len() >= 8 * 1024 {
                    b.write(&chunk)?;
                    chunk.clear();
                }
            }
            b.write(&chunk)
        })
    }

    /// Writes the header and closes the file
    fn finish(&mut self) -> io::Result<()> {
        if let Some(out) = self.out.take() {
            out.into_inner().map_err(|e| e.into_error())?;
        }
        assert!(self.sections.len() <= MAX_SECTIONS, "too many sections");
        let mut header = Vec::with_capacity(HEADER_SIZE);
        header.extend_from_slice(MAGIC);
        header.put_int(FORMAT);
        header.put_int(self.sections.len() as i32);
        for &(id, offset, length) in &self.sections {
            header.put_int(id);
            header.put_long(offset as i64);
            header.put_long(length as i64);
        }
        OpenOptions::new().write(true).open(&self.path)?.write_all(&header)?;
        self.finished = true;
        Ok(())
    }
}

impl Drop for FileBuilder {
    /// Closes the file; unless finished, deletes it.
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        drop(self.out.take());
        let _ = fs::remove_file(&self.path);
    }
}

/// Writes a `SortedTable` as its entries come, in order: to `temp`, then into a [FileBuilder] on [finish](TableWriter::finish).
struct TableWriter {
    temp: PathBuf,
    out: Option<BufWriter<File>>,
    size: u64,
    count: usize,
    restarts: Vec<i32>,
    previous: Vec<u8>,
    scratch: Vec<u8>,
}

impl TableWriter {
    fn new(temp: PathBuf) -> io::Result<TableWriter> {
        Ok(TableWriter {
            out: Some(BufWriter::with_capacity(1 << 16, File::create(&temp)?)),
            temp,
            size: 0,
            count: 0,
            restarts: Vec::new(),
            previous: Vec::new(),
            scratch: Vec::with_capacity(16),
        })
    }

    fn add(&mut self, key: &[u8], value: &[u8]) -> io::Result<()> {
        let mut shared = 0;
        if self.count.is_multiple_of(INTERVAL) {
            assert!(self.size <= i32::MAX as u64, "A table over 2 GB");
            self.restarts.push(self.size as i32);
        } else {
            while shared < key.len().min(self.previous.len()) && key[shared] == self.previous[shared] {
                shared += 1;
            }
        }
        let out = self.out.as_mut().expect("a finished table");
        self.scratch.clear();
        self.scratch.put_varint(shared as i32);
        self.scratch.put_varint((key.len() - shared) as i32);
        out.write_all(&self.scratch)?;
        out.write_all(&key[shared..])?;
        self.size += (self.scratch.len() + key.len() - shared) as u64;
        self.scratch.clear();
        self.scratch.put_varint(value.len() as i32);
        out.write_all(&self.scratch)?;
        out.write_all(value)?;
        self.size += (self.scratch.len() + value.len()) as u64;
        self.previous.clear();
        self.previous.extend_from_slice(key);
        self.count += 1;
        Ok(())
    }

    /// Writes the table into `builder` as section `id`
    fn finish(&mut self, builder: &mut FileBuilder, id: i32) -> io::Result<()> {
        if let Some(out) = self.out.take() {
            out.into_inner().map_err(|e| e.into_error())?;
        }
        let count = self.count as i32;
        let restarts = std::mem::take(&mut self.restarts);
        let temp = self.temp.clone();
        builder.section(id, |b| {
            b.int(count)?;
            b.int(INTERVAL as i32)?;
            b.int(restarts.len() as i32)?;
            for r in restarts {
                b.int(r)?;
            }
            b.copy_file(&temp)
        })?;
        let _ = fs::remove_file(&self.temp);
        Ok(())
    }
}

impl Drop for TableWriter {
    fn drop(&mut self) {
        drop(self.out.take());
        let _ = fs::remove_file(&self.temp);
    }
}

/// An entry as [ExternalSorter::for_each_sorted] gives it
struct SortedEntry<'a> {
    key: &'a [u8],
    number: i64,
    value: &'a [u8],
}

/// Sorts entries (a key, a number that orders the same keys, a value) by key, then number: in
/// memory up to `limit` bytes, and beyond that in sorted runs in files named after `base`,
/// merged as [for_each_sorted](ExternalSorter::for_each_sorted) reads them.
struct ExternalSorter {
    base: PathBuf,
    limit: usize,
    heap: Vec<u8>,
    offsets: Vec<usize>,
    runs: Vec<PathBuf>,
}

impl ExternalSorter {
    fn new(base: PathBuf, limit: usize) -> ExternalSorter {
        ExternalSorter {
            base,
            limit,
            heap: Vec::with_capacity(1 << 16),
            offsets: Vec::with_capacity(1024),
            runs: Vec::new(),
        }
    }

    fn add(&mut self, key: &[u8], number: i64, value: &[u8]) -> io::Result<()> {
        self.offsets.push(self.heap.len());
        self.heap.put_varint(key.len() as i32);
        self.heap.put_bytes(key);
        self.heap.put_varlong(number as u64);
        self.heap.put_varint(value.len() as i32);
        self.heap.put_bytes(value);
        if self.heap.len() >= self.limit || self.offsets.len() >= 1.max(self.limit / 16) {
            self.spill()?;
        }
        Ok(())
    }

    /// The entry at `offset` of the heap
    fn entry_at(&self, offset: usize) -> SortedEntry<'_> {
        let mut r = Reader::new(&self.heap, offset);
        let key = r.bytes();
        let number = r.varlong();
        let value = r.bytes();
        SortedEntry { key, number, value }
    }

    /// The order of the entries in memory
    fn sorted(&self) -> Vec<usize> {
        let keys: Vec<(&[u8], i64)> = self
            .offsets
            .iter()
            .map(|&o| {
                let e = self.entry_at(o);
                (e.key, e.number)
            })
            .collect();
        sorted_indices(keys.len(), |x, y| keys[x].cmp(&keys[y]))
    }

    fn spill(&mut self) -> io::Result<()> {
        if self.offsets.is_empty() {
            return Ok(());
        }
        let run = PathBuf::from(format!("{}.{}", self.base.display(), self.runs.len()));
        let mut out = BufWriter::with_capacity(1 << 16, File::create(&run)?);
        self.runs.push(run);
        for i in self.sorted() {
            let start = self.offsets[i];
            let end = self.offsets.get(i + 1).copied().unwrap_or(self.heap.len());
            out.write_all(&self.heap[start..end])?;
        }
        out.flush()?;
        self.heap.clear();
        self.offsets.clear();
        Ok(())
    }

    /// Calls `each` with every entry, in order
    fn for_each_sorted(&mut self, mut each: impl FnMut(&SortedEntry<'_>) -> io::Result<()>) -> io::Result<()> {
        if self.runs.is_empty() {
            for i in self.sorted() {
                each(&self.entry_at(self.offsets[i]))?;
            }
            return Ok(());
        }
        self.spill()?;
        let mut readers = self.runs.iter().map(|r| RunReader::new(r)).collect::<io::Result<Vec<_>>>()?;
        let mut queue = BinaryHeap::new();
        for (i, r) in readers.iter_mut().enumerate() {
            if r.next()? {
                queue.push(Reverse((r.key.clone(), r.number, i)));
            }
        }
        while let Some(Reverse((key, number, i))) = queue.pop() {
            let r = &mut readers[i];
            each(&SortedEntry {
                key: &key,
                number,
                value: &r.value,
            })?;
            if r.next()? {
                queue.push(Reverse((r.key.clone(), r.number, i)));
            }
        }
        Ok(())
    }
}

impl Drop for ExternalSorter {
    fn drop(&mut self) {
        for run in &self.runs {
            let _ = fs::remove_file(run);
        }
    }
}

struct RunReader {
    input: BufReader<File>,
    key: Vec<u8>,
    number: i64,
    value: Vec<u8>,
}

impl RunReader {
    fn new(path: &Path) -> io::Result<RunReader> {
        Ok(RunReader {
            input: BufReader::with_capacity(1 << 16, File::open(path)?),
            key: Vec::new(),
            number: 0,
            value: Vec::new(),
        })
    }

    fn byte(&mut self) -> io::Result<Option<u8>> {
        let mut b = [0u8];
        match self.input.read(&mut b)? {
            0 => Ok(None),
            _ => Ok(Some(b[0])),
        }
    }

    fn varlong(&mut self, first: Option<u8>) -> io::Result<u64> {
        let mut b = first;
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = b.ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
            result |= u64::from(byte & 0x7f).wrapping_shl(shift);
            if byte & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
            b = self.byte()?;
        }
    }

    fn next(&mut self) -> io::Result<bool> {
        let Some(first) = self.byte()? else { return Ok(false) };
        let key_length = self.varlong(Some(first))? as usize;
        self.key.resize(key_length, 0);
        self.input.read_exact(&mut self.key)?;
        let b = self.byte()?;
        self.number = self.varlong(b)? as i64;
        let b = self.byte()?;
        let value_length = self.varlong(b)? as usize;
        self.value.resize(value_length, 0);
        self.input.read_exact(&mut self.value)?;
        Ok(true)
    }
}

/// A term bank's terms with their glossaries deflated in blocks, which [Writer::terms_prepared]
/// stores: the rest of each row packed (expression, reading, tags, rules, score, sequence, term tags).
pub struct PreparedTerms {
    packed: Vec<u8>,
    count: usize,
    blocks: Vec<Vec<u8>>,
    /// How many of the rows each block has, in order
    block_rows: Vec<usize>,
    /// For a dictionary searched by meaning: each row's definitions' words, each with how well it fits
    words: Option<Vec<u8>>,
    /// How many of the rows are forms of other words
    forms: i32,
}

/// A meta bank's rows encoded (`meta_codec`), which [Writer::meta_prepared] stores: packed, each
/// its key, mode and value, since a bank can have a million rows.
pub struct PreparedMeta {
    packed: Vec<u8>,
    count: usize,
    frequencies: i32,
    longest_key: i32,
    of_kanji: bool,
}

/// Deflates glossaries for a [Writer]; can run on any thread, while the writer writes on its own.
#[derive(Clone)]
pub struct TermPreparer {
    glossary_dictionary: Option<Arc<[u8]>>,
    block_size: usize,
    meanings: bool,
}

impl TermPreparer {
    /// Deflates `rows`' glossaries
    pub fn prepare_terms(&self, rows: &[TermEntry]) -> PreparedTerms {
        let mut blocks = Vec::new();
        let mut block_rows = Vec::new();
        let mut pending: Vec<&[u8]> = Vec::new();
        let mut size = 0;
        let mut deflater = Compress::new(Compression::new(LEVEL), false);
        let mut block = Vec::new();
        let mut flush = |pending: &mut Vec<&[u8]>, size: &mut usize| {
            if pending.is_empty() {
                return;
            }
            block.clear();
            block.put_varint(pending.len() as i32);
            for g in pending.iter() {
                block.put_varint(g.len() as i32);
            }
            for g in pending.iter() {
                block.put_bytes(g);
            }
            deflater.reset();
            if let Some(d) = &self.glossary_dictionary {
                deflater.set_dictionary(d).expect("a dictionary right after a reset");
            }
            let start = deflater.total_in();
            let mut compressed = Vec::with_capacity(block.len() / 4 + 64);
            loop {
                if compressed.len() == compressed.capacity() {
                    compressed.reserve(1 << 14);
                }
                let consumed = (deflater.total_in() - start) as usize;
                let status = deflater
                    .compress_vec(&block[consumed..], &mut compressed, FlushCompress::Finish)
                    .expect("deflating to memory");
                if status == Status::StreamEnd {
                    break;
                }
            }
            blocks.push(compressed);
            block_rows.push(pending.len());
            pending.clear();
            *size = 0;
        };
        for row in rows {
            let glossary = row.glossary.as_bytes();
            pending.push(glossary);
            size += glossary.len();
            if size >= self.block_size {
                flush(&mut pending, &mut size);
            }
        }
        flush(&mut pending, &mut size);
        let mut packed = Vec::with_capacity(rows.len() * 48 + 64);
        let mut forms = 0;
        for row in rows {
            if yomitan::has_forms(&row.glossary) {
                forms += 1;
            }
            packed.put_string(&row.expression);
            packed.put_string(&row.reading);
            packed.put_string(&row.definition_tags);
            packed.put_string(&row.rules);
            packed.put_zigzag(i64::from(row.score));
            packed.put_zigzag(row.sequence);
            packed.put_string(&row.term_tags);
        }
        PreparedTerms {
            packed,
            count: rows.len(),
            blocks,
            block_rows,
            words: self.meanings.then(|| meaning_words(rows)),
            forms,
        }
    }
}

/// Each row's definitions' words, each with how well it fits the term: how many words its
/// gloss has (fewer fit better) and which gloss it's in, at most 15 of either, the best of
/// the glosses it's in.
fn meaning_words(rows: &[TermEntry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rows.len() * 32 + 64);
    let mut best: HashMap<String, u8> = HashMap::new();
    for row in rows {
        best.clear();
        for (i, gloss) in meanings::glosses(&row.glossary).iter().enumerate() {
            let words = meanings::words(gloss);
            if words.is_empty() {
                continue;
            }
            let fit = ((words.len().min(15) << 4) | i.min(15)) as u8;
            for word in words {
                best.entry(word).and_modify(|f| *f = (*f).min(fit)).or_insert(fit);
            }
        }
        out.put_varint(best.len() as i32);
        for (word, fit) in &best {
            out.put_string(word);
            out.push(*fit);
        }
    }
    out
}

/// Encodes `rows`; can run on any thread, while [Writer::meta_prepared] runs on the writing one.
pub fn prepare_meta(rows: &[TermMeta], of_kanji: bool) -> PreparedMeta {
    let mut packed = Vec::with_capacity(rows.len() * 24 + 64);
    let mut frequencies = 0;
    let mut longest = 0;
    for m in rows {
        let value = meta_codec::encode(&m.expression, &m.mode, &m.data);
        packed.put_string(&m.expression);
        packed.put_string(&m.mode);
        packed.put_varint(value.len() as i32);
        packed.put_bytes(&value);
        if m.mode == "freq" {
            frequencies += 1;
        }
        longest = longest.max(m.expression.chars().count() as i32);
    }
    PreparedMeta {
        packed,
        count: rows.len(),
        frequencies,
        longest_key: longest,
        of_kanji,
    }
}

/// How a [Writer] writes: `block_size`, about how much glossary text goes into a block;
/// `sort_memory`, how much each sort keeps in memory before it goes on on disk; `meanings`,
/// index the words of the definitions, for searching by meaning (`meanings::in_latin_letters`).
#[derive(Debug, Clone, Copy)]
pub struct WriterOptions {
    pub block_size: usize,
    pub sort_memory: usize,
    pub meanings: bool,
}

impl Default for WriterOptions {
    fn default() -> Self {
        WriterOptions {
            block_size: BLOCK_SIZE,
            sort_memory: SORT_MEMORY,
            meanings: false,
        }
    }
}

/// Writes a new dictionary file: the glossary blocks and images as they come, the rest through
/// files beside it until [finish](Writer::finish), which sorts it and writes the tables. Dropped
/// unfinished, it deletes the file and the files beside.
pub struct Writer {
    path: PathBuf,
    builder: FileBuilder,
    preparer: TermPreparer,
    keys: ExternalSorter,
    term_meta: ExternalSorter,
    kanji_meta: ExternalSorter,
    kanji: ExternalSorter,
    media: ExternalSorter,
    meaning_words: ExternalSorter,
    records_file: PathBuf,
    records: Option<BufWriter<File>>,
    records_size: u64,
    record: Vec<u8>,
    string_ids: HashMap<String, i32>,
    string_list: Vec<String>,
    /// Per term as they come: where its record starts, and its sequence
    record_offsets: Vec<u64>,
    sequences: Vec<i64>,
    /// Each glossary block's offset in the data section
    block_offsets: Vec<u64>,
    block_end: u64,
    meta_rows: i64,
    kanji_meta_rows: i32,
    kanji_rows: i32,
    forms: i32,
    longest_term_key: i32,
    longest_meta_key: i32,
    tags: Vec<TagInfo>,
    media_paths: HashSet<String>,
    frequencies: i32,
}

impl Writer {
    /// A writer of a new dictionary file at `path`; `glossary_dictionary`: what glossary blocks
    /// start from ([train_dictionary]), if anything.
    pub fn new(path: impl AsRef<Path>, glossary_dictionary: Option<Vec<u8>>) -> io::Result<Writer> {
        Self::with_options(path, glossary_dictionary, WriterOptions::default())
    }

    pub fn with_options(path: impl AsRef<Path>, glossary_dictionary: Option<Vec<u8>>, options: WriterOptions) -> io::Result<Writer> {
        let path = path.as_ref().to_path_buf();
        let builder = FileBuilder::new(&path)?;
        let sorter = |name: &str| ExternalSorter::new(beside(&path, name), options.sort_memory);
        let records_file = beside(&path, "records");
        Ok(Writer {
            keys: sorter("keys"),
            term_meta: sorter("meta"),
            kanji_meta: sorter("kanji-meta"),
            kanji: sorter("kanji"),
            media: sorter("media"),
            meaning_words: sorter("meanings"),
            records: Some(BufWriter::with_capacity(1 << 16, File::create(&records_file)?)),
            records_file,
            builder,
            preparer: TermPreparer {
                glossary_dictionary: glossary_dictionary.map(Arc::from),
                block_size: options.block_size,
                meanings: options.meanings,
            },
            path,
            records_size: 0,
            record: Vec::with_capacity(256),
            string_ids: HashMap::new(),
            string_list: Vec::new(),
            record_offsets: Vec::with_capacity(1 << 14),
            sequences: Vec::with_capacity(1 << 14),
            block_offsets: Vec::with_capacity(1024),
            block_end: 0,
            meta_rows: 0,
            kanji_meta_rows: 0,
            kanji_rows: 0,
            forms: 0,
            longest_term_key: 0,
            longest_meta_key: 0,
            tags: Vec::new(),
            media_paths: HashSet::new(),
            frequencies: 0,
        })
    }

    /// What deflates glossaries for this writer on other threads ([TermPreparer::prepare_terms])
    pub fn preparer(&self) -> TermPreparer {
        self.preparer.clone()
    }

    pub fn prepare_terms(&self, rows: &[TermEntry]) -> PreparedTerms {
        self.preparer.prepare_terms(rows)
    }

    /// Where the data section is now, relative to its start
    fn data_position(&self) -> u64 {
        self.builder.position - HEADER_SIZE as u64
    }

    fn string(&mut self, text: &str) -> i32 {
        if let Some(&id) = self.string_ids.get(text) {
            return id;
        }
        let id = self.string_list.len() as i32;
        self.string_list.push(text.to_string());
        self.string_ids.insert(text.to_string(), id);
        id
    }

    pub fn terms(&mut self, rows: &[TermEntry]) -> io::Result<()> {
        let prepared = self.prepare_terms(rows);
        self.terms_prepared(prepared)
    }

    pub fn terms_prepared(&mut self, prepared: PreparedTerms) -> io::Result<()> {
        self.forms += prepared.forms;
        let first_block = self.block_offsets.len();
        for block in &prepared.blocks {
            self.block_offsets.push(self.data_position());
            self.builder.write(block)?;
            self.block_end = self.data_position();
        }
        let mut block = first_block as i64 - 1;
        let mut in_block = 0;
        let mut left = 0;
        let mut r = Reader::new(&prepared.packed, 0);
        let mut words = prepared.words.as_ref().map(|w| Reader::new(w, 0));
        for _ in 0..prepared.count {
            let expression = r.string();
            let reading = r.string();
            let definition_tags = r.string();
            let rules = r.string();
            let score = r.zigzag();
            let sequence = r.zigzag();
            let term_tags = r.string();
            while left == 0 {
                block += 1;
                in_block = 0;
                left = prepared.block_rows[block as usize - first_block];
            }
            let reading_bytes: &[u8] = if reading == expression { &[] } else { reading.as_bytes() };
            let ids = [self.string(&definition_tags), self.string(&rules), self.string(&term_tags)];
            let record = &mut self.record;
            record.clear();
            record.put_zigzag(sequence);
            record.put_varint(block as i32);
            record.put_varint(in_block);
            record.put_varint(expression.len() as i32);
            record.put_bytes(expression.as_bytes());
            record.put_varint(reading_bytes.len() as i32);
            record.put_bytes(reading_bytes);
            record.put_varint(ids[0]);
            record.put_varint(ids[1]);
            record.put_zigzag(score);
            record.put_varint(ids[2]);
            let terms = self.record_offsets.len() as i64;
            self.record_offsets.push(self.records_size);
            self.sequences.push(sequence);
            self.records.as_mut().expect("an open writer").write_all(&self.record)?;
            self.records_size += self.record.len() as u64;
            self.keys.add(expression.as_bytes(), terms, &[])?;
            if !reading_bytes.is_empty() {
                self.keys.add(reading_bytes, terms, &[])?;
            }
            if let Some(words) = words.as_mut() {
                for _ in 0..words.varint() {
                    let word = words.bytes();
                    let fit = words.byte() as u8;
                    self.meaning_words.add(word, terms, &[fit])?;
                }
            }
            self.longest_term_key = self
                .longest_term_key
                .max(expression.chars().count() as i32)
                .max(reading.chars().count() as i32);
            in_block += 1;
            left -= 1;
        }
        Ok(())
    }

    pub fn meta(&mut self, rows: &[TermMeta], of_kanji: bool) -> io::Result<()> {
        self.meta_prepared(prepare_meta(rows, of_kanji))
    }

    pub fn meta_prepared(&mut self, prepared: PreparedMeta) -> io::Result<()> {
        let mut r = Reader::new(&prepared.packed, 0);
        for _ in 0..prepared.count {
            let key = r.bytes();
            let mode = r.string();
            let value = r.bytes();
            let mode = self.string(&mode);
            self.record.clear();
            self.record.put_varint(mode);
            self.record.put_bytes(value);
            let sorter = if prepared.of_kanji {
                &mut self.kanji_meta
            } else {
                &mut self.term_meta
            };
            sorter.add(key, self.meta_rows, &self.record)?;
            self.meta_rows += 1;
        }
        if prepared.of_kanji {
            self.kanji_meta_rows += prepared.count as i32;
        } else {
            self.longest_meta_key = self.longest_meta_key.max(prepared.longest_key);
        }
        self.frequencies += prepared.frequencies;
        Ok(())
    }

    pub fn kanji(&mut self, rows: &[KanjiEntry]) -> io::Result<()> {
        for k in rows {
            self.record.clear();
            self.record.put_string(&k.onyomi);
            self.record.put_string(&k.kunyomi);
            self.record.put_string(&k.tags);
            self.record.put_string(&k.meanings.join("\n"));
            self.record.put_string(&k.stats);
            self.kanji.add(k.character.as_bytes(), i64::from(self.kanji_rows), &self.record)?;
            self.kanji_rows += 1;
        }
        Ok(())
    }

    pub fn tags(&mut self, rows: &[TagInfo]) {
        self.tags.extend_from_slice(rows);
    }

    /// Stores image `path` of `size`, as it is; the first of a path wins.
    pub fn media(&mut self, path: &str, bytes: &[u8], media_type: &str, size: (i32, i32)) -> io::Result<()> {
        if !self.media_paths.insert(path.to_string()) {
            return Ok(());
        }
        let mut entry = Vec::new();
        entry.put_string(media_type);
        entry.put_varint(size.0);
        entry.put_varint(size.1);
        entry.put_varlong(self.data_position());
        entry.put_varint(bytes.len() as i32);
        self.media.add(path.as_bytes(), self.media_paths.len() as i64, &entry)?;
        self.builder.write(bytes)
    }

    /// Writes `sorter`'s entries as section `id`: each key once, with its rows (how many, then
    /// the rows, in the order they came); and the keys' Bloom filter as section `filter_id` if any.
    fn grouped_table(
        builder: &mut FileBuilder,
        sorter: &mut ExternalSorter,
        temp: PathBuf,
        id: i32,
        filter_id: Option<i32>,
    ) -> io::Result<()> {
        let mut group: Vec<u8> = Vec::with_capacity(256);
        let mut value: Vec<u8> = Vec::with_capacity(256);
        let mut rows = 0;
        let mut key: Option<Vec<u8>> = None;
        let mut hashes: Vec<u64> = Vec::new();
        let mut table = TableWriter::new(temp)?;
        let mut flush = |key: &Option<Vec<u8>>, group: &[u8], rows: i32, table: &mut TableWriter| -> io::Result<()> {
            let Some(key) = key else { return Ok(()) };
            value.clear();
            value.put_varint(rows);
            value.put_bytes(group);
            table.add(key, &value)?;
            if filter_id.is_some() {
                hashes.push(hash(key));
            }
            Ok(())
        };
        sorter.for_each_sorted(|e| {
            if key.as_deref() != Some(e.key) {
                flush(&key, &group, rows, &mut table)?;
                key = Some(e.key.to_vec());
                group.clear();
                rows = 0;
            }
            group.put_bytes(e.value);
            rows += 1;
            Ok(())
        })?;
        flush(&key, &group, rows, &mut table)?;
        if table.count > 0 {
            table.finish(builder, id)?;
        }
        drop(table);
        if let Some(filter_id) = filter_id
            && !hashes.is_empty()
        {
            builder.bloom_filter(filter_id, &hashes)?;
        }
        Ok(())
    }

    /// The `MEANINGS` table: each word of the definitions once, with its terms (numbered as
    /// `ids` says): how many, then each one's difference from the one before and how well
    /// the word fits it. Returns how many words there are.
    fn meanings_table(&mut self, ids: &[u32]) -> io::Result<i32> {
        let mut key: Option<Vec<u8>> = None;
        let mut terms: Vec<u64> = Vec::with_capacity(16); // term << 8 | fit
        let mut count = 0;
        let mut postings: Vec<u8> = Vec::with_capacity(64);
        let mut table = TableWriter::new(beside(&self.path, "table"))?;
        let mut flush = |key: &Option<Vec<u8>>, terms: &mut Vec<u64>, table: &mut TableWriter| -> io::Result<()> {
            let Some(key) = key else { return Ok(()) };
            terms.sort();
            postings.clear();
            postings.put_varint(terms.len() as i32);
            let mut previous = 0u32;
            for &t in terms.iter() {
                let term = (t >> 8) as u32;
                postings.put_varint(term.wrapping_sub(previous) as i32);
                postings.push((t & 0xff) as u8);
                previous = term;
            }
            table.add(key, &postings)?;
            count += 1;
            Ok(())
        };
        self.meaning_words.for_each_sorted(|e| {
            if key.as_deref() != Some(e.key) {
                flush(&key, &mut terms, &mut table)?;
                key = Some(e.key.to_vec());
                terms.clear();
            }
            terms.push((u64::from(ids[e.number as usize]) << 8) | u64::from(e.value[0]));
            Ok(())
        })?;
        flush(&key, &mut terms, &mut table)?;
        if table.count > 0 {
            table.finish(&mut self.builder, MEANINGS)?;
        }
        Ok(count)
    }

    /// Writes the tables and what the file says about the dictionary (`facts`, with the counts of
    /// what was written), and closes the file; then makes its suffix search's keys if
    /// `reverse_keys`. Returns the facts as stored.
    pub fn finish(mut self, facts: DictionaryFacts, reverse_keys: bool) -> Result<DictionaryFacts> {
        let terms = self.record_offsets.len();
        let stored = DictionaryFacts {
            terms: terms as i32,
            meta: self.meta_rows as i32,
            kanji: self.kanji_rows,
            frequencies: self.frequencies,
            images: self.media_paths.len() as i32,
            forms: Some(self.forms),
            kanji_meta: Some(self.kanji_meta_rows),
            tags: Some(self.tags.len() as i32),
            ..facts
        };
        let data_end = self.data_position();
        self.builder.add(DATA, HEADER_SIZE as u64, data_end);

        // Glossary blocks' offsets, then where the last ends
        let (block_offsets, block_end) = (std::mem::take(&mut self.block_offsets), self.block_end);
        self.builder.section(GLOSSARY_BLOCKS, |b| {
            b.int(block_offsets.len() as i32)?;
            for &o in &block_offsets {
                b.long(o as i64)?;
            }
            b.long(block_end as i64)
        })?;
        if let Some(d) = self.preparer.glossary_dictionary.clone() {
            self.builder.section_bytes(GLOSSARY_DICTIONARY, &d)?;
        }

        // The terms sorted by sequence (in the order they came within one): `by_id` has the terms,
        // numbered as they came, in their new order. Their glossaries stay in the order they came.
        if let Some(records) = self.records.take() {
            records.into_inner().map_err(|e| e.into_error())?;
        }
        let sequences = std::mem::take(&mut self.sequences);
        let by_id = sorted_indices(terms, |a, b| sequences[a].cmp(&sequences[b]));
        let mut ids = vec![0u32; terms];
        for (id, &t) in by_id.iter().enumerate() {
            ids[t] = id as u32;
        }
        let table_temp = beside(&self.path, "table");
        keys_table(&mut self.builder, &mut self.keys, table_temp.clone(), Some(&ids))?;
        let meaning_count = if self.preparer.meanings { self.meanings_table(&ids)? } else { 0 };

        if terms > 0 {
            assert!(self.records_size <= i32::MAX as u64, "Term records over 2 GB");
            let records = map_file(&File::open(&self.records_file)?)?;
            let offsets = &self.record_offsets;
            let records_size = self.records_size;
            let end = |t: usize| offsets.get(t + 1).copied().unwrap_or(records_size);
            self.builder.section(TERMS, |b| {
                b.int(terms as i32)?;
                let mut at = 0u64;
                for &t in &by_id {
                    b.int(at as i32)?;
                    at += end(t) - offsets[t];
                }
                b.int(at as i32)?;
                for &t in &by_id {
                    b.write(&records[offsets[t] as usize..end(t) as usize])?;
                }
                Ok(())
            })?;
        }
        let _ = fs::remove_file(&self.records_file);

        Self::grouped_table(
            &mut self.builder,
            &mut self.term_meta,
            table_temp.clone(),
            TERM_META,
            Some(META_FILTER),
        )?;
        Self::grouped_table(&mut self.builder, &mut self.kanji_meta, table_temp.clone(), KANJI_META, None)?;
        Self::grouped_table(&mut self.builder, &mut self.kanji, table_temp.clone(), KANJI, None)?;
        {
            let mut table = TableWriter::new(table_temp)?;
            // Each path once: the first that came
            let mut previous: Option<Vec<u8>> = None;
            self.media.for_each_sorted(|e| {
                if previous.as_deref() != Some(e.key) {
                    table.add(e.key, e.value)?;
                }
                previous = Some(e.key.to_vec());
                Ok(())
            })?;
            if table.count > 0 {
                table.finish(&mut self.builder, MEDIA)?;
            }
        }
        if !self.tags.is_empty() {
            let mut bytes = Vec::new();
            bytes.put_varint(self.tags.len() as i32);
            for t in &self.tags {
                bytes.put_string(&t.name);
                bytes.put_string(&t.category);
                bytes.put_zigzag(i64::from(t.order));
                bytes.put_string(&t.notes);
                bytes.put_zigzag(i64::from(t.score));
            }
            self.builder.section_bytes(TAGS, &bytes)?;
        }
        let mut strings = Vec::new();
        strings.put_int(self.string_list.len() as i32);
        let mut heap = Vec::new();
        for s in &self.string_list {
            strings.put_int(heap.len() as i32);
            heap.put_bytes(s.as_bytes());
        }
        strings.put_int(heap.len() as i32);
        strings.put_bytes(&heap);
        self.builder.section_bytes(STRINGS, &strings)?;

        let mut info = Map::new();
        info.insert("title".into(), stored.title.clone().into());
        info.insert("revision".into(), stored.revision.clone().into());
        info.insert("terms".into(), stored.terms.into());
        info.insert("meta".into(), stored.meta.into());
        info.insert("kanji".into(), stored.kanji.into());
        info.insert("frequencies".into(), stored.frequencies.into());
        info.insert("images".into(), stored.images.into());
        info.insert("forms".into(), stored.forms.into());
        info.insert("kanji_meta".into(), stored.kanji_meta.into());
        info.insert("tags".into(), stored.tags.into());
        info.insert("longest_term_key".into(), self.longest_term_key.into());
        info.insert("longest_meta_key".into(), self.longest_meta_key.into());
        if self.preparer.meanings {
            info.insert("meaning_words".into(), meaning_count.into());
        }
        if let Some(mode) = &stored.frequency_mode {
            info.insert("frequency_mode".into(), mode.clone().into());
        }
        if let Some(index) = &stored.index {
            info.insert("index".into(), index.clone().into());
        }
        if let Some(styles) = &stored.styles {
            info.insert("styles".into(), styles.clone().into());
        }
        self.builder.section_bytes(INFO, Value::Object(info).to_string().as_bytes())?;
        self.builder.finish()?;
        let path = self.path.clone();
        drop(self);
        if reverse_keys && terms > 0 {
            DictionaryFile::open(&path)?.build_reverse_keys()?;
        }
        Ok(stored)
    }
}

impl Drop for Writer {
    /// Deletes the files beside; unless finished, the file too (the builder's own drop).
    fn drop(&mut self) {
        drop(self.records.take());
        let _ = fs::remove_file(&self.records_file);
    }
}

/// The `KEYS` table and its filter from `keys`, whose entries are the keys with the term
/// they're for (as the terms came; `ids` gives their numbers, if they have others).
fn keys_table(b: &mut FileBuilder, keys: &mut ExternalSorter, temp: PathBuf, ids: Option<&[u32]>) -> io::Result<()> {
    let mut key: Option<Vec<u8>> = None;
    let mut terms: Vec<u32> = Vec::with_capacity(16);
    let mut hashes: Vec<u64> = Vec::new();
    let mut postings: Vec<u8> = Vec::with_capacity(64);
    let mut table = TableWriter::new(temp)?;
    let mut flush = |key: &Option<Vec<u8>>, terms: &mut Vec<u32>, table: &mut TableWriter| -> io::Result<()> {
        let Some(key) = key else { return Ok(()) };
        // Its terms: how many, then the differences between them
        terms.sort();
        postings.clear();
        postings.put_varint(terms.len() as i32);
        let mut previous = 0u32;
        for &t in terms.iter() {
            postings.put_varint(t.wrapping_sub(previous) as i32);
            previous = t;
        }
        table.add(key, &postings)?;
        hashes.push(hash(key));
        Ok(())
    };
    keys.for_each_sorted(|e| {
        if key.as_deref() != Some(e.key) {
            flush(&key, &mut terms, &mut table)?;
            key = Some(e.key.to_vec());
            terms.clear();
        }
        terms.push(ids.map_or(e.number as u32, |ids| ids[e.number as usize]));
        Ok(())
    })?;
    flush(&key, &mut terms, &mut table)?;
    if table.count > 0 {
        table.finish(b, KEYS)?;
    }
    drop(table);
    if !hashes.is_empty() {
        b.bloom_filter(KEY_FILTER, &hashes)?;
    }
    Ok(())
}

/// `text` backwards, by code point.
pub fn reversed(text: &str) -> String {
    text.chars().rev().collect()
}

/// Whether `path` is a dictionary file (or an export of one)
pub fn is_dictionary_file(path: impl AsRef<Path>) -> bool {
    let mut magic = [0u8; 8];
    File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == MAGIC
}

/// Makes `target` from `portable`, written by [DictionaryFile::write_portable]: its sections as
/// they are, with the keys and their filter made again from the term records.
pub fn restore(portable: impl AsRef<Path>, target: impl AsRef<Path>) -> Result<()> {
    let portable = portable.as_ref();
    let target = target.as_ref();
    let mut file = File::open(portable)?;
    let sections = read_header(&mut file, &file_name(portable))?;
    let map = map_file(&file)?;
    let section = |offset: u64, length: u64| -> Result<&[u8]> {
        offset
            .checked_add(length)
            .and_then(|end| map.get(offset as usize..end as usize))
            .ok_or_else(|| Error::Invalid(format!("{} is cut short", file_name(portable))))
    };
    let mut b = FileBuilder::new(target)?;
    // The data first, so it stays where the header's room ends; then the others
    let mut order: Vec<(i32, (u64, u64))> = sections.iter().map(|(id, r)| (*id, *r)).collect();
    order.sort_by_key(|(id, _)| if *id == DATA { -1 } else { *id });
    for (id, (offset, length)) in order {
        if id == PORTABLE {
            continue;
        }
        b.section_bytes(id, section(offset, length)?)?;
    }
    let mut keys = ExternalSorter::new(beside(target, "keys"), SORT_MEMORY);
    if let Some(&(offset, length)) = sections.get(&TERMS) {
        let terms = section(offset, length)?;
        let damaged = || Error::Damaged(file_name(portable));
        let term_count = int_in(terms, 0).and_then(size).ok_or_else(damaged)?;
        let records = term_count.checked_add(2).and_then(|n| n.checked_mul(4)).ok_or_else(damaged)?;
        for t in 0..term_count {
            let at = int_in(terms, 4 + 4 * t).and_then(size).and_then(|at| records.checked_add(at)).ok_or_else(damaged)?;
            let mut r = CheckedReader::new(terms, at);
            if r.zigzag().is_none() || r.varint().is_none() || r.varint().is_none() {
                return Err(damaged());
            }
            // The expression, even empty, as the import has it; the reading if it isn't the expression
            for k in 0..2 {
                let bytes = r.bytes().ok_or_else(damaged)?;
                if k == 0 || !bytes.is_empty() {
                    keys.add(bytes, t as i64, &[])?;
                }
            }
        }
    }
    keys_table(&mut b, &mut keys, beside(target, "table"), None)?;
    b.finish()?;
    Ok(())
}

/// A 64-bit hash of `bytes`: FNV-1a, mixed as MurmurHash3 finishes
fn hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
    h ^ (h >> 33)
}

/// The `i`th bit of `bits` for `hash` (double hashing)
fn bloom_bit(hash: u64, i: i32, bits: u64) -> u64 {
    ((hash & 0xffff_ffff) + i as u64 * (hash >> 32)) % bits
}

fn read_header(file: &mut File, name: &str) -> Result<IndexMap<i32, (u64, u64)>> {
    let mut header = [0u8; HEADER_SIZE];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut header).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::Invalid(format!("{name} is not a Hiroi dictionary file"))
        } else {
            Error::Io(e)
        }
    })?;
    if &header[0..8] != MAGIC {
        return Err(Error::Invalid(format!("{name} is not a Hiroi dictionary file")));
    }
    let format = int_at(&header, 8);
    if format != FORMAT {
        return Err(Error::Invalid(format!("{name} is of format {format}, not {FORMAT}")));
    }
    let count = (int_at(&header, 12).max(0) as usize).min(MAX_SECTIONS);
    let mut sections = IndexMap::new();
    for i in 0..count {
        let at = 16 + 20 * i;
        sections.insert(
            int_at(&header, at),
            (long_at(&header, at + 4) as u64, long_at(&header, at + 12) as u64),
        );
    }
    Ok(sections)
}

/// The facts in a file's info; None without a title (org.json's getString throws)
fn facts_of(info: &Map<String, Value>) -> Option<DictionaryFacts> {
    let text = |key: &str| match info.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) => Some(v.to_string()),
    };
    let int = |key: &str| coerce_int(info.get(key), 0) as i32;
    let counted = |key: &str| info.get(key).map(|v| coerce_int(Some(v), 0) as i32);
    Some(DictionaryFacts {
        title: info.get("title")?.as_str()?.to_string(),
        revision: text("revision").unwrap_or_default(),
        frequency_mode: text("frequency_mode"),
        index: text("index"),
        styles: text("styles"),
        terms: int("terms"),
        meta: int("meta"),
        kanji: int("kanji"),
        frequencies: int("frequencies"),
        images: int("images"),
        forms: counted("forms"),
        kanji_meta: counted("kanji_meta"),
        tags: counted("tags"),
    })
}

/// A dictionary for deflating glossaries: glossaries picked evenly from `glossaries`, up to
/// 32 KB, the most typical last (deflate finds what's nearest most cheaply).
pub fn train_dictionary(glossaries: &[impl AsRef<str>]) -> Option<Vec<u8>> {
    if glossaries.is_empty() {
        return None;
    }
    let step = 1.max(glossaries.len() / 400);
    let mut all = Vec::new();
    for g in glossaries.iter().step_by(step) {
        all.extend_from_slice(g.as_ref().as_bytes());
    }
    Some(all[all.len().saturating_sub(DICTIONARY_SIZE)..].to_vec())
}

/// The strings section's strings; None if it's damaged
fn read_strings(buffer: &[u8]) -> Option<Vec<String>> {
    let count = size(int_in(buffer, 0)?)?;
    let heap = count.checked_add(2)?.checked_mul(4)?;
    (0..count)
        .map(|i| {
            let start = heap.checked_add(size(int_in(buffer, 4 + 4 * i)?)?)?;
            let end = heap.checked_add(size(int_in(buffer, 4 + 4 * (i + 1))?)?)?;
            Some(utf8(buffer.get(start..end)?).into_owned())
        })
        .collect()
}

/// 0 until `n` sorted by `compare`, keeping the order of equal ones
fn sorted_indices(n: usize, mut compare: impl FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| compare(a, b));
    order
}

#[cfg(test)]
#[path = "dictionary_file_tests.rs"]
mod tests;
