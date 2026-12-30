# hiroi-desktop

Hiroi for Linux in Rust: GTK 4 windows whose screens are HTML pages in WebKitGTK 6.0, with tokio
for I/O and `hiroi-core` for everything that isn't GTK. It replaces the Kotlin/JavaFX app in
`desktop/` (the reference for what it does), keeping its files: settings as a JSON file per
settings group in `~/.config/hiroi` (named as the phone's, so a backup fits), dictionaries,
lookups, comments and marks in `~/.local/share/hiroi`, the socket in `$XDG_RUNTIME_DIR`.

Ported so far (part 1): the command line and one Hiroi at a time; screenshots (KWin, the portal,
Spectacle, grim, GNOME Screenshot, X11 tools) on the screen KWin has in front; OCR (core's
PaddleOCR on ONNX Runtime) loaded in the background; the overlay with the blocks read, a click looking
the word up through core's `LookupSession` with the real results page beside the block, a drag
reading an area again, ← → stepping, 文A translating the block online, Esc/right click closing,
furigana, brackets and marks over the screen (あ [ ] ●, F B M); cards to Anki through AnkiConnect
with Yomitan's templates in a hidden web view; the marks' sync; word audio and the fallback
sounds; the tray icon. Part 2: the main window's pages (Search, Kanji, Dictionaries, Anki, Marks,
Screen, Settings; see "The window" below), settings backups to and from the phone, Tatoeba's
sentences downloaded and made here, dictionary updates. Part 3 (the Kotlin app up to 6.5.0): the
overlay's Join (J), Translate the whole screen (the toolbar's 文A, Shift+T; a right click on a
block just that one), ← → on into the next block in reading order, zoom (the wheel, + − 0, a
double click; a drag outside the blocks or with the middle button moves the picture, Shift+drag
reads an area), Share (the word, its sentence, the block, all blocks or the translation, to Copy
or the share targets, edited in Settings → Sharing), profiles for apps (the app in front picks the
overlay's profile; the toolbar's profile menu, Settings → Profiles → Apps…) and the word under the
mouse in short (its meanings a line per language, the others than English labelled DE; the
mark of the word's own rule, as its Anki tag has it, not of a part of it).

## Layout

| file | what | Kotlin |
|---|---|---|
| `main.rs` | the command line; hands the command to a running Hiroi, else starts; `--import-dictionary` | Main.kt |
| `command.rs` | `show`, `capture`, `open`, `search`, `quit`: a line on the socket | Main.kt |
| `instance.rs` | the socket in `$XDG_RUNTIME_DIR` (tokio listener, the Kotlin app's protocol) | Instance.kt |
| `paths.rs` | where files go (XDG folders; a self-test's own root) | Paths.kt |
| `json_store.rs` | a settings group in a JSON file: core's `KeyValueStore` | JsonStore.kt |
| `desktop.rs` | the stores per group and profile, the dictionaries, lookups, comments, note type styles, version, importing a dictionary | Desktop.kt, DictionaryImport.kt (import) |
| `texts.rs` | the app's strings.xml (built in), Java's `String.format` for them | Texts.kt |
| `theme.rs` | light or dark: the portal's color-scheme or the setting; the results' colours | Theme.kt |
| `images.rs` | pictures in (gdk-pixbuf; WebP by image-webp) and out (PNG/JPEG for cards, BMP for the overlay), crops, image sizes | Images.kt |
| `screen_grabber.rs` | how a screenshot is taken (the setting `screenshot_method`, `AUTO` by desktop) | ScreenGrabber.kt |
| `kwin_screenshot.rs` | org.kde.KWin.ScreenShot2 through a pipe, QImage's pixel formats | KWinScreenshot.kt |
| `portal.rs` | xdg-desktop-portal's Screenshot and Settings (zbus) | Portal.kt, Theme.kt |
| `active_screen.rs` | KWin's active output among GDK's monitors (kscreen-doctor) | ActiveScreen.kt |
| `ocr.rs` | the models and ONNX Runtime's library found, the models loaded once, in the background; a picture or an area read in blocks | Ocr.kt |
| `hiroi_app.rs` | the GTK application: commands, capture, open, the window, the overlays, the tray | HiroiApp.kt |
| `main_window.rs` | the window: its page, the web views over its slots, Search (SearchSteps, Back), the answers to its pages' questions | MainWindow.kt, Dialogs.kt (the window's) |
| `main_messages.rs` | the messages between the window's page and Rust, as serde enums (listed in its doc comment) | |
| `settings_pages.rs` | the settings forms (rows Rust describes, saved as they change): card format, marks, results, Tatoeba, audio, translation | SettingsPages.kt, Form.kt |
| `kanji_pane.rs` | the kanji page (core's KanjiPage: JLPT or Kanken levels' grid or list, radicals) and a kanji's card | KanjiPane.kt |
| `dictionary_import.rs` | the collection out; dictionary updates (core's DictionaryUpdates, FoundUpdates), as the phone's page | DictionaryImport.kt, MainActivity's updates |
| `settings_import.rs` | a settings backup in and out (core's SettingsBackup, SettingsArchive) | SettingsImport.kt |
| `offline_examples.rs` | Tatoeba's sentences downloaded and made here (core's ExampleCorpus), monthly | OfflineExamples.kt |
| `download.rs` | a big file over HTTP streamed to disk with its progress (reqwest) | |
| `self_test_window.rs` | the self-test's steps through the window's pages | |
| `self_test_overlay.rs` | the self-test's overlay over the example sentences, driven as by a mouse and keys | OverlaySnapshotTest.kt |
| `self_test_translation.rs` | the self-test's translation on this computer (`$HIROI_SELF_TEST_TRANSLATION`): models downloaded and deleted through the Settings page, sentences translated and timed | |
| `overlay.rs` | a picture full screen or in a window, its blocks, clicks, drags, keys, the results panel, translation of a block or the whole screen, Join, stepping on into the next block, Share, the profile menu, the word under the mouse in short, decor (`overlay.html`; zoom is the page's) | Overlay.kt |
| `block_join.rs` | blocks joined by hand: text, characters, OCR's look, furigana, links; the parts' groups | BlockJoin.kt |
| `block_words.rs` | a block's words as the dictionaries split it, for ← → | BlockWords.kt |
| `translated_text.rs` | a block's translation laid out over it (measured with Pango, drawn by the page in the same font) | TranslatedText.kt |
| `share_targets.rs` | the share targets (the profile's "share" settings, the phone's), links opened in the browser | ShareTargets.kt |
| `active_app.rs` | the app whose window is in front: a KWin script calling back over D-Bus (zbus), swaymsg, hyprctl, xprop | ActiveApp.kt |
| `screen_decor.rs` | furigana, brackets and marks over a block, in the picture's pixels | ScreenDecor.kt |
| `results_view.rs` | core's `LookupSession` and its `LookupHost`; the results page in a web view of its own; the card creator | ResultsView.kt |
| `translations.rs` | the translation services in their order until one has a translation (on this computer, online), kept for a while | the phone's Translations.kt |
| `offline_translation.rs` | Firefox's models and LFM2 on this computer: their downloads, and a worker thread each with the models loaded (crates/hiroi-translation) | the phone's OnDeviceTranslation.kt, Lfm2Translation.kt |
| `dialogs.rs` | the results' dialogs: message, choose, edit text, a card's edits (GTK windows) | Dialogs.kt |
| `anki_templates.rs` | Yomitan's anki.js in a hidden web view (core's `TemplateCall`); the marks' field script in a sandboxed one | AnkiTemplates.kt, Marks.kt |
| `marks.rs` | the known words' files per profile, the matcher, the sync (AnkiConnect) when due | Marks.kt |
| `audio.rs` | sounds decoded by symphonia, played by cpal; spd-say for text-to-speech | Audio.kt |
| `tray.rs` | the StatusNotifierItem and its menu (ksni), the icon drawn with cairo | Tray.kt |
| `web.rs` | the `hiroi://` scheme, its Content-Security-Policies, `Page`: a web view and its JSON bridge | |
| `runtime.rs` | the tokio runtime beside GTK's main loop | |
| `assets.rs`, `assets/` | the pages' files, built into the binary (and the app's anki.js and fallback sounds); the window's page is `main.html` with ES modules (`main.js`, `ui.js`, one per tab) on `vendor/htm-preact.js` | |
| `self_test.rs` | `--self-test` | |
| `logging.rs` | `log` to stderr (`HIROI_LOG=debug`) | |

### How the parts talk

- **Threads.** GTK's main thread owns every widget and web view. Async code that touches them runs
  on GTK's main context (`glib::spawn_future_local`) and awaits work on tokio with
  `runtime::run(future)`, which spawns it on the runtime and gives its output back. tokio has 2
  worker threads (I/O only); CPU work (OCR, decoding pictures, the decor) goes to
  `spawn_blocking`. Channels between the two are `tokio::sync::mpsc`, which work outside the
  runtime too. A tokio task never blocks on GTK's thread (theme.rs keeps its answer in an atomic
  for that reason: a worker waiting on a lock GTK's thread held, while that thread waited on a
  task stuck in the worker's slot, hung Hiroi).
- **The lookup session's host** (`results_view::Host`) is `Send + Sync` and called from any
  thread: what touches GTK goes through `MainContext::invoke` (run at once when already on GTK's
  thread) and finds its view by number in a thread-local registry, so no GTK object crosses
  threads. The overlay's callbacks find the overlay the same way. Core's `CardCreator` holds its
  Anki, the dictionaries and the note type styles as `Arc`s; the AnkiConnect clients are made once
  per address and kept (a few at most), so cards ask each one request at a time.
- **Pages.** Every page is served from `hiroi://app/<file>` (embedded with `include_bytes!`);
  pictures an overlay shows are `hiroi://picture/<n>` and the results' shell `hiroi://page/<n>`
  while they're kept. Each response carries a Content-Security-Policy and `nosniff`. The app's
  pages: `script-src hiroi:`, no inline scripts or styles, no eval, nothing from the network.
  The results page (core's `ResultsHtml::shell()`, the phone's page, with its script and styles
  inline and inline `onclick`/`style` attributes in its HTML) gets `web::RESULTS_CSP`:
  `default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:;
  font-src data:; media-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`.
  That is what's allowed beyond the app's policy: inline scripts and handlers and inline styles,
  for that page only; still no eval, no `hiroi:` files, no connections, images only as `data:`
  (the dictionaries' are), no forms or frames (the self-test checks eval and a network image are
  blocked). Its `Hiroi.post` bridge is a WebKit user script. Links to `http(s)` open in the
  browser; any other navigation away from `hiroi://` is refused.
- **Messages.** A page posts JSON with `hiroi.post({type: …})`
  (`window.webkit.messageHandlers.hiroi.postMessage(json)`); each window decodes it into its
  own serde `Message` enum (`#[serde(tag = "type")]`). Rust answers with `Page::send(&Call::…)`,
  which runs `hiroi.receive(json)` in the page; scripts sent before the page has loaded wait for
  it. `assets/hiroi.js` is the page side; it also puts `.dark` on the page as its address's
  `theme` says. The results page posts the session's own messages (`session.handle`).
- **The overlay.** Rust keeps the blocks and what's looked up; the page draws the picture and,
  on a canvas, what Rust sends (`draw`: boxes, the word's characters, furigana, brackets, marks,
  as the Kotlin's canvas did) and the panel's frame (header, 文A, Copy, ✕, translation, message).
  The results are a second web view in a `gtk::Overlay` over the page, placed where the page's
  `#slot` is (it posts `slot`). Keys are a capture-phase controller on the window, so they work
  whichever view has the focus (← → and Ctrl+C stay the results' while they have it, as in
  Kotlin). A screenshot is shown as a BMP (written in no time; a PNG of a 5K screen takes a
  second), a picture opened as its own file. Zooming and moving the picture are the page's (a
  CSS transform of the picture, the canvas drawn at the same scale); it tells Rust how far it's
  zoomed (`zoomed`), and Rust asks it to keep a word in view (`reveal`). The mouse resting posts
  `hover` (once a frame at most); Rust looks the word up in a second `LookupSession` of the
  results' view, which has no page and no history (not counted), and sends the page the word in
  short (`brief`). Share's and the profile's menus are drawn by the page from what Rust sends.
- **Profiles.** `desktop::active_profile()` is core's `active_profile::current`: an overlay
  `use_profile`s the profile of the app that was in front when the screen was read
  (`Profiles::for_app`) and resumes it when its window is active again, the window the default
  one, so settings are read for the screen in front. Capture asks `active_app::current()` while
  the screenshot is taken (Hiroi's own window in front: `hiroi`, the default profile) and keeps it
  among the recent apps.

## Build and run

The host has no GTK 4/WebKitGTK development files, so the crate isn't in the workspace's
`default-members` and is built in the container (Debian 12: GTK 4.8, WebKitGTK 2.50, glibc 2.36,
so the binary runs on current distributions):

```
podman build -t hiroi-desktop-build -f rust/containers/Containerfile.desktop rust/containers   # once
rust/containers/desktop.sh cargo build -p hiroi-desktop            # rust/target-desktop/debug/hiroi
rust/containers/desktop.sh cargo build --release -p hiroi-desktop  # thin LTO: ~3 min from clean with the translation
rust/containers/desktop.sh cargo build --profile dist -p hiroi-desktop --features offline-translation,lfm2   # as packaged (target-desktop/dist/hiroi, fat LTO, stripped): ~6 min, 33.7 MB
rust/containers/desktop.sh cargo test -p hiroi-desktop [--features offline-translation,lfm2]
rust/containers/desktop.sh cargo clippy -p hiroi-desktop --all-targets [--features offline-translation,lfm2]
```

The features `offline-translation` (Firefox's models, slimt) and `lfm2` (LFM2, llama.cpp) are off
by default and on in the packages (scripts/package-linux.sh): they build C++ (`crates/hiroi-translation`,
about 1.5 min the first time, then cached in the target folder), see "Translation on this computer".

```
hiroi                     opens the window (and keeps running for the next commands)
hiroi --capture           reads the screen (bind it to a shortcut)
hiroi --open picture.png  a picture (PNG, JPEG, WebP…) read with OCR, or a saved screen (.hiroi.webp)
hiroi --search 見る        in the window's search
hiroi --quit
hiroi --import-dictionary jitendex.zip
```

`--import-dictionary ZIP` isn't in the Kotlin app: it imports a Yomitan dictionary or Hiroi's
collection into the data folder and quits (a development aid; the Dictionaries page does the same).

A second `hiroi` hands its command to the first through `$XDG_RUNTIME_DIR/hiroi-$USER.sock`
and exits. The protocol and the socket are the Kotlin app's, so don't run both at once.

The OCR models are found in `$HIROI_OCR_MODELS`, `<the program's folder>/../share/hiroi/ocr`
(installed) or the repository's `build/ocr-models/ocr` (development), the first with `det.onnx`.

**OCR's engine** is ONNX Runtime (core's `ort` feature, `OrtModel`), as on the phone: Microsoft's
build of 1.32.0 for x86_64 Linux (`onnxruntime-linux-x64-1.32.0.tgz` from its GitHub release, the
version of the app's onnxruntime-android), which `scripts/onnxruntime-linux.sh` downloads once,
checks against its SHA-256, keeps in `~/.cache/hiroi/onnxruntime` and unpacks into the repository's
`build/onnxruntime` (`libonnxruntime.so`, its MIT `LICENSE` and `ThirdPartyNotices.txt`;
`desktop-self-test.sh` and the packaging scripts run it). It's loaded by its path when the models
first are (ort's load-dynamic, nothing linked at build time): `$ORT_DYLIB_PATH`, else
`<the program's folder>/../lib/hiroi/libonnxruntime.so` (installed), else `build/onnxruntime`
(development; `ocr::onnxruntime_library`). Without it, OCR says ONNX Runtime isn't installed and
the rest of Hiroi works. It needs glibc 2.28 and GLIBCXX 3.4.22, older than Debian 12's. The lines
are read one after another, each on up to 4 of its threads (the phone reads 4 at once, which
is 3% faster here for more memory, `rust/SPEED.md`; 8 threads weren't faster). On this computer it reads twice as fast as tract did
(p1 0.63 s against 0.98 s in the self-test, the example sentences 0.44 s against 0.78 s, the models
loaded in 0.2 s against 0.44 s), and leaves tract's 80 crates out of the build (373 → 298 crates);
the library is 34.8 MB beside the program, which is 20 MB smaller without tract. tract stays core's
default and the Android app's `--tract` option, not the desktop's.

**The allocator** is mimalloc (`mimalloc` 3.7.3 as the global allocator, its C built by the crate,
without its secure mode), as the Android library's; GTK, WebKit and the C++ keep glibc's malloc.
After a dictionary's import and each OCR read `desktop::release_memory` gives back what mimalloc
keeps free (`mi_collect`): Hiroi's PSS after the self-test's overlay is 40 MB lower with it.
Against glibc's malloc (same build otherwise, self-test medians): Jitendex's import 6.6 s against
7.0 s, the rest within the noise, PSS the same.

Versions: `gtk4` 0.10 and `webkit6` 0.5 (gtk-rs 0.21), not gtk4 0.11/webkit6 0.6: gtk4 0.11 puts
`gtk::Accessible` behind its `v4_10` feature and webkit6 0.6 uses it, so that pair needs GTK 4.10,
newer than Debian 12's 4.8. One version feature is on, gtk4's `v4_6` (GDK's FileList, for files
dropped on the window); the rest is in GTK 4.0 and WebKitGTK 2.40 (the script messages with a
reply are 2.40's). zbus is 5 (ksni's) without its async-io runtime, on our tokio.

### The window

One page (`hiroi://app/main.html`) under the app's strict policy, written with Preact and htm:
`assets/vendor/htm-preact.js` is htm 3.1.1's standalone build (Preact 10, its hooks and htm in one
ES module; htm is Apache-2.0, Preact MIT), fetched from
`https://cdn.jsdelivr.net/npm/htm@3.1.1/preact/standalone.module.js` (unpkg's is the same) and
kept unchanged under a four-line header: `tail -n +5 assets/vendor/htm-preact.js | sha256sum` is
`72284e8e9079c87817145df1110f74e8a2aa040b2fc384922e18dfcb46fc1fd7`. No npm, no build step: the
pages are ES modules as they are, and htm's tagged templates need no eval. About 42 KB of the
window's own HTML, CSS and JS, 13 KB of Preact and htm.

- **Messages** (`main_messages.rs`): the page posts what needs no answer (`hiroi.post`: `tab`,
  `slots`, `search`, `back`…), asks what it awaits (`await hiroi.ask({type: …})`, a WebKit script
  message with a reply: `UserContentManager::register_script_message_handler_with_reply`, answered
  by `web::Reply` as `{ok}` or `{error}`), and Rust pushes updates (`Page::send`: import progress,
  the search's text, Tatoeba's status). File dialogs are GTK's `FileChooserNative` (portal-friendly;
  GTK 4.8 has no FileDialog), asked for with `chooseFiles`; the asks that take files take paths,
  which is how the self-test imports without a dialog. Confirmations (delete, remove a profile,
  API keys in a backup) and names are dialogs drawn in the page.
- **Web views over the page**: the search's results (`ResultsView`, core's results page) and the
  kanji page's grid or radicals and its card (`KanjiPane`, core's KanjiPage under the results'
  policy, as its HTML has inline scripts) are web views of their own in a `gtk::Overlay` over the
  page, allocated exactly where its slots are (`slots`, posted on resize; `get-child-position`).
  The toast is a GTK label above them.
- **Pages**: Search (typed, 120 ms; Japanese completes, romaji and meanings search; ← and Alt+← and
  the mouse's back button go back through core's SearchSteps, scrolled as left; a tile searches its
  word); Kanji (JLPT or Kanken levels' grid or list coloured by the marks, radicals with names of your own, a
  kanji's card; made when first shown); Dictionaries (import with progress, the collection in and
  out, order, switches, delete, files dropped on the window, updates: check, the weekly check, the
  update dialog, download and replace keeping settings that name it); Anki (AnkiConnect, deck, note
  type, its fields with Yomitan's defaults, tags, then the card format's form and Yomitan's
  templates); Marks (sync, form, rules with colours); Screen (how it's taken, the shortcut's
  command and Copy, read in 3 s, Open a picture or saved screen); Settings (results with theme,
  Tatoeba's sentences, audio and its sources, translation and its online services, profiles: use,
  copy, rename, remove, which reopen the window; a backup in or out; about; Quit).

### Translation on this computer

As on the phone: **Firefox's models** run by slimt (DavidVentura's fork, with SentencePiece and
ruy) and **LFM2** (Liquid AI's LFM2-350M-ENJP-MT, Q4_K_M) run by llama.cpp b13171, the APK's
sources at the same pinned commits. `crates/hiroi-translation` builds them with CMake (the `cmake`
crate) from GitHub's archives, checked against the Gradle task's SHA-256s and kept in
`~/.cache/hiroi/native-sources` (`$HIROI_NATIVE_SOURCES`; desktop.sh mounts it, so they're
downloaded once), over small C shims shared with the Android app's folder
(`app/src/main/cpp/hiroi_translation.h`, `slimt_c.cpp`, `llm_c.cpp`: load, translate, free; LFM2's
answer piece by piece through a callback), declared by hand in Rust (no bindgen), all static in
the binary (+7.6 MB). The APK keeps its own JNI glue (slimt_jni.cpp, llm_jni.cpp) for now.

- **Models**: Firefox's aren't in the packages: they're downloaded from Mozilla's Remote Settings as
  the phone takes them (core's FirefoxModels: desktop Firefox's release choice, ja→en 2.0, 70 MB;
  other languages through English, 40 MB more) on first use or with Settings → Translation's
  Download, into `~/.local/share/hiroi/firefox-models/<from>-<to>` (the phone's layout); LFM2's GGUF
  (230 MB) is in the packages, found as `../share/hiroi/lfm2` from the program; a build without it
  has a Download, from Hugging Face at the APK's revision, into `~/.local/share/hiroi/lfm2`. Each
  file is checked against its SHA-256 as it comes (`download::to_file_checked`); Delete removes what
  was downloaded, never the package's.
- **Workers**: each engine's models live on a thread of their own (`hiroi-firefox`, `hiroi-lfm2`),
  fed by a tokio channel, the answer back through a oneshot; slimt keeps the two language pairs
  used last, and both close their models after ten minutes without a translation. LFM2 stops
  when nobody waits for its answer any more (an overlay closed).
- **Services** (`translations.rs`, the phone's Translations.kt): Settings → Translation's list,
  tried in order until one has a translation, now with Firefox's models and LFM2 besides DeepL,
  LibreTranslate and custom URLs; Firefox's translates all blocks it's given in one go, DeepL in
  one request, LFM2 one sentence at a time and never the whole screen (文A), except with a right
  click on the toolbar's 文A (文A held on the phone). A block right clicked is translated with
  LFM2 first where it's set up, even below Firefox's models (a box long-pressed). With *LFM2 in the
  background* (on by default, shown where LFM2 runs), the overlay has LFM2 translate every block's
  sentences one after another as it opens, and its translations replace Firefox's drawn ones as
  they come; the toolbar's 文A shows ✧ meanwhile, ✦ once they're all there. Translations are kept
  (200, the least recently used dropped).
- **llama.cpp's build** (measured on a Ryzen 7 1700, AVX2, 4 threads, LFM2 over the Help's example
  sentences): x86-64 with AVX and F16C, static (chosen), 0.33 s a sentence (the prompt ~0.15–0.23 s,
  then ~13 ms a token), load 0.17 s; `GGML_CPU_ALL_VARIANTS` (14 CPU backends as libraries, the
  best chosen at run time; llama.cpp shared too, +20 MB of .so files) 0.30 s a sentence (the
  haswell one here: the prompt ~0.15 s), load 0.33 s. 9% faster wasn't worth shipping 17 libraries
  beside the binary; `HIROI_GGML_VARIANTS=1` still builds that way to measure (the example's
  `HIROI_GGML_BACKENDS`). Instead ggml's CPU backend is in the binary twice (chosen): for x86-64
  with AVX and F16C as before, and for x86-64-v3 (AVX2, FMA, F16C, BMI2: ggml's `haswell` flags),
  built by build.rs in a second CMake build of `ggml-cpu` alone. Each copy is put into one object
  (`ld -r --force-group-allocation`, so C++'s inline functions and templates stay each copy's own,
  never the other processor's code) whose symbols `objcopy` makes local, all but
  `ggml_backend_cpu_reg`, renamed per copy (`ggml_cpu_choice.c` is ggml's `ggml_backend_cpu_reg`
  and calls the one chosen); build.rs checks nothing else is global and neither has static
  initializers. `llm::init` chooses by `is_x86_feature_detected!` before llama.cpp starts
  (`llm::cpu_code`; `HIROI_GGML_CPU=base` forces the other, to compare; `HIROI_GGML_V3=0` builds
  without). +1.2 MB. LFM2 a sentence with 8 threads 0.237 s against 0.255 s (−7%), with 4 threads
  0.296 s against 0.325 s (−9%), the same translations; loading takes 0.37 s instead of 0.21 s
  (ggml repacks the weights for AVX2). A processor without AVX and F16C doesn't get LFM2 offered
  (`offline_translation::lfm2_unavailable`), as llama.cpp would crash there; ggml's CPU code has no
  static initializers, so the rest of Hiroi runs there. Threads: half the logical processors, 2–8
  (8 threads 0.25 s a sentence here).
- **Times** (release, the container, Ryzen 7 1700): Firefox's ja→en model loads in 0.55 s; the
  example sentences' 5 blocks in one go 0.17 s warm (0.81 s with loading), one sentence 39 ms;
  LFM2 a sentence 0.21 s warm (0.47 s with loading), its first piece after 0.14 s. Downloads here:
  Firefox's 70 MB in 2 s, LFM2's 230 MB in 4.5 s. With both loaded Hiroi's PSS is ~1.0 GB instead
  of ~0.37 GB.
- `cargo run --release -p hiroi-translation --features slimt,lfm2 --example translate -- …` times
  either engine on its own; its tests run with `HIROI_FIREFOX_MODEL` (a ja-en folder) and
  `HIROI_LFM2_MODEL` (the GGUF).

### Not tried here (no desktop in the container)

KWin's and the portal's screenshots, Spectacle/grim/GNOME Screenshot/X11 tools, KWin's active
output, the portal's colour scheme (the container's bus has no portal: light), the tray (no
StatusNotifierWatcher: it logs and goes on), sound output (no ALSA device; decoding is tested),
AnkiConnect (no Anki: the card button stays waiting, the marks don't sync), online translation
(no service set), the dialogs (GTK windows; none is opened by the self-test), the file dialogs
(the self-test hands the pages paths), files dropped on the window, notify-send after the window
is closed, the Anki page against a real Anki (it shows "Can't reach Anki"), the marks' Sync now,
downloading and installing a dictionary update (the weekly check ran against the network and
found Jitendex's), downloading and making Tatoeba's sentences, Read the screen in 3 seconds, the
app in front (KWin's script, swaymsg, hyprctl, xprop: there's none in the container; the
self-test gives the overlay its app), a share target opened in the browser, a pinch on a
touchpad (WebKitGTK zooms the page itself; the wheel and the keys zoom the picture).
Their parsing is
unit-tested (KWin's pixel formats, kscreen-doctor's outputs, file URIs, the icon) and a missing
tool fails with a message.

## Self-test

`hiroi --self-test DIR [PICTURE]` needs nobody at the screen. With settings and data of its own
in `DIR/home` (the user's are never touched), it imports a dictionary there unless one is there
from a run before (`$HIROI_SELF_TEST_DICTIONARY`, else the repository's
`scripts/example-dictionary.zip`), opens the window and goes through its pages
(`self_test_window.rs`): searches 食べた (as `--search` does, through the page's box) and checks
the results are 食べる's over the page, searches 見る and goes back with the page's ← to 食べた,
saves each page as GTK draws the window (`DIR/page-NAME.png`: search, kanji, dictionaries, anki,
marks, screen, settings), taps 食 on the kanji page and checks its card (`page-kanji-card.png`),
shows the radicals with the page's button (`page-kanji-radicals.png`), imports the example
dictionary through the Dictionaries page's `importFiles` (not the file dialog), checks the
page's list and deletes it with `deleteDictionary`, turns Compact tags over through the card
format's form and reads `anki.json` back (the key, its value, sorted keys, org.json's one-space
indent), exports a settings backup and imports it through the Settings page's messages, then
sets the theme dark, opens the window anew and saves each page again (`page-NAME-dark.png`) and
goes back to the theme it had. It then checks the app pages' policy blocks eval and inline
scripts, opens the overlay
full screen on the first monitor with PICTURE (default `testdata/ocr/p1.png`)
and reads it with OCR, posts a click on 喫 of the title as the canvas would and waits for the
results page to paint (checks they're 喫茶店's and that the results page blocks eval and network
images), reads an area dragged around the title again, steps → to the next word, turns furigana
on and checks readings are drawn, calls Yomitan's templates (`defaults`) and a field script in
their hidden web views, prints the timings and the memory of Hiroi and WebKit's processes (RSS
and PSS from `/proc`; `HIROI_LOG=debug` adds the largest mappings), saves
`DIR/overlay.png` (the overlay's page), `DIR/results.png` (the results page),
`DIR/overlay-window.png` (the window as GTK draws it, both web views) and
`DIR/overlay-furigana.png`, closes the results and the overlay with Esc. Then, as the Kotlin
app's OverlaySnapshotTest (`self_test_overlay.rs`), it draws the Help's example sentences in a
picture (two lines, a sentence cut over a bubble apart, a column, a line at the bottom), makes an
Okular profile for `org.kde.okular` with a translation service of the test's own (a local HTTP
server), opens the overlay for that app and checks it uses that profile, clicks 友達, steps → 12
times (on through 新しい, 早速 and 届かなかった into the other blocks, no punctuation) and ← once,
joins the second line and the bubble with J, rests the mouse on 食べさせられた (its word in short),
opens Share's menu (a word to DeepL), translates every block (Shift+T) and one by a right click,
zooms in on the column with the wheel and steps through it, saving `DIR/overlay-steps-*.png` at
each step, and checks the default profile is in use again once it's closed. It exits 0 (1 if a
step failed or it took over 240 s after the import). `HIROI_SELF_TEST_PAGES_ONLY=1` stops after
the window's pages (a debug build's OCR is slow): `desktop-self-test.sh -e PROFILE=debug -e
HIROI_SELF_TEST_PAGES_ONLY=1`. With the example dictionary (no `HIROI_SELF_TEST_DICTIONARY`) the
clicks on p1 are left out, as it hasn't 喫茶店 and the other words of p1.

`HIROI_SELF_TEST_TRANSLATION=firefox` (or `firefox,lfm2`; a build with the features) adds the
translation on this computer after the window's pages (`self_test_translation.rs`): through the
Settings page's messages, the models' state, Firefox's models for Japanese → English downloaded with
Download (and LFM2's), the services set to them; the Help's example sentences translated as 文A
does (Firefox's models, timed with loading and again), one with LFM2 as a card does, LFM2's answer
as it grows; in the Okular overlay, the toolbar's 文A right clicked (every block by LFM2); at the
end the models deleted through the page (`HIROI_SELF_TEST_KEEP_MODELS` keeps them):
`desktop-self-test.sh -e HIROI_SELF_TEST_TRANSLATION=firefox,lfm2` (about 300 MB downloaded).

Headless in the container, with Weston 10's headless backend (mount a dictionary to use a real one):

```
rust/containers/desktop.sh bash -c '
  export XDG_RUNTIME_DIR=/tmp/xdg; mkdir -p -m 700 $XDG_RUNTIME_DIR
  weston --backend=headless-backend.so --socket=wayland-test --width=1920 --height=1080 --idle-time=0 &
  sleep 1
  WAYLAND_DISPLAY=wayland-test GTK_A11Y=none GSK_RENDERER=cairo WEBKIT_DISABLE_DMABUF_RENDERER=1 \
    dbus-run-session -- target-desktop/release/hiroi --self-test target-desktop/self-test'
```

X11 works too: `Xvfb :9 -screen 0 1920x1080x24 & DISPLAY=:9 GDK_BACKEND=x11 hiroi …`
(`xvfb-run` needs `xauth`, which the image doesn't have).

What to expect in the container: bubblewrap can't sandbox inside it, so WebKit says it runs the
web processes without the sandbox; headless Weston has no seat, so GDK logs a
`gdk_seat_get_keyboard` critical (harmless). There's no GPU, so GTK and WebKit render with Mesa's llvmpipe, which costs
much memory; `GSK_RENDERER=cairo WEBKIT_DISABLE_DMABUF_RENDERER=1` roughly halves it (PSS) and
is faster there. The container has no emoji font, so the results' 🔊 buttons show as boxes.
Numbers from the container aren't a desktop's.

## Packages

`scripts/package-linux.sh [deb] [rpm] [appimage]` (the JavaFX/jpackage scripts' names and usage)
builds the `dist` binary (`target-desktop/dist/hiroi`: fat LTO, one codegen unit, stripped) in the
container with `offline-translation,lfm2`, takes the OCR models from Gradle's `:ocrModels`
(`build/ocr-models/ocr`; a JDK 21 only the first time), ONNX Runtime (`build/onnxruntime`, from
`scripts/onnxruntime-linux.sh`) and LFM2's model with its license (`~/.cache/hiroi/lfm2`) and writes
`build/linux/`; `scripts/install-linux.sh [--uninstall]` installs the same under `~/.local`
(`lib/hiroi/{bin/hiroi,lib/hiroi/libonnxruntime.so,share/hiroi/{ocr,lfm2,onnxruntime}}`, a `bin/hiroi`
link, the menu entry and icons). Tools: podman,
`dpkg-deb`, `rpmbuild`, `mksquashfs` (as before; no fakeroot: `dpkg-deb --root-owner-group`).

- **deb / rpm**: `/usr/bin/hiroi`, `/usr/share/hiroi/ocr` and `/usr/share/hiroi/lfm2` (found as `../share/hiroi/…` from the
  program), `/usr/lib/hiroi/libonnxruntime.so` (found as `../lib/hiroi/…`; the rpm neither offers it
  to other packages nor asks for what it links: `__provides_exclude_from`), its license and
  third-party notices in `/usr/share/hiroi/onnxruntime`, `/usr/share/applications/io.github.kvth.hiroi.desktop` (`linux/`: the app id
  `io.github.kvth.hiroi`, Read the screen, and `X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2`,
  which KWin checks against the program that asks: so KWin's own screenshots for the deb's, the
  rpm's and install-linux.sh's), hicolor icons (SVG, 256 px PNG). The deb depends on `libgtk-4-1
  (>= 4.8)`, `libwebkitgtk-6.0-4 (>= 2.40)`, `libasound2` and libstdc++ (Debian 12 on; Ubuntu's t64
  packages provide those names); the rpm's requirements are found by rpmbuild from the binary's
  libraries (`libgtk-4.so.1()(64bit)`…, so Fedora's and openSUSE's names alike).
- **AppImage**: GTK 4.8 and WebKitGTK 2.50.6 inside, Debian 12's (`rust/containers/appdir.sh`, run
  in the build container): every library ldd finds for the binary, WebKit's processes and its
  injected bundle, but AppImage's excludelist (glibc, libstdc++, OpenGL/EGL/gbm/drm, libX11/libxcb,
  Wayland's client, ALSA, fontconfig/freetype/harfbuzz/fribidi, zlib, expat…): 143 libraries, 237 MB
  before compression. WebKit finds its processes at a compiled-in folder (PKGLIBEXECDIR; no variable
  for it in a release build), so the copy of libwebkitgtk-6.0.so.4 has
  `/usr/lib/x86_64-linux-gnu/webkitgtk-6.0` replaced by `./././././././././././././webkitgtk-6.0`
  (as long), and `/usr/bin/xdg-dbus-proxy` by `.//./././xdg-dbus-proxy` (Debian's, bundled: the
  system's would get the bundled GLib through LD_LIBRARY_PATH), relative to usr/lib, which AppRun
  makes the working folder (`HIROI_CWD` keeps the folder Hiroi was started in, for the files it's
  given). With the system's `bwrap` WebKit's processes run in its sandbox (the bundled folders are
  in LD_LIBRARY_PATH, which WebKit binds into it), else WebKit is told to go without. AppRun also
  sets GTK's schemas (the file dialog's, `org.gnome.desktop.interface`'s defaults), the MIME database (gdk-pixbuf
  tells PNG from JPEG by it), no GIO modules, gdk-pixbuf loaders or GStreamer plugins of the
  system's (built for its GLib); no GStreamer plugins are bundled (Hiroi plays sounds with cpal).
  The programs of the system's Hiroi starts (Spectacle, grim, notify-send, spd-say, the browser…)
  get the environment as it was before AppRun (`paths::HostCommand`, `paths::launch_context`). The
  menu entry has no KWin line (an AppImage's program isn't the entry's): Spectacle's screenshots.
  The runtime is AppImage's type2-runtime 20251108, SHA-256 checked, in `~/.cache/hiroi/tools`.
- **WebKit's scale**: WebKitGTK scales a page by the text's DPI as GTK has it (`gtk-xft-dpi`, from
  the desktop's settings portal or GSettings), else by its monitor's DPI from the monitor's size;
  in headless Weston (no portal, a pixel a millimetre: 25 dpi) the full-screen overlay was drawn a
  quarter as big (`innerWidth` 7256 for 1920 pixels), with the AppImage's GTK 4.8 without the
  interface schema and with Fedora's and Ubuntu's GTK 4.2x always. Hiroi now sets `gtk-xft-dpi` to
  96 where the desktop leaves it unset (`hiroi_app::font_dpi`), as GTK's own text.
- **Sizes** (6.9.0, with LFM2's model, 229 MB, and ONNX Runtime, 34.8 MB): binary 33.7 MB; deb
  252.7 MB, rpm 254.7 MB, installed 305 MB; AppImage 348.3 MB. With tract instead (6.7.0): binary
  53.7 MB (46 MB without the translation); deb
  247.5 MB, rpm 249.1 MB, installed 297 MB (with the OCR models, 21 MB); AppImage 342.8 MB. Without
  the model (6.4.0): deb 32.9 MB, rpm 34.3 MB, installed 72 MB, AppImage 125.6 MB. The JavaFX ones
  were: deb 119 MB, rpm 119 MB (installed 210 MB), AppImage 130 MB.

`scripts/smoke-test-linux.sh [APPIMAGE] [IMAGE…]` runs the AppImage's `--self-test` (the example
dictionary, an empty data folder; p1's clicks left out, as that dictionary hasn't its words) in clean
containers of Fedora (latest, 45 now), Ubuntu 26.04 and Debian 12, headless on Weston, with only what
a desktop has (Mesa, ALSA, a CJK font, D-Bus, bubblewrap); images it pulls it removes again. Results
(the final AppImage): Fedora 45, Ubuntu 26.04 and Debian 12 pass, in about 65–75 s each; with
`HIROI_SMOKE_SANDBOX=1` (privileged containers, where bubblewrap works) too, WebKit's processes then
in its sandbox. `HIROI_SMOKE_INSTALL=1` installs the deb (apt) or rpm (dnf) instead, with the
distribution's own GTK and WebKitGTK, and runs `/usr/bin/hiroi`'s: Fedora 45 (GTK 4.24, WebKitGTK 2.54),
Ubuntu 26.04 (4.22, 2.52) and Debian 12 (4.8, 2.50) pass, in about 75–100 s each. `HIROI_SELF_TEST_*`
variables go on to the self-test: with `HIROI_SELF_TEST_TRANSLATION=firefox,lfm2`, both ways pass on
the three, LFM2 translating with the package's model ("comes with Hiroi", nothing downloaded, left
there by Delete) and Firefox's models downloaded. With ONNX Runtime bundled (6.9.0), both ways pass
on the three again, OCR from the package's library (`usr/lib/hiroi/libonnxruntime.so`, p1 read in
0.59–0.63 s); the AppImage's library is ONNX Runtime's alone (its own needs are glibc's and
libstdc++'s, which the AppImage leaves to the system).
