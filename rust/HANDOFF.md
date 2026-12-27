# Handoff: continuing Hiroi's Rust port

This file is for a Claude session picking up the Rust port of Hiroi. Read it first, then
`rust/PORTING.md` (conventions) and `rust/PROGRESS.md` (status per file, API notes, cleanup list).

## Where things are

- Worktree `~/repos/hiroi-rust-port`, branch `rust-port` (local only, never pushed). The main
  checkout `~/repos/hiroi` belongs to other sessions: never edit, build or commit there.
- The branch's Kotlin was main at 5cc7d8b (6.4.0) plus the port's changes (commit 6434ac5), plus
  main's 51bcc84..b985c20 (6.4.1–6.5.0) brought in with `git cherry-pick -n` and ported into
  Rust. Since stage 3 phase F the Kotlin `core` and `desktop` modules are gone: the only Kotlin
  left is the Android app (`app`), on the Rust core. Later main commits: see "What's left".
- Rust code lives in `rust/` (a Cargo workspace):
  - `crates/hiroi-core`: all of the Kotlin `core` module (now removed), every file ported with
    its tests (813 now, clippy clean); its data in `crates/hiroi-base/data`, the files its tests
    read in the repository's `testdata`. It's a facade over five crates, so they build in
    parallel and a change rebuilds only what's over it (PORTING.md, "Layout"): `hiroi-base`
    (text, Japanese, the screen's text, settings, translation, history, zips), `hiroi-ocr` and
    `hiroi-dictionary` over it, `hiroi-anki` (cards, marks, audio) over the dictionaries,
    `hiroi-session` (results page, lookup session, kanji page) at the top; hiroi-core re-exports
    them at the old module paths, so the apps see one crate. It was verified against the Kotlin with golden
    comparisons before the Kotlin went: lookups 299/299 identical on real Jitendex, results pages
    1270 parts identical (only JVM org.json key order differs), dictionary files read/written both
    ways, OCR lines identical on 20 pictures. `examples/import_dictionaries.rs` imports
    dictionaries on the computer for the emulator.
  - `crates/hiroi-desktop`: the Linux app (GTK4 + WebKitGTK 6.0 via gtk4-rs 0.10/webkit6 0.5,
    tokio, every screen HTML; the main window in Preact+htm vendored as one file). Overlay with
    OCR, lookups, Join, translation, zoom, share, profiles for apps, Anki via AnkiConnect, marks,
    tray (ksni), audio (symphonia+cpal), all main window pages. Feature-complete with the
    Kotlin desktop of 6.5.0, which it replaced (removed in stage 3 phase F). See its README.
  - `crates/hiroi-translation`: offline translation for the desktop through C shims
    (`app/src/main/cpp/hiroi_translation.h`, `slimt_c.cpp`, `llm_c.cpp`) over slimt and llama.cpp.
  - `crates/hiroi-android`: the JNI library for the Android app. Stage 1: OCR runs through
    Rust (`HiroiNative.kt`, `ocr/RustOcr.kt`, `PaddleScreenOcr.kt`); onnxruntime-android was
    removed from the app, then came back as the library the Rust runs the models with (only its
    libonnxruntime.so, `onnxRuntimeLibs` in `app/build.gradle.kts`; tract with `--tract`).
    Stage 2: lookups, the results page, cards and the dictionaries' import and list run through
    Rust (`DictionaryLookup.kt`, `RustCore.kt`, `LookupOutcome.kt`, `dictionary/RustDictionaries.kt`, `anki/AnkiBridge.kt`); Kotlin answers the Rust through
    `HiroiNative.Bridge`s (PROGRESS.md's stage 2 row has the layering). Stage 3 phase A: the
    dictionaries' list, history and comments only in Rust (`stats/RustHistory.kt`,
    `anki/FieldPreview.kt` too). Phase B: the screen's text and saved screens (`RustScreen.kt`).
    Phases C–E: marks, translation and the rest (`marks.rs`, `translation.rs`, `setup.rs`).
    Phase F: the app no longer depends on a Kotlin core; the small classes it kept (settings,
    data, interfaces, per-draw geometry) are the app's own Kotlin.
  - `spikes/ocr-bench`: the tract vs ONNX Runtime benchmark (RESULTS.md).
  - The golden comparisons' Kotlin tools (GoldenLookups, GoldenResults, CompareDictionaryFiles,
    ImportDictionaries under core/src/tools) and their query lists (`rust/golden`) were removed
    with the Kotlin core; what they found is in PROGRESS.md. The Rust side's env-gated tests stay
    and still compare against outputs those tools wrote, from a checkout before phase F.
- Packaging: `scripts/package-linux.sh`, `install-linux.sh`, `smoke-test-linux.sh`,
  `linux-app-image.sh` now build the Rust app (deb, rpm, AppImage bundling WebKitGTK).
  Check PROGRESS.md's Apps rows for what was verified.
- Measurements: `rust/MEASUREMENTS.md` (Android stage 1, APK sizes per stage, the port against
  main's Kotlin build) and the OCR/timing notes in PROGRESS.md.

## Decisions the user made (don't revisit)

- Goals: speed, smaller binaries, easy Linux deployment, few dependencies, builds that still
  work in years (pinned toolchain `rust/rust-toolchain.toml`, Cargo.lock, pinned sources).
- Linux only for the desktop. GTK4 + WebKitGTK 6.0, HTML UI, Preact+htm without npm or a build
  step. tokio for async. Offline translation on the desktop too. Packages: deb, rpm and an
  AppImage that bundles WebKitGTK.
- Android keeps its Kotlin UI and calls the Rust core over JNI.
- The Kotlin app keeps getting features meanwhile; the port follows main.
- OCR engine: the user's bar for tract was at most 1.1x ONNX Runtime. Measured against main's
  Kotlin build, tract took 1.76x on whole pages and 1.21x on an area (x86 emulator, which lacks
  AVX2/FMA), so the user decided: **the Android app runs ONNX Runtime** (done: core's `ort`
  feature, `OrtModel` over onnxruntime-android 1.32.0's libonnxruntime.so, loaded at run time;
  MEASUREMENTS.md, "OCR back on ONNX Runtime"); the Linux app stayed on tract at first, and later
  the user had it run ONNX Runtime too (Microsoft's Linux library in the packages; MEASUREMENTS.md,
  "Desktop: ONNX Runtime, mimalloc, LFM2 for x86-64-v3, the dist profile"). tract stays a
  build option on Android (`./podman-build-apk.sh --tract`, `-Phiroi.ocr=tract`, hiroi-android's
  `tract` feature), so the two can still be compared on the user's phone (arm64) once they give
  USB debugging access.

## What's left, in order

1. Done: the desktop translation and packaging checked (PROGRESS.md's Apps rows; the smoke test
   passes with the AppImage and with the deb/rpm installed on Debian 12, Ubuntu 26.04, Fedora 45).
2. Done: Android stage 2 (PROGRESS.md's row): lookups, LookupSession, the results page and
   its messages, the word in short, cards (AnkiConnect or AnkiDroid through Kotlin, templates in
   the hidden WebView) and dictionary import/update/list through Rust, verified on the emulator.
   Not tried there: the kanji page, AnkiDroid as backend, translation, audio, local audio.
3. Android stage 3: move the rest of the app off the Kotlin `core` module, so it can be deleted.
   Phase A done (PROGRESS.md's "Android stage 3"): the app has one DictionaryDb, LookupHistory and
   WordComments, the Rust core's; the dictionary page, collections, profiles, settings files,
   stats, marks' looked-up words, the search page's scope and FieldPreview reach them over JNI
   (`dictionaries.rs`, `stores.rs`, `preview.rs`; Kotlin `RustDictionaries`, `RustHistory`), and
   the reload hooks are gone. Collections' import was broken in Rust (data descriptors) and is
   fixed (`dictionary/zip_stream.rs`). Phase B done: the screen's text (accessibility tree,
   assistant, OCR's lines, saved screens' files, reading order, words, edits, inpainting) goes
   through Rust (`screen.rs`; Kotlin `RustScreen.kt`), the screen's data classes stay core's until
   phase F. Phase C done: marks (sync, matcher, rules) and the kanji page through Rust
   (`marks.rs`). Phase D done: translation's logic (online services, Firefox's models' list,
   LFM2's steps and prompt) through Rust (`translation.rs`). Phase E done: the Anki page's markers,
   stylesheets and duplicates, What's new, the search page's plan, update checks, handwriting and
   Tatoeba's file through Rust (`setup.rs`; Kotlin `RustSetup.kt`). Phase F done: the app is off
   `:core`, the Kotlin it kept moved into it; the Kotlin core, the Kotlin desktop and the golden
   tools were deleted. Stage 3 is complete.
4. Port main's commits after 041c6c0 into Rust (core, desktop, and the Android app's use of
   them): `git log 041c6c0..main` (041c6c0 is b985c20 re-dated on main, the same tree). Bring them onto the branch with `git cherry-pick -n <commits>`
   (no commits without the user's word), then port each with its tests. Since phase F the branch
   has no `core/` or `desktop/`: their changes on main conflict as deleted files; read them there
   (`git show <commit> -- core desktop`), port them into the Rust crates, and drop them from the
   cherry-pick (`git rm` the files it brings back). Changes to `app/` may touch classes that were
   core's and are the app's now (same packages and names, trimmed to what the app uses).
5. Done: measured on the emulator against main's Kotlin build (6.5.0, both with LFM2), and the
   desktop against the JavaFX packages: `rust/MEASUREMENTS.md`, "The Rust port against main's
   Kotlin build". Release APK −15.3 MB (0.96×), Jitendex import 0.55×, lookups 0.27–0.43× (whole
   page painted 0.80×), first lookup 0.26×, OCR pages 1.76× and areas 1.21× of ONNX Runtime (back on ONNX Runtime: 0.81×
   and 0.88× of the Kotlin's, MEASUREMENTS.md's last section), PSS
   in the overlay 0.81×; deb/rpm 0.28×. The benchmark tests (`LookupBenchmarkTest`,
   `ImportBenchmarkTest`, beside `OcrBenchmarkTest`) are in `app/src/androidTest`.
6. Done: the cleanup list at the end of PROGRESS.md, but for what needs an APK build, the
   emulator, a phone or a real desktop session (listed there under "Left, and why").
7. Done for Android: OCR runs on ONNX Runtime again (see above). Left, with the user's phone:
   compare tract (`--tract` build) with ONNX Runtime there, OcrBenchmarkTest on both APKs.
   `rust/SPEED.md` has the speed tests' results so far, how to run them on a phone, and a table
   for the phone's numbers.

## How to work here (the user's rules)

- Run at most one subagent at a time: parallel subagents hit the usage limit together and all
  stop mid-task. If a limit stops one, resume it with SendMessage after the reset.
- Commit only when the user says so; then without a Co-Authored-By line. Never push. Never
  commit or push on main.
- No dates or timestamps in docs, comments or README.
- Disk is ~97% full. After each `./podman-build-apk.sh` remove exactly your build's last two
  `--> <id>` images (keep the build log); never prune everything. Use `--quick`/`--no-lfm2`
  while iterating. Keep Rust target dirs small (debug info is line tables only).
- Gradle cache lock timeouts mean another session's build: wait until
  `pgrep -f '^podman build --ulimit'` finds nothing.
- The emulator is shared: `podman ps` first, never touch `hiroi-emulator`; use a copy of
  `scripts/emulator.sh` with CONTAINER=`hiroi-emulator-rust` and REPO_ROOT set to the worktree
  (`build/emulator-rust.sh`, outside git; make it again with sed if it's gone).
  Never build while your emulator runs. The user's memory notes on driving the emulator are in
  `~/.claude/projects/-home-kevth-repos-hiroi/memory/`.
- The host lacks GTK4/WebKit dev files: build and test the desktop only through
  `rust/containers/desktop.sh` and `rust/containers/desktop-self-test.sh` (Debian 12 image
  `hiroi-desktop-build`, built from `rust/containers/Containerfile.desktop`). Don't open
  windows on the user's desktop.
- Core tests on the host: `cd rust && ~/.cargo/bin/cargo test` (the core's six crates, the
  workspace's default members) and `~/.cargo/bin/cargo test -p hiroi-android`
  (hiroi-android's OCR test needs `ORT_DYLIB_PATH`: the onnxruntime 1.32.0 jar's
  `ai/onnxruntime/native/linux-x64/libonnxruntime.so`, from Gradle's cache; skipped without;
  `--no-default-features --features tract` for the tract build).
  The Kotlin reference tests went with the Kotlin core (in git history before phase F).
- The Jitendex zip in the main checkout's root is for benchmarks: read it from there, never
  copy it into the worktree or git.
