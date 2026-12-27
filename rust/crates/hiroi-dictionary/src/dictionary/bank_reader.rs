//! Port of the Kotlin core's `dictionary/BankReader.kt`.

use std::borrow::Cow;
use std::io::{self, Read};

use crate::org_json::{kotlin_double, quote};

/// A value of a bank row: strings, numbers, booleans and null as they are (numbers as `Long`, or
/// `Double` if they have a fraction or exponent), arrays and objects inside a row as their JSON
/// text, untouched ([`Value::Raw`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Long(i64),
    Double(f64),
    String(String),
    /// An array or object inside a row, as its JSON text
    Raw(String),
}

#[derive(Debug)]
pub enum BankError {
    /// `at` is a byte offset in the bank (the Kotlin counts UTF-16 characters)
    BadJson { at: u64, expected: String },
    NotText { index: usize, row: String },
    Io(io::Error),
}

impl std::fmt::Display for BankError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BankError::BadJson { at, expected } => write!(f, "Bad JSON at byte {at}: expected {expected}"),
            BankError::NotText { index, row } => write!(f, "Row value {index} is not text: {row}"),
            BankError::Io(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for BankError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BankError::Io(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}

impl From<io::Error> for BankError {
    fn from(e: io::Error) -> Self {
        BankError::Io(e)
    }
}

/// Reads the rows of a Yomitan bank file (a JSON array of arrays) without building a JSON tree:
/// see [`Value`]. Glossaries are stored as JSON text, so they need no parsing and writing back.
///
/// The input is UTF-8 bytes (the Kotlin reads a `java.io.Reader`); invalid UTF-8 in a value
/// becomes U+FFFD, as a Java reader decodes it.
pub struct BankReader<R: Read> {
    input: R,
    // What's been read of [input] and not yet used: a bank can be far bigger than what's kept.
    buffer: Vec<u8>,
    length: usize,
    pos: usize,
    /// Where the value being read starts in [buffer], which keeps it until it's read
    mark: Option<usize>,
    /// Bytes before [buffer]'s first, for errors
    dropped: u64,
}

impl BankReader<io::Empty> {
    /// Reads `text`, all of it already in memory
    pub fn of_text(text: &str) -> Self {
        BankReader {
            input: io::empty(),
            length: text.len(),
            buffer: text.as_bytes().to_vec(),
            pos: 0,
            mark: None,
            dropped: 0,
        }
    }
}

impl<R: Read> BankReader<R> {
    pub fn new(input: R) -> Self {
        BankReader {
            input,
            buffer: vec![0; 1 << 16],
            length: 0,
            pos: 0,
            mark: None,
            dropped: 0,
        }
    }

    /// Reads more of [input], dropping what's been used; false at its end.
    fn fill(&mut self) -> Result<bool, BankError> {
        let keep = self.mark.unwrap_or(self.pos);
        if keep > 0 {
            self.buffer.copy_within(keep..self.length, 0);
            self.length -= keep;
            self.pos -= keep;
            if let Some(mark) = self.mark.as_mut() {
                *mark -= keep;
            }
            self.dropped += keep as u64;
        }
        if self.length == self.buffer.len() {
            let size = (self.buffer.len() * 2).max(1 << 12);
            self.buffer.resize(size, 0);
        }
        loop {
            match self.input.read(&mut self.buffer[self.length..]) {
                Ok(0) => return Ok(false),
                Ok(n) => {
                    self.length += n;
                    return Ok(true);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Whether there's a byte at [pos], reading more if needed
    #[inline]
    fn more(&mut self) -> Result<bool, BankError> {
        if self.pos < self.length { Ok(true) } else { self.fill() }
    }

    /// Whether there are `n` bytes from [pos] on
    fn has(&mut self, n: usize) -> Result<bool, BankError> {
        while self.length - self.pos < n {
            if !self.fill()? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What's from [mark] to [pos]; no more mark
    fn marked(&mut self) -> String {
        let mark = self.mark.take().expect("a mark");
        String::from_utf8_lossy(&self.buffer[mark..self.pos]).into_owned()
    }

    /// Calls `each` with the values of every row, in order.
    pub fn for_each_row<E: From<BankError>>(&mut self, mut each: impl FnMut(Vec<Value>) -> Result<(), E>) -> Result<(), E> {
        // a byte order mark
        if self.has(3)? && self.buffer[self.pos..self.pos + 3] == [0xEF, 0xBB, 0xBF] {
            self.pos += 3;
        }
        self.expect(b'[')?;
        if self.peek()? == b']' {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.expect(b'[')?;
            let mut values = Vec::with_capacity(8);
            if self.peek()? == b']' {
                self.pos += 1;
            } else {
                loop {
                    values.push(self.value()?);
                    match self.next()? {
                        b',' => continue,
                        b']' => break,
                        _ => return Err(self.fail("',' or ']'").into()),
                    }
                }
            }
            each(values)?;
            match self.next()? {
                b',' => continue,
                b']' => return Ok(()),
                _ => return Err(self.fail("',' or ']'").into()),
            }
        }
    }

    fn value(&mut self) -> Result<Value, BankError> {
        match self.peek()? {
            b'"' => Ok(Value::String(self.string()?)),
            b'[' | b'{' => {
                self.mark = Some(self.pos);
                self.skip_nested()?;
                Ok(Value::Raw(self.marked()))
            }
            b't' => self.word(b"true", Value::Bool(true)),
            b'f' => self.word(b"false", Value::Bool(false)),
            b'n' => self.word(b"null", Value::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(self.fail("a value")),
        }
    }

    fn string(&mut self) -> Result<String, BankError> {
        self.pos += 1; // the opening quote
        self.mark = Some(self.pos);
        // Most strings have no escapes: those are just what's between the quotes.
        loop {
            match self.buffer[self.pos..self.length].iter().position(|&b| b == b'"' || b == b'\\') {
                Some(i) => {
                    self.pos += i;
                    if self.buffer[self.pos] == b'"' {
                        let s = self.marked();
                        self.pos += 1;
                        return Ok(s);
                    }
                    break;
                }
                None => {
                    self.pos = self.length;
                    if !self.fill()? {
                        self.mark = None;
                        return Err(self.fail("the end of the string"));
                    }
                }
            }
        }
        let mark = self.mark.take().expect("a mark");
        let mut out: Vec<u8> = Vec::with_capacity(self.pos - mark + 16);
        out.extend_from_slice(&self.buffer[mark..self.pos]);
        // A \u escape of a high surrogate, waiting for the low one after it (Kotlin's UTF-16
        // string puts the two together by itself)
        let mut high: Option<u32> = None;
        while self.more()? {
            let c = self.buffer[self.pos];
            self.pos += 1;
            if c == b'\\' && self.more()? && self.buffer[self.pos] == b'u' {
                self.pos += 1;
                if !self.has(4)? {
                    return Err(self.fail("four hex digits"));
                }
                let hex = std::str::from_utf8(&self.buffer[self.pos..self.pos + 4]).ok();
                let Some(unit) = hex.and_then(|h| u32::from_str_radix(h, 16).ok()) else {
                    return Err(self.fail("four hex digits"));
                };
                self.pos += 4;
                match unit {
                    0xD800..=0xDBFF => {
                        if high.replace(unit).is_some() {
                            push_char(&mut out, char::REPLACEMENT_CHARACTER);
                        }
                    }
                    0xDC00..=0xDFFF => match high.take() {
                        Some(h) => {
                            let cp = 0x10000 + ((h - 0xD800) << 10) + (unit - 0xDC00);
                            push_char(&mut out, char::from_u32(cp).unwrap_or(char::REPLACEMENT_CHARACTER));
                        }
                        None => push_char(&mut out, char::REPLACEMENT_CHARACTER),
                    },
                    _ => {
                        if high.take().is_some() {
                            push_char(&mut out, char::REPLACEMENT_CHARACTER);
                        }
                        push_char(&mut out, char::from_u32(unit).unwrap_or(char::REPLACEMENT_CHARACTER));
                    }
                }
                continue;
            }
            if high.take().is_some() {
                push_char(&mut out, char::REPLACEMENT_CHARACTER);
            }
            match c {
                b'"' => return Ok(String::from_utf8_lossy(&out).into_owned()),
                b'\\' => {
                    if !self.more()? {
                        break;
                    }
                    let e = self.buffer[self.pos];
                    self.pos += 1;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0C),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        _ => return Err(self.fail("an escape")),
                    }
                }
                _ => out.push(c),
            }
        }
        Err(self.fail("the end of the string"))
    }

    /// Moves past the array or object at [pos], strings in it included.
    fn skip_nested(&mut self) -> Result<(), BankError> {
        let mut depth = 0i32;
        while self.more()? {
            match self.buffer[self.pos] {
                b'[' | b'{' => depth += 1,
                b']' | b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += 1;
                        return Ok(());
                    }
                }
                b'"' => {
                    self.pos += 1;
                    while self.more()? && self.buffer[self.pos] != b'"' {
                        if self.buffer[self.pos] == b'\\' {
                            self.pos += 1;
                            if !self.more()? {
                                break;
                            }
                        }
                        self.pos += 1;
                    }
                }
                _ => {}
            }
            self.pos += 1;
        }
        Err(self.fail("the end of the array or object"))
    }

    fn number(&mut self) -> Result<Value, BankError> {
        self.mark = Some(self.pos);
        let mut fraction = false;
        while self.more()? {
            match self.buffer[self.pos] {
                b'0'..=b'9' | b'-' | b'+' => {}
                b'.' | b'e' | b'E' => fraction = true,
                _ => break,
            }
            self.pos += 1;
        }
        let number = self.marked();
        if !fraction && let Ok(n) = number.parse::<i64>() {
            return Ok(Value::Long(n));
        }
        match number.parse::<f64>() {
            Ok(d) => Ok(Value::Double(d)),
            Err(_) => Err(self.fail("a number")),
        }
    }

    fn word(&mut self, word: &[u8], value: Value) -> Result<Value, BankError> {
        if !self.has(word.len())? || &self.buffer[self.pos..self.pos + word.len()] != word {
            return Err(self.fail(std::str::from_utf8(word).unwrap_or_default()));
        }
        self.pos += word.len();
        Ok(value)
    }

    /// The next byte that isn't whitespace, without moving past it.
    fn peek(&mut self) -> Result<u8, BankError> {
        while self.more()? && matches!(self.buffer[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
        if !self.more()? {
            return Err(self.fail("more"));
        }
        Ok(self.buffer[self.pos])
    }

    fn next(&mut self) -> Result<u8, BankError> {
        let c = self.peek()?;
        self.pos += 1;
        Ok(c)
    }

    fn expect(&mut self, c: u8) -> Result<(), BankError> {
        if self.next()? != c {
            self.pos -= 1;
            return Err(self.fail(&format!("'{}'", c as char)));
        }
        Ok(())
    }

    fn fail(&self, expected: &str) -> BankError {
        BankError::BadJson {
            at: self.dropped + self.pos as u64,
            expected: expected.to_string(),
        }
    }
}

fn push_char(out: &mut Vec<u8>, c: char) {
    let mut buf = [0u8; 4];
    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
}

/// The values of a row read as fields (Kotlin's `List<Any?>.str/int/long/text`)
pub trait Row {
    /// Row value `i` as text: "" for null or missing, numbers and nested JSON as written.
    fn str(&self, i: usize) -> Cow<'_, str>;
    /// Row value `i` as a number, 0 if it isn't one, as org.json's optInt.
    fn int(&self, i: usize) -> i32;
    fn long(&self, i: usize) -> i64;
    /// Row value `i`, which must be text.
    fn text(&self, i: usize) -> Result<&str, BankError>;
}

impl Row for [Value] {
    fn str(&self, i: usize) -> Cow<'_, str> {
        match self.get(i) {
            None | Some(Value::Null) => Cow::Borrowed(""),
            Some(Value::String(s)) | Some(Value::Raw(s)) => Cow::Borrowed(s),
            Some(Value::Double(v)) => Cow::Owned(if v % 1.0 == 0.0 && v.abs() < 1e15 {
                (*v as i64).to_string()
            } else {
                kotlin_double(*v)
            }),
            Some(Value::Long(v)) => Cow::Owned(v.to_string()),
            Some(Value::Bool(b)) => Cow::Borrowed(if *b { "true" } else { "false" }),
        }
    }

    fn int(&self, i: usize) -> i32 {
        match self.get(i) {
            Some(Value::Long(v)) => *v as i32,
            Some(Value::Double(v)) => *v as i32,
            Some(Value::String(s)) => s.trim().parse::<f64>().map(|d| d as i32).unwrap_or(0),
            _ => 0,
        }
    }

    fn long(&self, i: usize) -> i64 {
        match self.get(i) {
            Some(Value::Long(v)) => *v,
            Some(Value::Double(v)) => *v as i64,
            Some(Value::String(s)) => s.trim().parse::<f64>().map(|d| d as i64).unwrap_or(0),
            _ => 0,
        }
    }

    fn text(&self, i: usize) -> Result<&str, BankError> {
        match self.get(i) {
            Some(Value::String(s)) => Ok(s),
            _ => Err(BankError::NotText {
                index: i,
                row: format!("{self:?}"),
            }),
        }
    }
}

/// `value` as JSON text.
pub fn json(value: &Value) -> Cow<'_, str> {
    match value {
        Value::Null => Cow::Borrowed("null"),
        Value::String(s) => Cow::Owned(quote(s)),
        Value::Raw(s) => Cow::Borrowed(s),
        Value::Double(v) => Cow::Owned(if v.is_finite() { kotlin_double(*v) } else { "null".to_string() }),
        Value::Long(v) => Cow::Owned(v.to_string()),
        Value::Bool(b) => Cow::Borrowed(if *b { "true" } else { "false" }),
    }
}

#[cfg(test)]
#[path = "bank_reader_tests.rs"]
mod tests;
