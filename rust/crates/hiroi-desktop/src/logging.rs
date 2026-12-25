//! Log lines on stderr, `hiroi: ` before each, as the Kotlin app's `log()`; core logs through `log`
//! too. `HIROI_LOG=debug` (or `trace`, `warn`, …) sets how much; `info` by default.

use log::{Level, LevelFilter, Log, Metadata, Record};

struct Stderr;

impl Log for Stderr {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        match record.level() {
            Level::Error | Level::Warn => eprintln!("hiroi: {}: {}", record.level(), record.args()),
            _ => eprintln!("hiroi: {}", record.args()),
        }
    }

    fn flush(&self) {}
}

pub fn init() {
    let level = std::env::var("HIROI_LOG")
        .ok()
        .and_then(|it| it.parse().ok())
        .unwrap_or(LevelFilter::Info);
    // Only fails if a logger was set already, which then stays
    if log::set_logger(&Stderr).is_ok() {
        log::set_max_level(level);
    }
}
