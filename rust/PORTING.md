# Porting Hiroi to Rust

Hiroi's Kotlin `core` (dictionaries, lookups, Japanese, the results' HTML, Anki cards, marks, OCR)
is ported to the `hiroi-core` crate (a facade over five crates, see "Layout"); the Linux desktop
app becomes `hiroi-desktop` (GTK4 + WebKitGTK 6.0, tokio); the Android app keeps its Kotlin UI and
calls `hiroi-core` over JNI (`hiroi-android`). Goals: speed, small binaries, few dependencies,
and a build that still works in years (pinned toolchain, `Cargo.lock`, vendored sources).

The Kotlin code was the reference while it was ported: a port did what the Kotlin did, including
its quirks, and its tests are the Kotlin tests ported. The port is complete: the Kotlin `core` and
`desktop` modules were removed (Android stage 3 phase F, PROGRESS.md), and only the Android app is
Kotlin. Main's Kotlin keeps getting features; read those commits there and port them.

## Layout

- The core is six crates. `hiroi-core` is a facade: it has no code, re-exports the five crates
  under it at the module paths the core always had (`hiroi_core::dictionary::translator`,
  `hiroi_core::ocr::paddle_ocr`, …), and its features (`net`, `tract`, `ort`) turn on theirs. The
  apps depend on it alone. The five, in layers, so cargo builds side by side what doesn't depend on
  each other and a change rebuilds only the crates over it:

  | crate | what's in it | over |
  |---|---|---|
  | `hiroi-base` | text (`text_index`, `org_json`, `ruby`, `page_markup`, `paragraphs`, `screen_*`, `text_*`, `reading_order`, …), `japanese` (all but handwriting), `settings`, `share`, `stats`, `translation`, `saved`, `changelog`, `dictionary::{zip_archive, zip_stream, hiroi_collection}`, `marks::word_matcher`; the data (`data/`) | |
  | `hiroi-ocr` | `ocr`, `ocr_blocks`, `ocr_check`, `japanese::handwriting` (features `tract`, `ort`) | base |
  | `hiroi-dictionary` | the rest of `dictionary`, `anki::{furigana, pronunciations}`, `result_brief`, `kanji_cards` | base |
  | `hiroi-anki` | the rest of `anki` and `marks`, `audio`, `conjugation_table`, `kanji_drawings`, `screen_words` | base, dictionary |
  | `hiroi-session` | `results_html`, `lookup_session`, `kanji_page` | base, dictionary, anki |

  Each crate keeps the core's paths inside it too: its `lib.rs` brings the lower crates' modules it
  uses in under their names (`use hiroi_base::{japanese, org_json, …};`), so `crate::japanese::…`
  reads the same in every crate. A package split between crates is whole in the crate over both:
  hiroi-dictionary's `dictionary/mod.rs` re-exports hiroi-base's zips, hiroi-anki's `anki/mod.rs`
  hiroi-dictionary's furigana and pitch accents and its `marks/mod.rs` the word matcher,
  hiroi-ocr's `japanese` is hiroi-base's (`pub use hiroi_base::japanese::*`) plus handwriting.
  A module goes in the lowest crate that has everything it uses; a lower crate never uses a higher
  one (`ocr` and `dictionary` don't use each other, so they build at the same time). What a
  higher crate uses of a lower one is `pub` (`#[doc(hidden)] pub` where it's only plumbing, as
  `hiroi_base::java_hash`), not `pub(crate)`. An inherent `impl` goes in its type's crate
  (`LookupResult::by_furigana`, Ruby.kt's, is hiroi-dictionary's `by_furigana.rs`); a test that
  needs a higher crate lives there (headword_mark's tests are hiroi-anki's
  `headword_mark_tests.rs`). Test helpers several crates share are in `test_support` (hiroi-base's
  `TempDir`, hiroi-anki's `FnHttp`), compiled for the crate's own tests and, through the feature
  `test-support` its dependents' dev-dependencies turn on, for theirs.
- Within a crate, `src/` mirrors the Kotlin core's `core/src/main/kotlin/io/github/kvth/hiroi/`
  (on main, and in this branch's history): one module per Kotlin file, the file name in snake_case (`dictionary/DictionaryFile.kt` →
  `hiroi-dictionary/src/dictionary/dictionary_file.rs`, `japanese/Japanese.kt` →
  `hiroi-base/src/japanese/japanese.rs`), declared in its crate's `lib.rs`/`mod.rs`; a new module is
  also re-exported by hiroi-core's `lib.rs` if it's a new top-level one.
- A type goes in the module of the Kotlin file that declares it. If you need a type from a file
  that isn't ported yet, port that type (only the type and what it needs) into its own module and
  say so in `PROGRESS.md`.
- Tests: each Kotlin test file `core/src/test/kotlin/.../FooTest.kt` (on main) became
  `foo_tests.rs` next to `foo.rs`, included at the end of `foo.rs` with
  `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`. Port every test, with the same names in
  snake_case and the same assertions. Test resources are read from where they are
  (`testdata`), through `env!("CARGO_MANIFEST_DIR")` (`/../../../testdata`: every crate is at the
  same depth).
- Resources (main's `core/src/main/resources/...`) are in `rust/crates/hiroi-base/data/`, embedded
  with `include_str!`/`include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/..."))`. Parse them
  once, lazily (`std::sync::LazyLock`). A change to one on main is copied there.

## Translating Kotlin

- Names: Kotlin's conventions → Rust's (`lookUpMeaning` → `look_up_meaning`, `TermEntry` stays).
  A Kotlin `object Foo` becomes free functions (and `const`/`static`s) in module `foo`.
  Keep doc comments, translated to `///`, and the comments that explain why.
- `data class` → `#[derive(Debug, Clone, PartialEq)]` struct with `pub` fields (add `Eq`, `Hash`,
  `Default` where they fit); default arguments → a `new` with the required fields plus
  `Default`/builder-style methods, or `..Default::default()`.
- `sealed class`/`sealed interface` → `enum`. Nullable → `Option`. Exceptions → `Result<T, Error>`
  with an error enum per module where callers handle them (`Display`, `std::error::Error` and the
  `From` conversions written by hand: no thiserror, so core has no proc-macros); `require`/`check` that guard
  programming errors may `panic!`/`assert!` as Kotlin throws.
- Interfaces the platform implements (`KeyValueStore`, `DictionaryStore`, `LookupHost`,
  `AnkiBackend`, `Http`, `OcrModel`, `LocalAudioStore`, `Screenshot`, `NoteRenderer`) → traits.
  Those that wait on the network or another process (`Http`, `AnkiBackend`, `LocalAudioStore`'s
  downloads) get `async fn` (stable async fn in traits; no `async-trait`); everything else is
  plain synchronous code. CPU work never `await`s.
- Lambdas passed in → `impl Fn`/`&dyn Fn`/`Box<dyn Fn + Send + Sync>`; `lazy` → `OnceLock`/`LazyLock`.
- Parallel CPU work inside one call (an import's parser threads) → `std::thread::scope`;
  shared state → `Arc`/`Mutex`/`RwLock`. No rayon.
- Background workers (`Executors.newSingleThreadExecutor()` in LookupSession and the like) →
  tokio: a worker is a task draining a `tokio::sync::mpsc` queue in order (so jobs still run one
  after another, as on Kotlin's single thread), CPU-heavy steps inside it in
  `tokio::task::spawn_blocking`. Core never builds a runtime: it takes a `tokio::runtime::Handle`
  where it spawns (the desktop app and the Android JNI layer each own the runtime). Results go back
  through the host's callbacks (`LookupHost::on_main` and the like) exactly as in Kotlin. core may
  use tokio's `rt`, `sync`, `time` and `macros` features only.

### Text: the part to be careful with

- Kotlin strings are UTF-16 and index by `Char` (a UTF-16 unit); Rust's are UTF-8 and index by byte.
  **Never slice a `&str` with an index computed from Kotlin's logic.** Where the Kotlin indexes
  into text (`s[i]`, `substring`, `indexOf`, `length`, offsets stored in data), work on
  `Vec<char>`/`&[char]` or with `char_indices`, and use **char (code point) indices** in every
  API that exposes a position. The JNI and WebView layers convert to UTF-16 where needed.
  For text outside the BMP (𠮟, emoji) a Kotlin `length` counts 2 and a Rust char count 1: that's
  fine, char indices are the convention; Kotlin tests with only BMP text give the same numbers.
- **Files and data that leave the process keep Kotlin's UTF-16 indices**: saved screens
  (blocks.json/ScreenJson offsets and selections), the example corpus, settings backups, JSON
  sent to the results page or the Android app. Convert UTF-16 ↔ char indices when reading and
  writing them (a shared helper in `crate::text_index`), so files written by either side read the
  same on the other, also for text outside the BMP.
- Kotlin's `Char` ranges (`c in 'ぁ'..'ゖ'`) → `matches!(c, 'ぁ'..='ゖ')`.
- `lowercase()`/`uppercase()` → `to_lowercase()`/`to_uppercase()`; `trim()` in Kotlin trims
  `isWhitespace` chars, which is close to Rust's `trim()` (both Unicode whitespace).
- `java.text.Normalizer` → `unicode-normalization` (`.nfc()`, `.nfkc()`, …).
- `Regex` → `regex::Regex` (in a `LazyLock`). The `regex` crate has no lookaround or
  backreferences: rewrite those few by hand. `find`/`findAll` byte offsets are UTF-8 offsets.
- Formatting numbers: Kotlin's `Double.toString()` (`1.0`, `1.0E10`) and `"%.1f".format`
  (HALF_UP) differ from Rust's `{}`/`{:.1}`. Where numbers end up in HTML, JSON or text a test
  checks, write a helper that gives Kotlin's text.
- Ordering: Kotlin's `mutableMapOf`/`mutableSetOf`/`toSet()`/`groupBy`/`associate` keep insertion
  order → `IndexMap`/`IndexSet`. Only an explicit `HashMap()`/`HashSet()` is unordered.
  `sortedBy`/`sortedWith` are stable → `sort_by`/`sort_by_key` (stable), never `sort_unstable*`.
- `org.json` → `serde_json::Value` (with `preserve_order`, so keys stay in insertion order, as
  Android's org.json keeps them). A fixed shape is read from the `Value` into a struct by hand
  (no serde derive in core; `japanese::language_transformer`'s descriptor is an example).
  Mind `opt*` defaults (`optString` gives `""`, `optInt` gives `0`, and they coerce types:
  `optInt` reads `"3"` and `3.7`); write small helpers rather than repeat that logic.

## Dependencies

Only these, already in the workspace or approved for when they're needed — ask before adding any
other crate:

- core: `serde` (no `derive`), `serde_json` (`preserve_order`), `indexmap`, `regex`,
  `unicode-normalization`, `memmap2` (the only `unsafe`, allowed locally with
  `#[allow(unsafe_code)]`), `flate2` (`zlib-rs` backend: deflate with preset dictionaries),
  `image-webp`, `png` (saved screens, pictures), `sha1`/`sha2`/`md-5` if
  hashes are needed, `tract-onnx` for OCR (default; `ort` as an optional cargo feature `ort` — see spikes/ocr-bench/RESULTS.md: same text on every test line, tract ~1.5–2x slower per line, so lines are read in parallel sharing one symbolic-width recognizer plan, and detector plans are cached per input size).
- network and async (core's AnkiConnect/translation/audio behind the `net` feature, the apps):
  `tokio` (selected features, never `full`), `reqwest` (`rustls` with `ring`, no default features).
- logging: `log` in core; the apps pick the output.
- the Android JNI layer (hiroi-android): `jni` 0.22 (every entry point inside `EnvUnowned::with_env`, which catches panics).
- on-device translation (hiroi-translation, the desktop's features `offline-translation` and
  `lfm2`): no crate at run time (the C shims of app/src/main/cpp/hiroi_translation.h declared by
  hand, no bindgen); build dependencies `cmake` (slimt and llama.cpp built by their CMake) and
  `sha2` (the sources' archives checked, also the desktop's downloaded models). The C++ sources are
  the Android build's pins (GitHub archives at fixed commits, SHA-256 checked), downloaded once
  into `~/.cache/hiroi/native-sources` (`$HIROI_NATIVE_SOURCES`).

`Bzip2InputStream.kt` is ported, not replaced by a crate; zips are read and written by core's own
`dictionary::zip_archive` (and read as they come by `dictionary::zip_stream`), not the zip crate.
No proc-macro crate in core's own dependencies (no thiserror, no serde derive): core without tract
(`--no-default-features --features ort`, as Android builds it) compiles no syn; hiroi-android still
does, for jni's own macros.

## Running

```
cd rust
cargo build                                 # the core's six crates (the workspace's default members)
cargo test                                  # all of the core's tests
cargo test -p hiroi-base japanese::         # a module's tests, in the crate that has it
cargo clippy --all-targets
cargo build -p hiroi-core --no-default-features --features ort  # the core as Android builds it
```

hiroi-android is built for the APK by app/build.gradle.kts's `cargoBuild` (in the build container,
`./podman-build-apk.sh`); on the host `cargo test -p hiroi-android` runs its tests.

`cargo` is in `~/.cargo/bin`. Other agents build the same workspace at the same time: if cargo
waits on "Blocking waiting for file lock", that's them; just wait. Don't run `cargo clean` or
`cargo update`. The Kotlin reference tests are main's (`./gradlew :core:test` in a checkout of
main, never in the main checkout other sessions use).

## Keeping the shared crates building

Other agents build the same crates all the time, so they must compile at every moment:
- Create a test file (even empty) *before* adding its `#[cfg(test)] #[path = …] mod tests;` line.
- Write a module in one go or behind compiling stubs; never leave a half-written file while you
  read the next Kotlin file. If you need long, work in a scratch copy and move it in when it compiles.
- Malformed input (a corrupt dictionary, bad JSON from a server or a backup) returns an error;
  don't index past a slice's end on data read from a file (use `get`), so it can't panic.

## Done means

A Kotlin file is ported when its module compiles without warnings, `cargo clippy` is clean for
it, all of its Kotlin tests are ported and pass, and `PROGRESS.md` says so. Nothing is left as
`todo!()`/`unimplemented!()` unless `PROGRESS.md` lists it with the reason (e.g. it needs a module
another port owns).
