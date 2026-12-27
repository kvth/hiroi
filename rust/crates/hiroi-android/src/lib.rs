//! hiroi-android: Hiroi's Rust core for the Android app, called over JNI. The Kotlin side is
//! app/src/main/java/io/github/kvth/hiroi/HiroiNative.kt (the native methods and the bridges Rust
//! calls back through) and the classes using it (ocr/RustOcr.kt, DictionaryLookup.kt,
//! dictionary/RustDictionaries.kt, stats/RustHistory.kt, anki/FieldPreview.kt, RustScreen.kt).
//!
//! No panic crosses into the JVM: every entry point runs its body in [jni::EnvUnowned::with_env],
//! which runs it in `std::panic::catch_unwind`, and resolves the outcome with [Thrown], which
//! throws a Java `RuntimeException` for an error or a panic (its message the error's or the
//! panic's) and returns null or 0. The release profile unwinds (rust/Cargo.toml), so a panic is
//! caught rather than aborting the app.
//!
//! The JNI entry points are `#[unsafe(no_mangle)]` (the JVM finds them by name), which the
//! workspace's `unsafe_code = "deny"` counts as unsafe: allowed on each of them, and on
//! [release_memory]'s call into mimalloc, nowhere else.
//!
//! Lookups, the results page and cards (session.rs) run on a tokio runtime this library owns
//! ([runtime]); Kotlin is called from its threads through [bridge::Bridge]s.

/// mimalloc for the Rust's allocations instead of the system's (scudo on Android): imports and
/// lookups take 0.7–0.8 of the time with it (rust/MEASUREMENTS.md, "mimalloc and ONNX Runtime's
/// memory on Android"); the C++ libraries and ONNX Runtime keep the system's
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Gives the memory mimalloc keeps free on this thread back to the system, after a job that
/// allocated a lot (a dictionary's import, OCR): mimalloc would keep it for the thread otherwise
pub(crate) fn release_memory() {
    // SAFETY: mi_collect only gives back memory mimalloc holds unused
    #[allow(unsafe_code)]
    unsafe {
        libmimalloc_sys::mi_collect(true)
    }
}

mod adapters;
mod app;
mod bridge;
mod cards;
mod dictionaries;
mod marks;
mod ocr;
mod outcome;
mod preview;
mod screen;
mod session;
mod setup;
mod stores;
#[cfg(test)]
mod test_support;
mod translation;

use std::sync::LazyLock;

use hiroi_core::stats::lookup_history::Zone;
use tokio::runtime::Runtime;

/// What an entry point fails with: JNI's own errors, or ours as a message
#[derive(Debug)]
pub(crate) enum Error {
    Jni(jni::errors::Error),
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Jni(e) => std::fmt::Display::fmt(e, f),
            Error::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Jni(e) => std::error::Error::source(e),
            Error::Failed(_) => None,
        }
    }
}

impl From<jni::errors::Error> for Error {
    fn from(e: jni::errors::Error) -> Self {
        Error::Jni(e)
    }
}

/// The error policy of every entry point (see the crate's docs)
pub(crate) type Thrown = jni::errors::ThrowRuntimeExAndDefault;

/// The runtime the sessions' workers run on: two threads for their tasks, the lookups and pages
/// themselves on its blocking threads (as core's LookupSession puts them)
pub(crate) fn runtime() -> &'static Runtime {
    static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(16)
            .thread_name("hiroi-rust")
            .enable_time()
            .build()
            .expect("tokio runtime")
    });
    &RUNTIME
}

/// A line in the app's log (Android's, through the app's bridge)
pub(crate) fn log(message: &str) {
    if let Some(app) = app::bridge() {
        let _ = app.call("log", message);
    }
}

/// The phone's time zone, for cards' {local-time}, the lookups tag and the Lookups page's days:
/// its offset from UTC at an instant, asked of the app (daylight saving included); UTC without it
pub(crate) fn zone() -> Zone {
    Zone::new(|time| {
        app::bridge()
            .and_then(|app| bridge::ask(&**app, "zoneOffset", &time.to_string()))
            .and_then(|it| it.parse().ok())
            .unwrap_or(0)
    })
}
