//! Port of the Kotlin core's `stats/LookupHistory.kt`.
//!
//! Java's `LocalDate` is the small [LocalDate] here, and a `ZoneId` a [Zone]: core can't read the
//! system's time zone rules, so the platform gives its offset from UTC at each instant (daylight
//! saving included), or a fixed one.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use indexmap::{IndexMap, IndexSet};
use regex::Regex;

/// A word of the [LookupHistory]: how often it was looked up, when first and last, and how many
/// cards were added for it. A word cards were added for but that was never looked up has the
/// time of its first card as `first` and `last`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WordStats {
    pub word: String,
    pub reading: String,
    pub lookups: i32,
    pub first: i64,
    pub last: i64,
    pub cards: i32,
}

impl WordStats {
    pub fn new(word: &str, reading: &str, lookups: i32, first: i64, last: i64, cards: i32) -> Self {
        WordStats {
            word: word.into(),
            reading: reading.into(),
            lookups,
            first,
            last,
            cards,
        }
    }
}

/// Lookups, the different words looked up and the cards added in a period
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PeriodStats {
    pub lookups: i32,
    pub words: i32,
    pub cards: i32,
}

impl PeriodStats {
    pub fn new(lookups: i32, words: i32, cards: i32) -> Self {
        PeriodStats { lookups, words, cards }
    }
}

/// A time zone: its offset from UTC in seconds at an instant. A fixed offset (Java's `ZoneOffset`),
/// or the platform's zone (Java's `ZoneId.systemDefault()`), whose offset can change with daylight
/// saving: the platform's function gives it for an instant (milliseconds since 1970).
#[derive(Clone)]
pub struct Zone(Offsets);

#[derive(Clone)]
enum Offsets {
    Fixed(i32),
    At(Arc<dyn Fn(i64) -> i32 + Send + Sync>),
}

impl Zone {
    pub const UTC: Zone = Zone::fixed(0);

    /// `seconds` east of UTC at every instant
    pub const fn fixed(seconds: i32) -> Zone {
        Zone(Offsets::Fixed(seconds))
    }

    /// The zone whose offset at an instant (milliseconds since 1970) `offset_at` gives, in seconds
    pub fn new(offset_at: impl Fn(i64) -> i32 + Send + Sync + 'static) -> Zone {
        Zone(Offsets::At(Arc::new(offset_at)))
    }

    /// The offset from UTC in seconds at `time` (milliseconds since 1970)
    pub fn offset_at(&self, time: i64) -> i32 {
        match &self.0 {
            Offsets::Fixed(seconds) => *seconds,
            Offsets::At(offset_at) => offset_at(time),
        }
    }
}

impl Default for Zone {
    fn default() -> Self {
        Zone::UTC
    }
}

impl std::fmt::Debug for Zone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Offsets::Fixed(seconds) => write!(f, "Zone({seconds})"),
            Offsets::At(_) => f.write_str("Zone(platform)"),
        }
    }
}

/// A day of the proleptic Gregorian calendar, as Java's `LocalDate`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl LocalDate {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        LocalDate { year, month, day }
    }

    /// Java's `LocalDate.parse` of yyyy-mm-dd; None if it isn't one
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '-');
        let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
        if y.len() != 4 || m.len() != 2 || d.len() != 2 {
            return None;
        }
        let date = LocalDate::new(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
        (LocalDate::of_epoch_day(date.epoch_day()) == date).then_some(date)
    }

    /// Days since 1970-01-01 (Howard Hinnant's days_from_civil)
    pub fn epoch_day(&self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    /// The day `days` after 1970-01-01 (civil_from_days)
    pub fn of_epoch_day(days: i64) -> Self {
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        LocalDate { year, month, day }
    }

    pub fn minus_days(&self, days: i64) -> Self {
        Self::of_epoch_day(self.epoch_day() - days)
    }

    /// The time this day starts in `zone`, in milliseconds since 1970 (Java's `atStartOfDay(zone).toInstant().toEpochMilli()`).
    /// The offset is the one at that time: midnight as UTC moved by the offset there, then by the
    /// offset at the time that gives, which settles it but for a midnight skipped by a change.
    pub fn start_of_day_millis(&self, zone: &Zone) -> i64 {
        let midnight = self.epoch_day() * 86_400_000;
        let guess = midnight - i64::from(zone.offset_at(midnight)) * 1000;
        midnight - i64::from(zone.offset_at(guess)) * 1000
    }

    /// `time` (milliseconds since 1970) as a date in `zone`
    pub fn of_millis(time: i64, zone: &Zone) -> Self {
        Self::of_epoch_day((time.div_euclid(1000) + i64::from(zone.offset_at(time))).div_euclid(86_400))
    }
}

impl std::fmt::Display for LocalDate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[derive(Debug, Clone)]
struct Event {
    time: i64,
    card: bool,
    word: String,
}

/// A line of the file
#[derive(Debug, Clone)]
struct Line {
    time: i64,
    card: bool,
    word: String,
    reading: String,
}

impl Line {
    fn key(&self) -> String {
        format!("{}\t{}\t{}", self.time, self.card, self.word)
    }

    fn text(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}",
            self.time,
            if self.card { 'C' } else { 'L' },
            self.word,
            self.reading
        )
    }
}

#[derive(Default)]
struct State {
    loaded: bool,
    events: Vec<Event>,
    words: IndexMap<String, WordStats>,
}

/// A listener of [LookupHistory::add_listener], to take it away again
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListenerId(u64);

/// The words looked up and the cards added, in a file of one line per event, so recording one
/// only appends a line: its time, L (looked up) or C (card added), the word in its dictionary
/// form and its reading, separated by tabs. Unreadable lines are skipped. Read the first time
/// it's asked; safe to use from any thread.
pub struct LookupHistory {
    file: PathBuf,
    state: Mutex<State>,
    listeners: Mutex<Vec<(ListenerId, std::sync::Arc<dyn Fn() + Send + Sync>)>>,
    next_listener: std::sync::atomic::AtomicU64,
}

static TABS_AND_BREAKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\t\r\n]").unwrap());

/// The time now, in milliseconds since 1970 (Kotlin's `System.currentTimeMillis()`)
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl LookupHistory {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        LookupHistory {
            file: file.into(),
            state: Mutex::new(State::default()),
            listeners: Mutex::new(Vec::new()),
            next_listener: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Called after each lookup or card recorded, on the thread that recorded it (Kotlin's `listeners +=`)
    pub fn add_listener(&self, listener: impl Fn() + Send + Sync + 'static) -> ListenerId {
        let id = ListenerId(self.next_listener.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        self.listeners.lock().unwrap().push((id, std::sync::Arc::new(listener)));
        id
    }

    /// Kotlin's `listeners -=`
    pub fn remove_listener(&self, id: ListenerId) {
        self.listeners.lock().unwrap().retain(|(i, _)| *i != id);
    }

    fn notify(&self) {
        let listeners: Vec<_> = self.listeners.lock().unwrap().iter().map(|(_, l)| l.clone()).collect();
        for listener in listeners {
            listener();
        }
    }

    /// Kotlin's default `time` is now ([now_millis])
    pub fn looked_up(&self, word: &str, reading: &str, time: i64) {
        self.record(word, reading, false, time)
    }

    /// Kotlin's default `time` is now ([now_millis])
    pub fn card_added(&self, word: &str, reading: &str, time: i64) {
        self.record(word, reading, true, time)
    }

    fn record(&self, word: &str, reading: &str, card: bool, time: i64) {
        let w = clean(word);
        if w.is_empty() {
            return;
        }
        let r = clean(reading);
        {
            let mut state = self.state.lock().unwrap();
            self.load(&mut state);
            add(
                &mut state,
                Event {
                    time,
                    card,
                    word: w.clone(),
                },
                &r,
            );
            let _ = append(&self.file, &format!("{time}\t{}\t{w}\t{r}\n", if card { 'C' } else { 'L' }));
        }
        self.notify();
    }

    /// `word`'s stats, None if it was never looked up or added
    pub fn stats(&self, word: &str) -> Option<WordStats> {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        state.words.get(word).cloned()
    }

    /// Every word, most looked up first, then the one looked up last
    pub fn words(&self) -> Vec<WordStats> {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        let mut words: Vec<WordStats> = state.words.values().cloned().collect();
        words.sort_by(|a, b| b.lookups.cmp(&a.lookups).then(b.last.cmp(&a.last)));
        words
    }

    /// The words looked up at least `min` times that no card was added for
    pub fn looked_up_at_least(&self, min: i32) -> IndexMap<String, WordStats> {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        state
            .words
            .iter()
            .filter(|(_, s)| s.lookups >= min && s.cards == 0)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Lookups, words and cards on the `days` days up to `today` (today itself included); all of
    /// them for None. Kotlin's defaults are today and the system's zone, which the platform gives.
    pub fn period(&self, days: Option<i32>, today: LocalDate, zone: &Zone) -> PeriodStats {
        let mut state = self.state.lock().unwrap();
        self.load(&mut state);
        let from = days.map_or(i64::MIN, |d| today.minus_days(i64::from(d) - 1).start_of_day_millis(zone));
        let mut lookups = 0;
        let mut cards = 0;
        let mut looked = std::collections::HashSet::new();
        for event in &state.events {
            if event.time < from {
                continue;
            }
            if event.card {
                cards += 1;
            } else {
                lookups += 1;
                looked.insert(event.word.as_str());
            }
        }
        PeriodStats::new(lookups, looked.len() as i32, cards)
    }

    /// Forgets every lookup and card
    pub fn clear(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.events.clear();
            state.words.clear();
            state.loaded = true;
            let _ = fs::remove_file(&self.file);
        }
        self.notify();
    }

    /// The file's text: every lookup and card
    pub fn text(&self) -> String {
        let _state = self.state.lock().unwrap();
        fs::read_to_string(&self.file).unwrap_or_default()
    }

    /// The lookups and cards of `text` (as [text](Self::text) gives them) added to these, those
    /// already here (the same time, kind and word) once; how many were new.
    pub fn merge(&self, text: &str) -> usize {
        let added = {
            let mut state = self.state.lock().unwrap();
            self.load(&mut state);
            let mut lines: IndexMap<String, Line> = IndexMap::new();
            if let Ok(here) = fs::read_to_string(&self.file) {
                for line in kotlin_lines(&here).filter_map(parse) {
                    lines.entry(line.key()).or_insert(line);
                }
            }
            let before = lines.len();
            for line in kotlin_lines(text).filter_map(parse) {
                lines.entry(line.key()).or_insert(line);
            }
            let added = lines.len() - before;
            if added > 0 {
                let mut sorted: Vec<Line> = lines.into_values().collect();
                sorted.sort_by_key(|l| l.time);
                let _ = write_replacing(&self.file, &sorted.iter().map(|l| format!("{}\n", l.text())).collect::<String>());
                state.events.clear();
                state.words.clear();
                for line in sorted {
                    add(
                        &mut state,
                        Event {
                            time: line.time,
                            card: line.card,
                            word: line.word,
                        },
                        &line.reading,
                    );
                }
            }
            added
        };
        if added > 0 {
            self.notify();
        }
        added
    }

    fn load(&self, state: &mut State) {
        if state.loaded {
            return;
        }
        state.loaded = true;
        let Ok(text) = fs::read_to_string(&self.file) else { return };
        for line in kotlin_lines(&text).filter_map(parse) {
            add(
                state,
                Event {
                    time: line.time,
                    card: line.card,
                    word: line.word,
                },
                &line.reading,
            );
        }
    }
}

fn add(state: &mut State, event: Event, reading: &str) {
    let reading_or = |old: &WordStats| {
        if reading.is_empty() {
            old.reading.clone()
        } else {
            reading.to_string()
        }
    };
    let new = match state.words.get(&event.word) {
        None => WordStats::new(
            &event.word,
            reading,
            i32::from(!event.card),
            event.time,
            event.time,
            i32::from(event.card),
        ),
        Some(old) if event.card => WordStats {
            reading: reading_or(old),
            cards: old.cards + 1,
            ..old.clone()
        },
        // The first lookup of a word only carded so far
        Some(old) if old.lookups == 0 => WordStats {
            reading: reading_or(old),
            lookups: 1,
            first: event.time,
            last: event.time,
            ..old.clone()
        },
        Some(old) => WordStats {
            reading: reading_or(old),
            lookups: old.lookups + 1,
            first: old.first.min(event.time),
            last: old.last.max(event.time),
            ..old.clone()
        },
    };
    state.words.insert(event.word.clone(), new);
    state.events.push(event);
}

fn clean(text: &str) -> String {
    TABS_AND_BREAKS.replace_all(text, " ").trim().to_string()
}

/// Kotlin's `lineSequence()`/`forEachLine`: lines split at \r\n, \n and \r, without a last empty one
fn kotlin_lines(text: &str) -> impl Iterator<Item = &str> {
    crate::translation::screen_translation::kotlin_lines(text)
}

fn append(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?
        .write_all(text.as_bytes())
}

/// `text` written next to `file` first, then put in its place, so a crash midway loses nothing
pub(crate) fn write_replacing(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut temp = file.as_os_str().to_owned();
    temp.push(".new");
    let temp = PathBuf::from(temp);
    fs::write(&temp, text)?;
    if fs::rename(&temp, file).is_err() {
        let _ = fs::remove_file(file);
        fs::rename(&temp, file)?;
    }
    Ok(())
}

/// A line of the file; None if it can't be read
fn parse(line: &str) -> Option<Line> {
    let parts: Vec<&str> = line.split('\t').collect();
    let time = parts.first()?.parse::<i64>().ok()?;
    let card = match parts.get(1).copied() {
        Some("L") => false,
        Some("C") => true,
        _ => return None,
    };
    let word = parts.get(2).filter(|w| !w.is_empty())?;
    Some(Line {
        time,
        card,
        word: word.to_string(),
        reading: parts.get(3).copied().unwrap_or("").to_string(),
    })
}

/// The lookups, different words looked up and cards in `text`, as [LookupHistory::text] gives it
pub fn summary(text: &str) -> PeriodStats {
    let lines: Vec<Line> = kotlin_lines(text).filter_map(parse).collect();
    let words: IndexSet<&str> = lines.iter().filter(|l| !l.card).map(|l| l.word.as_str()).collect();
    PeriodStats::new(
        lines.iter().filter(|l| !l.card).count() as i32,
        words.len() as i32,
        lines.iter().filter(|l| l.card).count() as i32,
    )
}

/// `time` as a local date (Kotlin's default zone is the system's, which the platform gives)
pub fn date(time: i64, zone: &Zone) -> LocalDate {
    LocalDate::of_millis(time, zone)
}

#[cfg(test)]
#[path = "lookup_history_tests.rs"]
pub(crate) mod tests;
