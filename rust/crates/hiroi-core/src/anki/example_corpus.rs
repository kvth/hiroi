//! Port of the Kotlin core's `anki/ExampleCorpus.kt`.
//!
//! Positions in sentences (where a word is, and its length) and a sentence's length are Kotlin's
//! UTF-16 ones in the file, so files are the same whichever side builds them; an [Example]'s word
//! is a char range, as everywhere in the port ([crate::text_index]).

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use indexmap::IndexMap;
use memmap2::Mmap;
use regex::Regex;

use crate::anki::example_sentences::{self, Example};
use crate::anki::furigana::html;
use crate::text_index::{Utf16Indices, utf16_len};
use crate::japanese::japanese;

const MAGIC: i32 = 0x48584331; // HXC1
const VERSION: i32 = 1;

/// Sentences per deflated block
pub const BLOCK: usize = 64;
const CACHED_BLOCKS: usize = 64;

const CHECKED: u64 = 1 << 14;
const AUDIO: u64 = 1 << 15;

/// The license of Tatoeba's sentences unless one says otherwise, as the Tanaka Corpus's are
pub const SENTENCE_LICENSE: &str = "CC BY 2.0 FR";

/// What a word's examples are grouped by, when it comes right after the word: the
/// particles, and the copula, as examples.utf's index lines write them. Their order is
/// part of the file format ([VERSION]).
pub const PARTICLES: [&str; 24] = [
    "は", "が", "を", "に", "で", "と", "の", "も", "へ", "や", "か", "から", "まで", "より", "など", "って", "だけ", "しか", "ばかり", "ね", "よ", "な",
    "だ", "です",
];

/// Where to get the files [build] reads
pub const EXAMPLES_URL: &str = "https://www.edrdg.org/pub/Nihongo/examples.utf.gz";
pub const FURIGANA_URL: &str = "https://downloads.tatoeba.org/exports/per_language/jpn/jpn_transcriptions.tsv.bz2";
pub const AUDIO_URL: &str = "https://downloads.tatoeba.org/exports/per_language/jpn/jpn_sentences_with_audio.tsv.bz2";

const MAX_TOKENS: usize = 255;

/// Sentences a file can have: their number has 24 bits of a posting
const MAX_SENTENCES: usize = 1 << 24;

/// How far after the word before a word may start: words the index line leaves out are between
const NEAR: usize = 12;

static INSTALLED: RwLock<Option<Arc<ExampleCorpus>>> = RwLock::new(None);

/// The sentences the phone has, which Tatoeba's examples come from instead of its website; None if it hasn't any.
pub fn installed() -> Option<Arc<ExampleCorpus>> {
    INSTALLED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Sets [installed] (the app does)
pub fn set_installed(corpus: Option<Arc<ExampleCorpus>>) {
    *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = corpus;
}

/// A group of a word's examples: those with `particle` right after the word, or before it (none: the others)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Group {
    pub particle: Option<String>,
    pub count: usize,
}

impl Group {
    pub fn new(particle: Option<&str>, count: usize) -> Self {
        Group { particle: particle.map(str::to_string), count }
    }
}

struct Record {
    jpn: u32,
    text: String,
    translation: String,
    furigana: String,
    audio: u32,
    audio_author: String,
    audio_license: String,
    starts: Vec<i64>,
    lengths: Vec<usize>,
}

/// Tatoeba's Japanese sentences with an English translation, on the phone: the Tanaka Corpus as
/// the EDRDG keeps it up to date from Tatoeba (examples.utf, about 148,000 pairs), with Tatoeba's
/// furigana and its recordings that may be used outside Tatoeba. Each pair's index line names the
/// dictionary words in the sentence (with their reading where it's needed, the form they have
/// there, and whether the example was checked), which this finds them by: [ExampleCorpus::groups]
/// and [ExampleCorpus::page] for the results, [ExampleCorpus::best] for a card.
///
/// A file of its own ([build]): the sentences in deflated blocks of [BLOCK] each, and a sorted
/// table of keys, each with its postings: a word as it's written (with its reading, if the index
/// line gives one), and a reading the sentence writes in kana. A posting says which sentence and
/// which of its words it is, the particle right after the word and right before it ([PARTICLES]),
/// whether the example was checked or has a recording, and how long the sentence is, so a word's
/// examples are counted, grouped and sorted without reading a sentence.
pub struct ExampleCorpus {
    buffer: Mmap,
    /// How many sentences there are
    sentences: usize,
    key_count: usize,
    blocks_at: usize,
    keys_at: usize,
    key_bytes_at: usize,
    postings_at: usize,
    data_at: usize,
    /// The last blocks read, by number, the last used last
    blocks: Mutex<IndexMap<usize, Arc<Vec<Record>>>>,
}

/// Maps `file` into memory
#[allow(unsafe_code)]
fn map_file(file: &File) -> io::Result<Mmap> {
    // SAFETY: the file is written beside and moved into place ([build]); nothing changes it after,
    // so the mapping's bytes never change under us.
    unsafe { Mmap::map(file) }
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

impl ExampleCorpus {
    pub fn open(path: &Path) -> io::Result<ExampleCorpus> {
        let buffer = map_file(&File::open(path)?)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let int = |i: usize| -> io::Result<i32> {
            buffer
                .get(i * 4..i * 4 + 4)
                .map(|b| i32::from_be_bytes(b.try_into().unwrap()))
                .ok_or_else(|| invalid(format!("{name} isn't an example sentence file of this version")))
        };
        if int(0)? != MAGIC || int(1)? != VERSION {
            return Err(invalid(format!("{name} isn't an example sentence file of this version")));
        }
        let sentences = int(2)? as usize;
        let block_count = int(3)? as usize;
        let key_count = int(4)? as usize;
        let key_bytes = int(5)? as usize;
        let postings = int(6)? as usize;
        let blocks_at = 28;
        let keys_at = blocks_at + 8 * (block_count + 1);
        let key_bytes_at = keys_at + 12 * key_count;
        let postings_at = key_bytes_at + key_bytes;
        let data_at = postings_at + 8 * postings;
        if data_at > buffer.len() {
            return Err(invalid(format!("{name} isn't an example sentence file of this version")));
        }
        Ok(ExampleCorpus {
            buffer,
            sentences,
            key_count,
            blocks_at,
            keys_at,
            key_bytes_at,
            postings_at,
            data_at,
            blocks: Mutex::new(IndexMap::new()),
        })
    }

    /// How many sentences there are
    pub fn sentences(&self) -> usize {
        self.sentences
    }

    fn get_int(&self, at: usize) -> usize {
        i32::from_be_bytes(self.buffer[at..at + 4].try_into().unwrap()) as usize
    }

    fn get_long(&self, at: usize) -> u64 {
        u64::from_be_bytes(self.buffer[at..at + 8].try_into().unwrap())
    }

    /// `word`'s examples (read `reading`, if given) in groups by the particle right after it (or
    /// right `before` it, as Akebi groups them: 十分 after は, を, が), the biggest first and the
    /// others ([Group::particle] None) last; empty if there are none.
    pub fn groups(&self, word: &str, reading: Option<&str>, before: bool) -> Vec<Group> {
        let postings = self.postings(word, reading);
        let mut counts = [0usize; PARTICLES.len() + 1];
        for p in postings {
            counts[group(p, before)] += 1;
        }
        let mut indices: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] > 0).collect();
        indices.sort_by_key(|&i| (i == 0, std::cmp::Reverse(counts[i])));
        indices.into_iter().map(|i| Group::new(i.checked_sub(1).map(|p| PARTICLES[p]), counts[i])).collect()
    }

    /// How many examples `word` has
    pub fn count(&self, word: &str, reading: Option<&str>) -> usize {
        self.postings(word, reading).len()
    }

    /// `count` of `word`'s examples with `particle` right after the word (or `before` it; None:
    /// none of them), from the `from`th; checked examples first, then the shortest.
    pub fn page(&self, word: &str, reading: Option<&str>, particle: Option<&str>, from: usize, count: usize, before: bool) -> Vec<Example> {
        let code = match particle {
            None => 0,
            Some(p) => match PARTICLES.iter().position(|q| *q == p) {
                Some(i) => i + 1,
                None => return Vec::new(),
            },
        };
        let mut postings: Vec<u64> = self.postings(word, reading).into_iter().filter(|&p| group(p, before) == code).collect();
        postings.sort_by_key(|&p| (p & CHECKED == 0, p & 0xff, sentence(p)));
        postings.into_iter().skip(from).take(count).filter_map(|p| self.example(p)).collect()
    }

    /// `word`'s best `count` examples for a card: those with a recording first, then the checked
    /// ones, the shortest first.
    pub fn best(&self, word: &str, reading: Option<&str>, count: usize) -> Vec<Example> {
        let mut postings = self.postings(word, reading);
        postings.sort_by_key(|&p| (p & AUDIO == 0, p & CHECKED == 0, p & 0xff));
        postings.into_iter().take(count).filter_map(|p| self.example(p)).collect()
    }

    /// `word`'s postings: as it's written, with `reading` or without one (any reading if
    /// `reading` isn't given); and for a word in kana, where a sentence writes a word read so in
    /// kana (した for 為る, こと for 事). Each word of a sentence once.
    fn postings(&self, word: &str, reading: Option<&str>) -> Vec<u64> {
        if word.is_empty() {
            return Vec::new();
        }
        let mut out: IndexMap<u64, u64> = IndexMap::new();
        let mut add = |keys: Vec<usize>| {
            for k in keys {
                let (start, n) = self.posting_range(k);
                for i in 0..n {
                    let p = self.get_long(self.postings_at + 8 * (start + i));
                    out.entry((p >> 16) & 0xffff_ffff).or_insert(p);
                }
            }
        };
        let written = format!("W{word}\t");
        match reading.filter(|r| !r.is_empty()) {
            None => add(self.keys_starting_with(&written).collect()),
            Some(reading) => {
                let with_reading = format!("{written}{}", japanese::to_hiragana(reading));
                add(self.keys_starting_with(&with_reading).filter(|&k| self.key_length(k) == with_reading.len()).collect());
                add(self.keys_starting_with(&written).filter(|&k| self.key_length(k) == written.len()).collect());
            }
        }
        if japanese::is_kana_only(word) {
            let key = format!("R{}", japanese::to_hiragana(word));
            add(self.keys_starting_with(&key).filter(|&k| self.key_length(k) == key.len()).collect());
        }
        out.into_values().collect()
    }

    fn key_length(&self, k: usize) -> usize {
        let end = if k + 1 < self.key_count {
            self.get_int(self.keys_at + 12 * (k + 1))
        } else {
            self.postings_at - self.key_bytes_at
        };
        end - self.get_int(self.keys_at + 12 * k)
    }

    fn posting_range(&self, k: usize) -> (usize, usize) {
        (self.get_int(self.keys_at + 12 * k + 4), self.get_int(self.keys_at + 12 * k + 8))
    }

    /// The keys starting with `prefix`
    fn keys_starting_with(&self, prefix: &str) -> std::ops::Range<usize> {
        let p = prefix.as_bytes();
        let mut lo = 0;
        let mut hi = self.key_count;
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.compare_key(mid, p, false) < 0 {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut end = lo;
        while end < self.key_count && self.compare_key(end, p, true) == 0 {
            end += 1;
        }
        lo..end
    }

    /// Key `k` compared with `bytes`; `prefix_only`: 0 if it starts with them
    fn compare_key(&self, k: usize, bytes: &[u8], prefix_only: bool) -> i64 {
        let at = self.key_bytes_at + self.get_int(self.keys_at + 12 * k);
        let length = self.key_length(k);
        for i in 0..length.min(bytes.len()) {
            let d = self.buffer[at + i] as i64 - bytes[i] as i64;
            if d != 0 {
                return d;
            }
        }
        if prefix_only && length >= bytes.len() { 0 } else { length as i64 - bytes.len() as i64 }
    }

    fn record(&self, sentence: usize) -> Option<Arc<Vec<Record>>> {
        let block = sentence / BLOCK;
        {
            let mut blocks = self.blocks.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(records) = blocks.shift_remove(&block) {
                blocks.insert(block, records.clone());
                return Some(records);
            }
        }
        let records = Arc::new(self.read_block(block)?);
        let mut blocks = self.blocks.lock().unwrap_or_else(|e| e.into_inner());
        blocks.insert(block, records.clone());
        while blocks.len() > CACHED_BLOCKS {
            blocks.shift_remove_index(0);
        }
        Some(records)
    }

    /// The block's records; None if its bytes are broken (Kotlin throws)
    fn read_block(&self, block: usize) -> Option<Vec<Record>> {
        let start = self.get_long(self.blocks_at + 8 * block) as usize;
        let end = self.get_long(self.blocks_at + 8 * (block + 1)) as usize;
        let compressed = self.buffer.get(self.data_at + start..self.data_at + end)?;
        let mut bytes = Vec::with_capacity(compressed.len() * 4);
        DeflateDecoder::new(compressed).read_to_end(&mut bytes).ok()?;
        let mut r = Reader { bytes: &bytes, at: 0 };
        let count = BLOCK.min(self.sentences.checked_sub(block * BLOCK)?);
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let jpn = r.varint()?;
            let _eng = r.varint()?;
            let text = r.string()?;
            let translation = r.string()?;
            let furigana = r.string()?;
            let audio = r.varint()?;
            let audio_author = if audio > 0 { r.string()? } else { String::new() };
            let audio_license = if audio > 0 { r.string()? } else { String::new() };
            let tokens = r.varint()? as usize;
            let mut starts = Vec::with_capacity(tokens);
            let mut lengths = Vec::with_capacity(tokens);
            for _ in 0..tokens {
                starts.push(r.varint()? as i64 - 1);
                lengths.push(r.varint()? as usize);
            }
            records.push(Record { jpn, text, translation, furigana, audio, audio_author, audio_license, starts, lengths });
        }
        Some(records)
    }

    fn example(&self, posting: u64) -> Option<Example> {
        let sentence = sentence(posting);
        let records = self.record(sentence)?;
        let record = records.get(sentence % BLOCK)?;
        let token = ((posting >> 16) & 0xff) as usize;
        let start = record.starts.get(token).copied().unwrap_or(-1);
        let word = if start < 0 {
            None
        } else {
            let length = record.lengths.get(token).copied().unwrap_or(0);
            Some(Utf16Indices::new(&record.text).range_to_char(start as usize..start as usize + length))
        };
        let mut credit = format!(
            "<a href=\"https://tatoeba.org/sentences/show/{0}\">Tatoeba #{0}</a> ({SENTENCE_LICENSE})",
            record.jpn
        );
        if record.audio > 0 {
            let by: Vec<&str> = [record.audio_author.as_str(), record.audio_license.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
            credit.push_str(&format!(" · audio: {}", html::escape(&by.join(", "))));
        }
        Some(Example {
            source: example_sentences::TATOEBA.to_string(),
            sentence: record.text.clone(),
            word,
            furigana: if record.furigana.is_empty() { String::new() } else { example_sentences::anki_furigana(&record.furigana) },
            translation: record.translation.clone(),
            audio: (record.audio > 0).then(|| format!("https://api.tatoeba.org/v1/audios/{}/file", record.audio)),
            image: None,
            credit,
            media: format!("hiroi_tatoeba_{}", record.jpn),
        })
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn varint(&mut self) -> Option<u32> {
        let mut v: u32 = 0;
        let mut shift = 0;
        loop {
            let b = *self.bytes.get(self.at)? as u32;
            self.at += 1;
            v |= (b & 0x7f).checked_shl(shift).unwrap_or(0);
            if b < 0x80 {
                return Some(v);
            }
            shift += 7;
        }
    }

    fn string(&mut self) -> Option<String> {
        let n = self.varint()? as usize;
        let s = String::from_utf8_lossy(self.bytes.get(self.at..self.at + n)?).into_owned();
        self.at += n;
        Some(s)
    }
}

/// One of examples.utf's index line's words: the word as written, its reading if given, the form the sentence has, whether checked
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Token {
    pub headword: String,
    pub reading: Option<String>,
    pub surface: String,
    pub checked: bool,
}

impl Token {
    pub fn new(headword: &str, reading: Option<&str>, surface: &str, checked: bool) -> Self {
        Token { headword: headword.to_string(), reading: reading.map(str::to_string), surface: surface.to_string(), checked }
    }

    /// The particle the index line puts in the word's form ({十分に}, {生の}), which is the
    /// particle after it; None if there's none. The word without it is the rest of the form.
    pub fn particle(&self) -> Option<&'static str> {
        let surface_len = utf16_len(&self.surface);
        let katakana = self.reading.as_deref().map(japanese::to_katakana);
        let stems = [Some(self.headword.as_str()), self.reading.as_deref(), katakana.as_deref()];
        stems
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty() && utf16_len(s) < surface_len)
            .find_map(|stem| self.surface.strip_prefix(stem).and_then(|rest| PARTICLES.iter().find(|p| **p == rest).copied()))
    }

    /// How long the word itself is in the sentence: its form without [Token::particle] (in UTF-16
    /// units, as the file has it)
    pub fn word_length(&self) -> usize {
        utf16_len(&self.surface) - self.particle().map_or(0, utf16_len)
    }
}

/// A posting's group: the index of [PARTICLES] (plus one) right after its word, or `before` it; 0 for none
fn group(posting: u64, before: bool) -> usize {
    ((posting >> if before { 48 } else { 8 }) & 0x3f) as usize
}

fn sentence(posting: u64) -> usize {
    ((posting >> 24) & 0xff_ffff) as usize
}

static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([^(\[{~]+)(?:\(([^)]*)\))?(?:\[([0-9]+)\])?(?:\{([^}]*)\})?(~)?$").unwrap());

/// examples.utf's index line (without "B: ") as its words
pub(crate) fn tokens(line: &str) -> Vec<Token> {
    line.split(' ')
        .filter(|t| !t.is_empty())
        .filter_map(|t| {
            let m = TOKEN.captures(t)?;
            let group = |i: usize| m.get(i).map_or("", |g| g.as_str());
            let headword = group(1);
            // (#1234567) tells JMdict entries apart; it's no reading
            let reading = Some(group(2)).filter(|r| !r.is_empty() && !r.starts_with('#'));
            let surface = if group(4).is_empty() { headword } else { group(4) };
            Some(Token::new(headword, reading, surface, !group(5).is_empty()))
        })
        .collect()
}

/// Kotlin's `indexOf(needle, from)` on UTF-16 units
fn index_of(text: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return (from <= text.len()).then_some(from);
    }
    (from..text.len().saturating_sub(needle.len() - 1)).find(|&i| text[i..].starts_with(needle))
}

/// Where each of `tokens` is in `text`, in order: its start (a UTF-16 index, as the file has it), -1
/// if it isn't found near where the one before ends
pub(crate) fn positions(text: &str, tokens: &[Token]) -> Vec<i64> {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut cursor = 0;
    tokens
        .iter()
        .map(|t| {
            let surface: Vec<u16> = t.surface.encode_utf16().collect();
            match index_of(&text, &surface, cursor) {
                Some(at) if at - cursor <= NEAR => {
                    cursor = at + surface.len();
                    at as i64
                }
                _ => -1,
            }
        })
        .collect()
}

static PLAIN_FURIGANA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^|\]]+)(\|[^\]]*)\]").unwrap());

/// Tatoeba's furigana ([食|た]べる) as text, which is the sentence if they're its furigana
pub(crate) fn plain_furigana(furigana: &str) -> String {
    PLAIN_FURIGANA.replace_all(furigana, "${1}").into_owned()
}

/// Lines of `input` as UTF-8 (broken bytes replaced, as Java's readers do), without their line ends
fn each_line(input: impl Read, mut each: impl FnMut(&str)) -> io::Result<()> {
    let mut reader = BufReader::with_capacity(1 << 16, input);
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        each(&String::from_utf8_lossy(&line));
    }
}

/// Each sentence pair of examples.utf: its Tatoeba numbers (Japanese, English), the sentence, its translation and its index line
fn pairs<R: Read>(examples: &dyn Fn() -> io::Result<R>, mut each: impl FnMut(i64, i64, &str, &str, &str)) -> io::Result<()> {
    let mut a: Option<String> = None;
    each_line(examples()?, |line| {
        if let Some(rest) = line.strip_prefix("A: ") {
            a = Some(rest.to_string());
        } else if let (Some(index), Some(_)) = (line.strip_prefix("B: "), &a) {
            let pair = a.take().unwrap();
            let Some(tab) = pair.find('\t') else { return };
            let Some(id) = pair.rfind("#ID=") else { return };
            if id < tab {
                return;
            }
            let numbers: Vec<i64> = pair[id + 4..].split('_').map(|n| n.parse::<i32>().map_or(-1, i64::from)).collect();
            let eng = numbers.first().copied().unwrap_or(-1);
            let jpn = numbers.get(1).copied().unwrap_or(-1);
            if jpn < 0 {
                return;
            }
            each(jpn, eng, &pair[..tab], &pair[tab + 1..id], index);
        }
    })
}

fn varint(out: &mut Vec<u8>, value: u32) {
    let mut v = value;
    while v >= 0x80 {
        out.push(((v & 0x7f) | 0x80) as u8);
        v >>= 7;
    }
    out.push(v as u8);
}

fn string(out: &mut Vec<u8>, s: &str) {
    varint(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

/// The index of [PARTICLES] (plus one) of `p`; 0 if it isn't one
fn particle_code(p: &str) -> u64 {
    PARTICLES.iter().position(|q| *q == p).map_or(0, |i| i as u64 + 1)
}

/// The index of [PARTICLES] (plus one) of the particle right after word `t` of `tokens`, in its form or the next word; 0 if there's none
fn particle_after(tokens: &[Token], starts: &[i64], t: usize) -> u64 {
    if let Some(p) = tokens[t].particle() {
        return particle_code(p);
    }
    if starts[t] < 0 || t + 1 >= tokens.len() {
        return 0;
    }
    if starts[t + 1] != starts[t] + utf16_len(&tokens[t].surface) as i64 {
        return 0;
    }
    particle_code(&tokens[t + 1].surface)
}

/// The index of [PARTICLES] (plus one) of the particle right before word `t` of `tokens`: the word before, or the end of its form; 0 if there's none
fn particle_before(tokens: &[Token], starts: &[i64], t: usize) -> u64 {
    if starts[t] < 0 || t == 0 || starts[t - 1] < 0 {
        return 0;
    }
    let previous = &tokens[t - 1];
    if starts[t - 1] + utf16_len(&previous.surface) as i64 != starts[t] {
        return 0;
    }
    particle_code(previous.particle().unwrap_or(&previous.surface))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Deletes the files given when dropped (Kotlin's `finally`)
struct Cleanup(Vec<PathBuf>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Builds the file at `out` from examples.utf (`examples` opens it, uncompressed: it's read
/// twice), Tatoeba's furigana (`furigana`, its jpn_transcriptions.tsv) and its list of
/// recordings (`audio`, jpn_sentences_with_audio.tsv), both optional; `progress` gets the
/// share done (0–1) now and then. Returns how many sentences it has.
pub fn build<R: Read>(
    examples: &dyn Fn() -> io::Result<R>,
    furigana: Option<&mut dyn Read>,
    audio: Option<&mut dyn Read>,
    out: &Path,
    progress: &dyn Fn(f32),
) -> io::Result<usize> {
    // The sentences' Tatoeba numbers, to keep only their furigana
    let mut ids: HashMap<i64, usize> = HashMap::new();
    pairs(examples, |jpn, _, _, _, _| {
        let next = ids.len();
        ids.entry(jpn).or_insert(next);
    })?;
    progress(0.1);

    // Recordings that may be used outside Tatoeba (with a license): their number, who made them, the license
    struct Recording {
        id: u32,
        author: String,
        license: String,
    }
    let mut recordings: HashMap<i64, Recording> = HashMap::new();
    if let Some(audio) = audio {
        each_line(audio, |line| {
            let c: Vec<&str> = line.split('\t').collect();
            let Some(jpn) = c.first().and_then(|s| s.parse::<i32>().ok()).map(i64::from) else { return };
            let Some(license) = c.get(3).filter(|l| !l.is_empty() && **l != "\\N") else { return };
            let Some(id) = c.get(1).and_then(|s| s.parse::<i32>().ok()) else { return };
            if ids.contains_key(&jpn) && !recordings.contains_key(&jpn) {
                let author = c.get(2).filter(|a| **a != "\\N").map_or(String::new(), |a| a.to_string());
                recordings.insert(jpn, Recording { id: id as u32, author, license: license.to_string() });
            }
        })?;
    }

    // Furigana, each sentence's by its index
    let mut ruby: Vec<Option<String>> = vec![None; ids.len()];
    if let Some(furigana) = furigana {
        each_line(furigana, |line| {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 5 || c[2] != "Hrkt" {
                return;
            }
            let Some(&index) = c[0].parse::<i32>().ok().and_then(|n| ids.get(&i64::from(n))) else { return };
            ruby[index] = Some(c[4].to_string());
        })?;
    }
    progress(0.4);

    // The sentences, in blocks, and each key's postings
    let mut postings: HashMap<String, Vec<u64>> = HashMap::new();
    let data = with_suffix(out, ".data");
    let writing = with_suffix(out, ".writing");
    let _cleanup = Cleanup(vec![data.clone(), writing.clone()]);
    let mut block_offsets: Vec<u64> = vec![0];
    let mut count = 0usize;
    {
        let mut data_out = io::BufWriter::new(File::create(&data)?);
        let mut block: Vec<u8> = Vec::new();
        let mut failed: Option<io::Error> = None;
        let flush = |block: &mut Vec<u8>, data_out: &mut io::BufWriter<File>, offsets: &mut Vec<u64>| -> io::Result<()> {
            if block.is_empty() {
                return Ok(());
            }
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(9));
            encoder.write_all(block)?;
            let compressed = encoder.finish()?;
            data_out.write_all(&compressed)?;
            offsets.push(offsets.last().unwrap() + compressed.len() as u64);
            block.clear();
            Ok(())
        };
        let total = ids.len().max(1);
        pairs(examples, |jpn, eng, text, translation, index| {
            if count >= MAX_SENTENCES || failed.is_some() {
                return;
            }
            let tokens: Vec<Token> = tokens(index).into_iter().take(MAX_TOKENS).collect();
            let starts = positions(text, &tokens);
            let furigana_text = ids
                .get(&jpn)
                .and_then(|&i| ruby[i].as_deref())
                .filter(|f| plain_furigana(f) == text)
                .unwrap_or("");
            let recording = recordings.get(&jpn);
            varint(&mut block, jpn as u32);
            varint(&mut block, eng as u32);
            string(&mut block, text);
            string(&mut block, translation);
            string(&mut block, furigana_text);
            varint(&mut block, recording.map_or(0, |r| r.id));
            if let Some(r) = recording {
                string(&mut block, &r.author);
                string(&mut block, &r.license);
            }
            varint(&mut block, tokens.len() as u32);
            for (t, token) in tokens.iter().enumerate() {
                varint(&mut block, (starts[t] + 1) as u32);
                varint(&mut block, token.word_length() as u32);
            }
            let length = utf16_len(text).min(255) as u64;
            for (t, token) in tokens.iter().enumerate() {
                let after = particle_after(&tokens, &starts, t);
                let before = particle_before(&tokens, &starts, t);
                let posting = (before << 48)
                    | ((count as u64) << 24)
                    | ((t as u64) << 16)
                    | if recording.is_some() { AUDIO } else { 0 }
                    | if token.checked { CHECKED } else { 0 }
                    | (after << 8)
                    | length;
                let reading = token.reading.as_deref().map(japanese::to_hiragana);
                postings.entry(format!("W{}\t{}", token.headword, reading.as_deref().unwrap_or(""))).or_default().push(posting);
                // Read so, written in kana: found by the reading too (した for 為る)
                let kana_reading =
                    reading.clone().or_else(|| japanese::is_kana_only(&token.headword).then(|| japanese::to_hiragana(&token.headword)));
                if let Some(kana) = kana_reading
                    && japanese::is_kana_only(&token.surface)
                {
                    postings.entry(format!("R{kana}")).or_default().push(posting);
                }
            }
            count += 1;
            if count.is_multiple_of(BLOCK)
                && let Err(e) = flush(&mut block, &mut data_out, &mut block_offsets)
            {
                failed = Some(e);
            }
            if count.is_multiple_of(5000) {
                progress(0.4 + 0.5 * count as f32 / total as f32);
            }
        })?;
        if let Some(e) = failed {
            return Err(e);
        }
        flush(&mut block, &mut data_out, &mut block_offsets)?;
        data_out.flush()?;
    }

    // The file: header, block offsets, keys (sorted as bytes), their names, postings, then the blocks
    let mut keys: Vec<&String> = postings.keys().collect();
    keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    let key_bytes: usize = keys.iter().map(|k| k.len()).sum();
    let posting_count: usize = postings.values().map(Vec::len).sum();
    {
        let mut o = io::BufWriter::with_capacity(1 << 16, File::create(&writing)?);
        for v in [MAGIC, VERSION, count as i32, (block_offsets.len() - 1) as i32, keys.len() as i32, key_bytes as i32, posting_count as i32] {
            o.write_all(&v.to_be_bytes())?;
        }
        for offset in &block_offsets {
            o.write_all(&offset.to_be_bytes())?;
        }
        let mut key_at = 0i32;
        let mut posting_at = 0i32;
        for key in &keys {
            let list = &postings[*key];
            o.write_all(&key_at.to_be_bytes())?;
            o.write_all(&posting_at.to_be_bytes())?;
            o.write_all(&(list.len() as i32).to_be_bytes())?;
            key_at += key.len() as i32;
            posting_at += list.len() as i32;
        }
        for key in &keys {
            o.write_all(key.as_bytes())?;
        }
        for key in &keys {
            for p in &postings[*key] {
                o.write_all(&p.to_be_bytes())?;
            }
        }
        io::copy(&mut File::open(&data)?, &mut o)?;
        o.flush()?;
    }
    if out.exists() {
        std::fs::remove_file(out)
            .map_err(|_| io::Error::other(format!("Couldn't move {} into place", out.file_name().unwrap_or_default().to_string_lossy())))?;
    }
    std::fs::rename(&writing, out)
        .map_err(|_| io::Error::other(format!("Couldn't move {} into place", out.file_name().unwrap_or_default().to_string_lossy())))?;
    progress(1.0);
    Ok(count)
}

#[cfg(test)]
#[path = "example_corpus_tests.rs"]
mod tests;
