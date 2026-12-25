//! Port of the Kotlin core's `anki/Bzip2InputStream.kt`.

use std::io::{self, BufReader, Read};

const BLOCK_MAGIC: u64 = 0x3141_5926_5359;
const END_MAGIC: u64 = 0x1772_4538_5090;
const MAX_CODE_LENGTH: usize = 20;

/// bzip2's CRC-32: the usual polynomial, but most significant bit first
static CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u32) << 24;
        let mut k = 0;
        while k < 8 {
            c = if c & (1 << 31) != 0 { (c << 1) ^ 0x04c1_1db7 } else { c << 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

fn error(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Reads a bzip2 file (`input`), as `bzcat` does, for Tatoeba's exports (its furigana and the
/// list of its recordings come as .tsv.bz2). Streams written one after the other are read as
/// one. Each block's checksum is checked, so a broken download fails rather than reading wrong.
///
/// The format is Julian Seward's: each block of up to 900 kB was run-length encoded, sorted
/// (Burrows–Wheeler), move-to-front coded and Huffman coded, which this undoes in reverse.
pub struct Bzip2InputStream<R: Read> {
    input: BufReader<R>,

    bits: u64,
    bit_count: u32,

    /// The block being read out, after the Burrows–Wheeler transform: each entry's next index above its byte
    tt: Vec<u32>,
    block_length: usize,
    produced: usize,
    position: u32,

    /// The run-length decoding of the block's output: the last byte, how often it came in a row, and repeats still to give
    last: i32,
    run_length: u32,
    repeats: u32,

    block_crc: u32,
    crc: u32,
    block_size: usize,
    done: bool,
}

impl<R: Read> Bzip2InputStream<R> {
    /// Reads the stream's header; an error if `input` isn't bzip2 (Kotlin's constructor throws).
    pub fn new(input: R) -> io::Result<Self> {
        let mut stream = Bzip2InputStream {
            input: BufReader::with_capacity(1 << 16, input),
            bits: 0,
            bit_count: 0,
            tt: Vec::new(),
            block_length: 0,
            produced: 0,
            position: 0,
            last: -1,
            run_length: 0,
            repeats: 0,
            block_crc: 0,
            crc: u32::MAX,
            block_size: 0,
            done: false,
        };
        stream.read_stream_header(true)?;
        Ok(stream)
    }

    /// The next byte, or `None` at the end (Kotlin's `read()`).
    pub fn read_byte(&mut self) -> io::Result<Option<u8>> {
        loop {
            if self.repeats > 0 {
                self.repeats -= 1;
                return Ok(Some(self.emit(self.last as u8)));
            }
            if self.done {
                return Ok(None);
            }
            if self.produced == self.block_length {
                if self.block_length > 0 {
                    self.finish_block()?;
                }
                if !self.next_block()? {
                    return Ok(None);
                }
                continue;
            }
            self.position = self.tt[self.position as usize];
            let b = (self.position & 0xff) as i32;
            self.position >>= 8;
            self.produced += 1;
            if self.run_length == 4 {
                // After four of the same byte comes how many more there are
                self.repeats = b as u32;
                self.run_length = 0;
                continue;
            }
            if b == self.last {
                self.run_length += 1;
            } else {
                self.last = b;
                self.run_length = 1;
            }
            return Ok(Some(self.emit(b as u8)));
        }
    }

    fn in_byte(&mut self) -> io::Result<Option<u8>> {
        let mut one = [0u8];
        loop {
            match self.input.read(&mut one) {
                Ok(0) => return Ok(None),
                Ok(_) => return Ok(Some(one[0])),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }

    fn emit(&mut self, b: u8) -> u8 {
        self.crc = (self.crc << 8) ^ CRC_TABLE[(((self.crc >> 24) ^ b as u32) & 0xff) as usize];
        b
    }

    fn finish_block(&self) -> io::Result<()> {
        if !self.crc != self.block_crc {
            return Err(error("bzip2: a block's checksum doesn't match (broken file)"));
        }
        Ok(())
    }

    /// "BZh" and the block size; false at the end of the input (only allowed after a first stream)
    fn read_stream_header(&mut self, first: bool) -> io::Result<bool> {
        let b = self.in_byte()?;
        if b.is_none() && !first {
            return Ok(false);
        }
        if b != Some(b'B') || self.in_byte()? != Some(b'Z') || self.in_byte()? != Some(b'h') {
            return Err(error("not a bzip2 file"));
        }
        let level = self.in_byte()?.map_or(-1, |b| b as i32 - '0' as i32);
        if !(1..=9).contains(&level) {
            return Err(error("bzip2: bad block size"));
        }
        self.block_size = level as usize * 100_000;
        if self.tt.len() < self.block_size {
            self.tt = vec![0; self.block_size];
        }
        self.bits = 0;
        self.bit_count = 0;
        Ok(true)
    }

    /// Reads the next block into `tt`; false at the end
    fn next_block(&mut self) -> io::Result<bool> {
        loop {
            let magic = self.read_bits(48)?;
            if magic == END_MAGIC {
                self.read_bits(32)?; // the stream's checksum, which the blocks' already cover
                if !self.read_stream_header(false)? {
                    self.done = true;
                    return Ok(false);
                }
                continue;
            }
            if magic != BLOCK_MAGIC {
                return Err(error("bzip2: bad block"));
            }
            self.read_block()?;
            return Ok(true);
        }
    }

    fn read_block(&mut self) -> io::Result<()> {
        self.block_crc = self.read_bits(32)? as u32;
        if self.bit()? == 1 {
            return Err(error("bzip2: randomised blocks aren't supported"));
        }
        let origin = self.read_bits(24)? as usize;

        // The bytes the block uses
        let mut used = [0u32; 256];
        let mut n_used = 0usize;
        let ranges = self.read_bits(16)? as u32;
        for i in 0..16 {
            if ranges & (0x8000 >> i) != 0 {
                let set = self.read_bits(16)? as u32;
                for j in 0..16 {
                    if set & (0x8000 >> j) != 0 {
                        used[n_used] = i * 16 + j;
                        n_used += 1;
                    }
                }
            }
        }
        if n_used == 0 {
            return Err(error("bzip2: empty symbol map"));
        }
        let alphabet = n_used + 2;

        // The Huffman tables and which one each run of 50 symbols uses
        let groups = self.read_bits(3)? as usize;
        if !(2..=6).contains(&groups) {
            return Err(error("bzip2: bad number of tables"));
        }
        let selector_count = self.read_bits(15)? as usize;
        if selector_count < 1 {
            return Err(error("bzip2: no selectors"));
        }
        let mut order: Vec<u8> = (0..groups as u8).collect();
        let mut selectors = vec![0u8; selector_count];
        for selector in selectors.iter_mut() {
            let mut j = 0;
            while self.bit()? == 1 {
                j += 1;
                if j >= groups {
                    return Err(error("bzip2: bad selector"));
                }
            }
            let v = order[j];
            order.copy_within(0..j, 1);
            order[0] = v;
            *selector = v;
        }
        let mut tables = Vec::with_capacity(groups);
        for _ in 0..groups {
            let mut lengths = vec![0u32; alphabet];
            let mut length = self.read_bits(5)? as i32;
            for slot in lengths.iter_mut() {
                loop {
                    if !(1..=20).contains(&length) {
                        return Err(error("bzip2: bad code length"));
                    }
                    if self.bit()? == 0 {
                        break;
                    }
                    if self.bit()? == 0 {
                        length += 1;
                    } else {
                        length -= 1;
                    }
                }
                *slot = length as u32;
            }
            tables.push(Huffman::new(&lengths));
        }

        // The symbols: runs of the front byte (RUNA, RUNB as a number in base 2), move-to-front indices, the end
        let end = n_used + 1;
        let mut mtf: [u8; 256] = std::array::from_fn(|i| i as u8);
        let mut counts = [0usize; 256];
        let mut n = 0usize;
        let mut group = 0usize;
        let mut left = 0;
        let mut table = 0usize;
        let block_size = self.block_size;
        let mut symbol = |this: &mut Self| -> io::Result<usize> {
            if left == 0 {
                if group >= selector_count {
                    return Err(error("bzip2: ran out of selectors"));
                }
                table = selectors[group] as usize;
                group += 1;
                left = 50;
            }
            left -= 1;
            tables[table].decode(this)
        };
        let mut sym = symbol(self)?;
        while sym != end {
            if sym <= 1 {
                let mut run = 0usize;
                let mut weight = 1usize;
                while sym <= 1 {
                    run += (sym + 1) * weight;
                    weight <<= 1;
                    if weight > block_size * 2 {
                        return Err(error("bzip2: run too long"));
                    }
                    sym = symbol(self)?;
                }
                let b = used[mtf[0] as usize];
                if n + run > block_size {
                    return Err(error("bzip2: block too long"));
                }
                counts[b as usize] += run;
                self.tt[n..n + run].fill(b);
                n += run;
            } else {
                if n >= block_size {
                    return Err(error("bzip2: block too long"));
                }
                let index = sym - 1;
                let v = mtf[index];
                mtf.copy_within(0..index, 1);
                mtf[0] = v;
                let b = used[v as usize];
                counts[b as usize] += 1;
                self.tt[n] = b;
                n += 1;
                sym = symbol(self)?;
            }
        }
        if origin >= n {
            return Err(error("bzip2: bad origin"));
        }

        // Undoes the sort: each byte's entry gets the index of the one that follows it
        let mut sum = 0usize;
        let mut start = [0usize; 256];
        for (s, count) in start.iter_mut().zip(counts) {
            *s = sum;
            sum += count;
        }
        for i in 0..n {
            let b = (self.tt[i] & 0xff) as usize;
            self.tt[start[b]] |= (i as u32) << 8;
            start[b] += 1;
        }
        self.position = self.tt[origin] >> 8;
        self.block_length = n;
        self.produced = 0;
        self.last = -1;
        self.run_length = 0;
        self.crc = u32::MAX;
        Ok(())
    }

    fn bit(&mut self) -> io::Result<u32> {
        Ok(self.read_bits(1)? as u32)
    }

    fn read_bits(&mut self, n: u32) -> io::Result<u64> {
        while self.bit_count < n {
            let Some(b) = self.in_byte()? else {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "bzip2: file ends too soon"));
            };
            self.bits = (self.bits << 8) | b as u64;
            self.bit_count += 8;
        }
        self.bit_count -= n;
        Ok((self.bits >> self.bit_count) & ((1u64 << n) - 1))
    }
}

impl<R: Read> Read for Bzip2InputStream<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < buf.len() {
            match self.read_byte()? {
                Some(b) => {
                    buf[n] = b;
                    n += 1;
                }
                None => break,
            }
        }
        Ok(n)
    }
}

/// A Huffman table as bzip2 makes its decoding tables (hbCreateDecodeTables)
struct Huffman {
    min_length: usize,
    max_length: usize,
    limit: [i32; MAX_CODE_LENGTH + 2],
    base: [i32; MAX_CODE_LENGTH + 2],
    perm: Vec<usize>,
}

impl Huffman {
    fn new(lengths: &[u32]) -> Self {
        let min_length = *lengths.iter().min().unwrap() as usize;
        let max_length = *lengths.iter().max().unwrap() as usize;
        let mut limit = [0i32; MAX_CODE_LENGTH + 2];
        let mut base = [0i32; MAX_CODE_LENGTH + 2];
        let mut perm = vec![0usize; lengths.len()];
        let mut p = 0;
        for length in min_length..=max_length {
            for (s, &l) in lengths.iter().enumerate() {
                if l as usize == length {
                    perm[p] = s;
                    p += 1;
                }
            }
        }
        for &length in lengths {
            base[length as usize + 1] += 1;
        }
        for i in 1..base.len() {
            base[i] += base[i - 1];
        }
        let mut code = 0i32;
        for length in min_length..=max_length {
            code += base[length + 1] - base[length];
            limit[length] = code - 1;
            code <<= 1;
        }
        for length in min_length + 1..=max_length {
            base[length] = ((limit[length - 1] + 1) << 1) - base[length];
        }
        Huffman { min_length, max_length, limit, base, perm }
    }

    fn decode<R: Read>(&self, input: &mut Bzip2InputStream<R>) -> io::Result<usize> {
        let mut length = self.min_length;
        let mut code = input.read_bits(length as u32)? as i32;
        while code > self.limit[length] {
            length += 1;
            if length > self.max_length {
                return Err(error("bzip2: bad code"));
            }
            code = (code << 1) | input.bit()? as i32;
        }
        let index = code - self.base[length];
        if index < 0 || index as usize >= self.perm.len() {
            return Err(error("bzip2: bad code"));
        }
        Ok(self.perm[index as usize])
    }
}

#[cfg(test)]
#[path = "bzip2_input_stream_tests.rs"]
mod tests;
