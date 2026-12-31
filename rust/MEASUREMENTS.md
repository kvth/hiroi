# Measurements

## Android stage 1: OCR through the Rust core (hiroi-android)

The app's OCR ran core's Kotlin `PaddleOcr` on ONNX Runtime 1.32 (`onnxruntime-android`, intra-op
threads min(cores, 4)). Now it runs core's Rust `PaddleOcr` on tract 0.23.12 over JNI
(`rust/crates/hiroi-android`, `app/.../ocr/RustOcr.kt`): the detector single-threaded, a plan per
input size (the last 2 kept), lines read by min(cores, 4) threads sharing one symbolic-width
recognizer plan.

### Builds compared

| | Kotlin (baseline) | Rust |
|---|---|---|
| APK | main checkout's `build/outputs/hiroi-6.0.0-release.apk` (built from e71e322-dirty, which became ed0cc4c; OCR code the same as this branch's base) | this worktree, `./podman-build-apk.sh --no-lfm2` → `build/outputs/hiroi-6.0.0-no-lfm2-release.apk`; with LFM2 `./podman-build-apk.sh` |
| OCR engine | ONNX Runtime 1.32.0 (`libonnxruntime.so` + `libonnxruntime4j_jni.so`) | tract-onnx 0.23.12 in `libhiroi_android.so` (Rust 1.100.1, release profile: fat LTO, codegen-units 1, stripped, panic=unwind) |
| Test APK (both) | this worktree's `hiroi-6.0.0-no-lfm2-debug-androidTest.apk` (it calls only `PaddleScreenOcr.recognize`/`recognizeArea`, which both builds have with the same signature) | same |

Both are release (non-debuggable) APKs signed with the same debug key, installed over each other
on the same emulator, the instrumentation run against each.

### Emulator

Private copy of `scripts/emulator.sh` (container `hiroi-emulator-rust`), `start` with the example
dictionary: Android 15 `sdk_phone64_x86_64` (AE3A.240806.019, userdebug), emulator 37.3.10, x86_64,
4 virtual CPUs, `-memory 2048` (MemTotal 2.5 GB), software rendering (swiftshader_indirect), KVM on
an AMD Ryzen 7 1700 (8 cores / 16 threads) host with other work running. Screen 1080×2400.

### OCR time without UI (OcrBenchmarkTest)

```
emulator.sh adb install -r /apk/<app>.apk
emulator.sh adb install -r /apk/hiroi-6.0.0-no-lfm2-debug-androidTest.apk
emulator.sh adb shell am force-stop io.github.kvth.hiroi
emulator.sh adb shell am instrument -w -e class io.github.kvth.hiroi.OcrBenchmarkTest \
  io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
emulator.sh adb logcat -d -s HiroiOcrBenchmark:I HiroiOcr:D
```

Each of core's test pages (`testdata/ocr/p1.png`–`p8.png`) read 5 times by
`PaddleScreenOcr.recognize`, median in ms (warm: the first page's first read is timed apart);
the area is p1's line of opening hours (756×100) read by `recognizeArea` (3 zooms).

| | Kotlin + ONNX Runtime | Rust + tract | Rust / Kotlin |
|---|---|---|---|
| models loaded | 298 | 615 | 2.1× |
| p1's first read, models loaded (cold) | 1394 | 2218 | 1.6× |
| p1 1080×2010, 10 lines | 871 | 1395 | 1.60× |
| p2 1080×2010, 11 lines | 725 | 1200 | 1.66× |
| p3 1080×2010, 8 lines | 339 | 597 | 1.76× |
| p4 1080×2010, 6 lines | 482 | 864 | 1.79× |
| p5 1080×2010, 9 lines | 411 | 739 | 1.80× |
| p6 1080×1138, 11 lines | 690 | 1201 | 1.74× |
| p7 1080×860, 3 lines | 375 | 834 | 2.22× |
| p8 1080×1520, 17 lines | 492 | 809 | 1.64× |
| **8 pages, medians summed** | **4385** | **7639** | **1.74×** |
| area of p1 (3 zooms) | 470 | 1388 | 2.95× |

The text read is the same: all 75 lines of the 8 pages and the area, character for character
(`diff` of the logged lines). A new picture size costs the Rust a detector plan, ~200 ms here
(p6–p8's first runs: 1403, 993, 1039 ms against medians of 1201, 834, 809); an area read at 3
zooms has 3 new sizes, and with 2 plans kept every area read makes all 3 again, hence its 3×.

### Saved screens (SavedScreenOcrTest, `emulator.sh ocr-test`'s test)

```
emulator.sh adb shell am instrument -w -e class io.github.kvth.hiroi.SavedScreenOcrTest \
  io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
```

| | Kotlin + ONNX Runtime | Rust + tract |
|---|---|---|
| result | OK, 13 of 14 saved screens checked (the ML Kit one skipped) | OK, 13 of 14: the same lines in the same places as when they were saved |
| OCR time, 13 screenshots 1080×2400 (sum of PaddleScreenOcr's "read in") | 15308 ms | 19719 ms (1.29×) |

### OCR in the app (Open a picture), and RAM after it

Hiroi force-stopped, then `am start -a io.github.kvth.hiroi.action.PICK_PICTURE --ez translate false
-n io.github.kvth.hiroi/.CameraActivity`, p1.png picked in the photo picker; the overlay's "OCR
took" (LookupActivity) and `adb shell dumpsys meminfo io.github.kvth.hiroi` 5 s after it. "Warm":
the same again without force-stopping. In the app OCR competes with the UI's software rendering
on the same 4 CPUs.

| | Kotlin + ONNX Runtime | Rust + tract |
|---|---|---|
| models loaded | 376 ms, when the picture is read | 1218 ms + 325 ms getting the detector ready for 1080×2400, while the picker is open (`PaddleScreenOcr.prepareInBackground`) |
| OCR took, cold | 4679 ms | 2910 ms |
| OCR took, warm (3 runs) | 4674, 4569, 4388 ms | 3597, 3679, 3691 ms |
| TOTAL PSS after cold / warm | 271950 / 339367, 273097, 332803 KB | 153375 / 151036, 148309, 149876 KB |
| Native Heap (PSS) after cold / warm | 182469 / 243721 KB | 67486 / 67742 KB |
| TOTAL RSS after cold / warm | 441876 / 510100 KB | 323196 / 321480 KB |

In the benchmark's own process (`dumpsys meminfo <pid>` from the test, the 8 decoded pages ~60 MB
of native heap already there before): Rust native heap 59920 → 106132 KB, TOTAL PSS 77022 →
146282 KB after all the reads.

So per page the Rust is ~1.7× slower than ONNX Runtime with nothing else running, yet faster in
the app (ONNX Runtime's 4 threads per run compete with the UI), and the app uses about half the
memory after OCR (PSS −45%, native heap −63%).

### APK size

`unzip -v`; native libraries are stored uncompressed, so their size in the APK is their size.

| | Kotlin 6.0.0 release (LFM2) | Rust release, LFM2 | Rust release, no LFM2 |
|---|---|---|---|
| APK | 380272910 | 340357229 (−39915681, −10.5%) | 98758686 |
| lib/arm64-v8a | 50825424 | 32647912 (−18177512) | 26890016 |
| lib/x86_64 | 62187552 | 40580656 (−21606896) | 34069880 |
| OCR engine, arm64-v8a | libonnxruntime.so 36307776 + libonnxruntime4j_jni.so 91808 | libhiroi_android.so 18222072 | 18222072 |
| OCR engine, x86_64 | libonnxruntime.so 44970176 + libonnxruntime4j_jni.so 88248 | libhiroi_android.so 23451528 | 23451528 |
| classes*.dex | 13989192 | 13864036 (ONNX Runtime's Java classes gone) | 13864036 |
| assets/lfm2 | 229310240 | 229310240 | — |

The other libraries (libdigitalink, libhiroi_llm, libhiroi_translation, CameraX's two) are the
same in both. A phone installing only its ABI (an app bundle) saves the arm64 difference, 18.2 MB.
Main has no Kotlin release without LFM2 to compare with; it would be the Kotlin LFM2 APK less
the same LFM2 model and llama.cpp, i.e. about 40 MB more than the Rust one without LFM2.

### Build

`./podman-build-apk.sh --quick --no-lfm2` with cargo's caches empty: cargo built the two targets
one after the other in 7 min 08 s and 7 min 40 s (now one cargo run for both, built side by side);
with nothing changed in rust/, cargo takes 0.5–0.6 s, a whole full build 152 s without LFM2 and
170 s with it (Gradle's cache warm). The build image's native stage grows by ~1 GB (rustup, Rust 1.100.1 with clippy,
rustfmt and the two Android targets' std, gcc for build scripts).
`cargo tree -p hiroi-android -e normal --prefix none --target aarch64-linux-android | sort -u | wc -l`:
152 crates (hiroi-core without `net`: tract, regex, serde…; jni 0.22.5 adds jni-sys and two proc-macro crates).

## Android stage 2: lookups, the results page, cards and imports through the Rust core

Release APKs with LFM2 from `./podman-build-apk.sh` in this worktree, stage 1's (named 6.0.0)
against stage 2's (6.5.0, with main's 6.4.1–6.5.0 ported); `unzip -v`.

| | stage 1 | stage 2 | change |
|---|---|---|---|
| APK | 340357229 | 365393793 | +25036564 (+7.4%) |
| libhiroi_android.so, arm64-v8a | 18222072 | 30251752 | +12029680 |
| libhiroi_android.so, x86_64 | 23451528 | 36374568 | +12923040 |
| classes*.dex | 13864036 | 13944372 | +80336 (the Kotlin core is still in the app) |

The library now has all of the core the sessions use (lookups, the results page, cards,
Yomitan's note data, the example sentences and corpus, dictionaries' import) besides OCR; the
Kotlin core's classes stay until stage 3, so the APK has both for now. A phone installing only its
ABI (an app bundle) gets the arm64 change, +12.0 MB.

On the emulator (as stage 1's; the example dictionary, debug APK without LFM2), as the app logs
them: a lookup in the overlay 3–24 ms (its search 1–7 ms), the first after the app started
117 ms; a word in a definition 8–19 ms; the search page 7–16 ms; importing the example dictionary
(44 terms) 19 ms. Not compared with the Kotlin path yet (What's left, item 5).

## Android stage 3 phase A: one copy of the dictionaries, history and comments

Release APKs with LFM2 from `./podman-build-apk.sh`, stage 2's against phase A's; `unzip -v`.

| | stage 2 | phase A | change |
|---|---|---|---|
| APK | 365393793 | 366114689 | +720896 (+0.2%) |
| libhiroi_android.so, arm64-v8a | 30251752 | 30581088 | +329336 |
| libhiroi_android.so, x86_64 | 36374568 | 36769120 | +394552 |
| classes*.dex | 13944372 | 13943764 | −608 |

The library gained the dictionary page's calls, collections, the history and comments' calls and
FieldPreview (which pulls in nothing new: the renderer and translator were there for cards and
lookups); the dex barely changes, as the Kotlin core's classes are still in the app (the app's own
Kotlin DictionaryDb/LookupHistory/WordComments wrappers went, the facades came).

On the emulator (quick no-LFM2 debug build, as the app logs them): importing the 44-term example
dictionary 21 ms; a collection of one such dictionary (49 KB, streamed through the Kotlin
InputStream in 1 MB pieces) 36 ms.

## Android stage 3 phase B: screen text and saved screens

Release APKs with LFM2, phase A's against phase B's; `unzip -v`.

| | phase A | phase B | change |
|---|---|---|---|
| APK | 366114689 | 366999425 | +884736 (+0.2%) |
| libhiroi_android.so, arm64-v8a | 30581088 | 30970872 | +389784 |
| libhiroi_android.so, x86_64 | 36769120 | 37250136 | +481016 |
| classes*.dex | 13943764 | 13961736 | +17972 |

The library gained the screen text reader, OCR's checks and grouping, saved screens' container,
comparison, reading order, words, edits and inpainting being reached (they were in core already,
unused by the app); the dex grew a little with RustScreen/BlockJson while the Kotlin core's
classes are still in it.

## Android stage 3 phase C: marks and the kanji page

Release APKs with LFM2, phase B's against phase C's; `unzip -v`.

| | phase B | phase C | change |
|---|---|---|---|
| APK | 366999425 | 368211841 | +1212416 (+0.3%) |
| libhiroi_android.so, arm64-v8a | 30970872 | 31531712 | +560840 |
| libhiroi_android.so, x86_64 | 37250136 | 37904864 | +654728 |
| classes*.dex | 13961736 | 13962488 | +752 |

The library gained the marks' sync, matcher and rules, and the kanji page with its lists (JLPT
levels, radicals); the Kotlin core's copies are still in the dex until phase F.

## Android stage 3 phase D: translation

Release APKs with LFM2, phase C's (with the review fixes) against phase D's; `unzip -v`.

| | phase C + fixes | phase D | change |
|---|---|---|---|
| APK | 368244609 | 368392065 | +147456 |
| libhiroi_android.so, arm64-v8a | — | 31609256 | (phase C: 31531712, +77544) |
| classes*.dex | — | 13970632 | (phase C: 13962488, +8144) |

## Android stage 3 phase E: the rest through JNI

Release APKs with LFM2, phase D's against phase E's; `unzip -v`.

| | phase D | phase E | change |
|---|---|---|---|
| APK | 368392065 | 368965505 | +573440 |
| libhiroi_android.so, arm64-v8a | 31609256 | 31854976 | +245720 |
| classes*.dex | 13970632 | 13993156 | +22524 |

The library gained the marker catalog, Yomitan exports, What's new, the search page's plan,
update checks, Tatoeba's file and flate2's gzip; the dex grew with RustSetup while the Kotlin
core's classes are still in it.

## Android stage 3 phase F: cut `:core`

Release APKs with LFM2, phase E's against phase F's; `unzip -v`.

| | phase E | phase F | change |
|---|---|---|---|
| APK | 368965505 | 364957452 | −4008053 (−1.1%) |
| libhiroi_android.so, arm64-v8a | 31854976 | 31854976 | 0 |
| classes*.dex | 13993156 | 12469960 | −1523196 |

The Kotlin core's classes left the dex, and its resources (the kanji lists, parts and strokes, the
deinflection rules, a few MB in the APK) left the APK: the Rust library has its own copies built in.


## The Rust port against main's Kotlin build (6.5.0)

Both are 6.5.0 with LFM2, built in full by `./podman-build-apk.sh` and signed with the same debug
key: **Kotlin** = main at 041c6c0 (the code the port started from) in a throwaway worktree, its
OCR on ONNX Runtime 1.32 and everything else on the Kotlin core; **Rust** = this branch after stage
3 (81dbc9b plus the two benchmark tests below), the whole core in `libhiroi_android.so`. Each was
installed over the other on the same emulator with the same data, each with its own test APK (the
benchmark tests are the same source in both, but for the two builds' class names); rounds took
turns between the builds, so other work on the host weighed on both alike.

**Emulator**: as stage 1's (private `build/emulator-rust.sh`, container `hiroi-emulator-rust`):
Android 15 `sdk_phone64_x86_64` (AE3A.240806.019, userdebug, `adb root`), emulator 37.3.10,
x86_64, 4 virtual CPUs, `-memory 2048` (MemTotal 2.5 GB), software rendering
(swiftshader_indirect), WebView 124.0.6367.219, screen 1080×2400; KVM on an AMD Ryzen 7 1700
(8 cores / 16 threads) whose swap was full and another session's cargo builds running (load 3–16).
Started with Jitendex (`01 [JA-EN] jitendex-yomitan (2026-08-11).zip`, 38.7 MB, 435448 terms),
imported on the computer by the Rust `import_dictionaries` example and copied in (78 MB `.hd`);
both builds looked up in that same file. APKs installed with `adb install -r` are only verified
(`dumpsys package dexopt`: `status=verify`), so the Kotlin runs on ART's JIT; a round after
`cmd package compile -m speed -f` (all of the dex compiled ahead) is given too.

### Headline

| | Kotlin | Rust | Rust / Kotlin |
|---|---|---|---|
| release APK | 380307494 | 364957452 | 0.96 (−15.3 MB) |
| lib/arm64-v8a (what a phone installs from a bundle) | 50825424 | 46280816 | 0.91 |
| import Jitendex (median of 3) | 24443 ms | 13338 ms | 0.55 |
| import the example dictionary (median of 3) | 66 ms | 15 ms | 0.23 |
| 28 lookups warm, lookUp → outcome on the main thread (medians summed) | 315 ms | 134 ms | 0.43 |
| the same, the app's own "Lookup took" (search + first part of the page; sum) | 1750 ms | 472 ms | 0.27 |
| the rest of the results made (the app's log; sum) | 2927 ms | 697 ms | 0.24 |
| first part shown in the page (medians summed) | 576 ms | 392 ms | 0.68 |
| whole page painted (medians summed) | 1966 ms | 1577 ms | 0.80 |
| first lookup in a new process (median of 5) | 282 ms | 74 ms | 0.26 |
| the same after `drop_caches` (median of 5) | 303 ms | 130 ms | 0.43 |
| OCR, 8 test pages without UI (medians summed) | 4804 ms | 8465 ms | 1.76 |
| OCR, an area (3 zooms) | 500 ms | 604 ms | 1.21 |
| RAM, overlay + 4 lookups + results page: TOTAL PSS (median of 3) | 609329 KB | 494538 KB | 0.81 |
| the same, Native Heap / Java Heap (PSS) | 256940 / 17388 KB | 152512 / 5152 KB | 0.59 / 0.30 |
| Linux deb / rpm / AppImage | 119 / 119 / 130 MB (JavaFX) | 32.9 / 34.3 / 125.6 MB | 0.28 / 0.29 / 0.97 |

### APK sizes

`unzip -lv` (native libraries and the dex are stored uncompressed in both, so their size in the
APK is their size).

| | Kotlin | Rust | Rust − Kotlin |
|---|---|---|---|
| release APK | 380307494 | 364957452 | −15350042 (−4.0%) |
| debug APK | 383936350 | 367996071 | −15940279 |
| debug test APK (with the benchmark tests) | 8718154 | 8717005 | |
| lib/arm64-v8a | 50825424 | 46280816 | −4544608 |
| lib/x86_64 | 62187552 | 55423176 | −6764376 |
| core/OCR engine, arm64-v8a | libonnxruntime.so 36307776 + libonnxruntime4j_jni.so 91808 | libhiroi_android.so 31854976 (OCR and the whole core) | −4544608 |
| core/OCR engine, x86_64 | libonnxruntime.so 44970176 + libonnxruntime4j_jni.so 88248 | libhiroi_android.so 38294048 | −6764376 |
| classes*.dex, release | 14021800 | 12469960 | −1551840 |
| classes*.dex, debug | 17344268 | 15209916 | −2134352 |
| the Kotlin core's resources (`io/…`: kanji lists, parts, strokes, deinflection rules), compressed | 2483161 | — (in the library) | −2483161 |
| assets/lfm2, assets/ocr, res | same | same | 0 |

The other libraries (libdigitalink, libhiroi_llm, libhiroi_translation, CameraX's two) are the
same in both. So the Rust library holding all of the core is still smaller than ONNX Runtime alone.

### Dictionary import (ImportBenchmarkTest)

`app/src/androidTest/.../ImportBenchmarkTest.kt` (kept on this branch; the same in Kotlin with
`DictionaryDb` for `RustDictionaries`): each zip pushed to `/data/local/tmp`, read through the
shell into the app's cache with " (benchmark)" added to its title (so it imports beside the same
dictionary; not timed), then imported 3 times by the app's own import (MainActivity's
`dictionaries.import(zip)` without the copy of the picked file), deleted after each.

```
emulator.sh adb shell am instrument -w -e class io.github.kvth.hiroi.ImportBenchmarkTest#timesImports \
  -e zips /data/local/tmp/example.zip,/data/local/tmp/jitendex.zip -e runs 3 \
  io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
```

| | Kotlin | Rust | Rust / Kotlin |
|---|---|---|---|
| Jitendex, 3 runs | 24443, 24026, 33681 ms | 13588, 13338, 13002 ms | 0.55 (medians) |
| example dictionary (44 terms), 3 runs | 66, 56, 66 ms | 28, 15, 14 ms | 0.23 |
| PSS / Native Heap of the test's process after the imports | 87442 / 5236 KB (Dalvik 41506) | 45679 / 19000 KB (Dalvik 1316) | 0.52 |

(The computer's import of the same Jitendex: 7.0 s, Rust, release, x86_64.) **The two builds read
each other's dictionaries**: they share the format (`files/dictionaries.json` + one `.hd` file per
dictionary). `#checksDictionary` with `-e title` looks words up in that dictionary only: the
Kotlin-imported Jitendex (benchmark) read by the Rust build gave 食べさせられた → 食べる,
日本語 → 日本語, 勉強しています → 勉強, as did the Rust-imported one read by the Kotlin build; each
deleted it again (`-e delete true`). The Rust-imported `.hd` was 78093062 bytes, the computer's
78093091 (a longer title).

### Lookups and the results page (LookupBenchmarkTest)

`app/src/androidTest/.../LookupBenchmarkTest.kt` (kept on this branch; the same in Kotlin with
`Lookup` for `LookupOutcome`): an activity of the app (SavedScreensActivity) is started, a
`DictionaryLookup` made on it (as the overlay and the search page make theirs; without the word in
short, which the Kotlin overlay makes apart) and its WebView laid over the activity so it paints.
The results page's `showResults`, and the rest's `addStyles … applyTab`, are wrapped to note when
they ran (`Date.now()`, the clock `System.currentTimeMillis()` reads), each then two animation
frames for its paint. Each query: `lookUp(text, offset)` called on the main thread → the outcome
there (then `show(found)`) → first part in the page → painted → the rest in the page → painted (a
rest is waited for 2.5 s; the queries without one were the same in both and agree with the app's
"The rest of the results took" lines). 28 queries: Help's example sentences at 16 of their words
(conjugated: 教えてもらいました, 使ってみた, 変えなかった, 届かなかった, 勉強しています,
食べさせられた), a 69-character paragraph (吾輩は猫である…) at 7 words, 食べさせられた alone, and
する, の, 日, 生 (many results, pages up to 536 KB). The first lookup of the process is "cold";
then the 28 five times, median per query ("warm"). Every query found the same first term in both.

```
emulator.sh adb shell am instrument -w -e class io.github.kvth.hiroi.LookupBenchmarkTest -e runs 5 \
  io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
# cold only: -e runs 0, after am force-stop (and for the second row: echo 3 > /proc/sys/vm/drop_caches)
```

Warm, medians summed over the 28 queries (ms):

| | lookUp → outcome | → first part shown | → painted | → rest shown | → rest painted |
|---|---|---|---|---|---|
| Kotlin, round 1 | 326 | 587 | 1318 | 1208 | 1934 |
| Kotlin, round 2 | 315 | 576 | 1293 | 1265 | 1966 |
| Kotlin, compiled (`speed`) | 315 | 575 | 1337 | 1296 | 2016 |
| Rust, round 2 | 134 | 392 | 1268 | 752 | 1577 |
| Rust, compiled (`speed`) | 129 | 382 | 1332 | 745 | 1554 |

(Rust's round 1 had the example dictionary (benchmark) left beside Jitendex from an import and is
left out: 140 / 400 / 1423 / 842 / 1828.) The app's own log over a whole run (141 lookups, the
first left out): Kotlin "Lookup took" 1750 ms of which search 748, the rest of the results 2927 ms;
Rust 472 ms, search 116, rest 697 ms (round 2s). Compiling the Kotlin ahead changed nothing: after
five rounds its JIT has the lookup's code compiled anyway.

Per query, round 2 (lookUp → outcome / → first part shown / → whole page painted, ms):

| query (at) | Kotlin | Rust |
|---|---|---|
| 昨日 | 9 / 16 / 42 | 3 / 13 / 42 |
| 友達 | 10 / 15 / 45 | 3 / 9 / 40 |
| 新しい | 10 / 14 / 65 | 3 / 7 / 51 |
| 教えてもらいました | 8 / 17 / 44 | 4 / 15 / 46 |
| 早速 | 8 / 20 / 46 | 4 / 8 / 32 |
| 使ってみた | 8 / 16 / 46 | 8 / 16 / 42 |
| 設定 | 14 / 22 / 40 | 3 / 12 / 29 |
| 変えなかった | 14 / 26 / 62 | 7 / 22 / 56 |
| 届かなかった | 14 / 27 / 54 | 6 / 15 / 39 |
| 毎日 | 10 / 18 / 39 | 4 / 11 / 28 |
| 日本語 | 11 / 15 / 123 | 4 / 11 / 92 |
| 勉強しています | 13 / 22 / 40 | 4 / 18 / 37 |
| 子供 (→ 子供の頃) | 15 / 22 / 125 | 6 / 13 / 94 |
| 頃 | 13 / 21 / 64 | 7 / 25 / 68 |
| 野菜 | 8 / 14 / 53 | 3 / 9 / 38 |
| 食べさせられた (in the sentence) | 10 / 19 / 65 | 6 / 15 / 60 |
| 吾輩 | 8 / 19 / 149 | 4 / 10 / 110 |
| 名前 | 6 / 16 / 44 | 3 / 11 / 36 |
| 生れた | 9 / 18 / 201 | 5 / 14 / 134 |
| 見当 (→ 見当がつく) | 14 / 32 / 71 | 4 / 16 / 53 |
| 薄暗い | 9 / 14 / 48 | 4 / 11 / 45 |
| 泣いていた | 10 / 19 / 42 | 4 / 12 / 29 |
| 記憶している | 18 / 29 / 62 | 8 / 19 / 57 |
| 食べさせられた (alone) | 15 / 31 / 87 | 6 / 21 / 67 |
| する | 19 / 30 / 214 | 6 / 18 / 143 |
| の | 12 / 22 / 56 | 4 / 15 / 54 |
| 日 | 10 / 27 / 76 | 4 / 13 / 64 |
| 生 | 10 / 15 / 85 | 7 / 13 / 86 |

Cold: the first lookup (昨日 in the first sentence) after `am force-stop`, 5 runs each (ms):

| | DictionaryLookup made | lookUp → outcome | → shown | → painted |
|---|---|---|---|---|
| Kotlin, page cache warm | 216 | 282 (259–326) | 292 | 363 |
| Kotlin, after `drop_caches` | 312 | 303 (262–370) | 317 | 448 |
| Kotlin, compiled (`speed`) | 241 | 266 (261–316) | 282 | 341 |
| Rust, page cache warm | 238 | 74 (67–87) | 81 | 142 |
| Rust, after `drop_caches` | 338 | 130 (91–462) | 138 | 295 |
| Rust, compiled (`speed`) | 224 | 88 (71–137) | 95 | 151 |

So the lookup itself is 2–4× faster in Rust (the search ~6×, the rest of a long page ~4×), and the
first lookup of a fresh process ~4× (the Kotlin's cold cost isn't its JIT: compiled ahead it's
the same). What the user sees is closer: the WebView's parsing and software painting on the
emulator take most of the time once the results are made (whole page painted 0.80×).

### OCR (OcrBenchmarkTest)

Stage 1's test (same source in both test APKs), run once per build with the rounds above. The
test pages are now p1–p9 (testdata gained p9); the 8-page sum is stage 1's set.

| | Kotlin + ONNX Runtime | Rust + tract | Rust / Kotlin |
|---|---|---|---|
| models loaded (HiroiOcr's log) | 507 | 1045 | 2.1× |
| p1's first read, models loaded (cold) | 2258 | 3289 | 1.46× |
| p1 1080×2010, 10 lines | 1188 (919–1597) | 1931 | 1.63× |
| p2 1080×2010, 11 lines | 721 | 1254 | 1.74× |
| p3 1080×2010, 8 lines | 337 | 621 | 1.84× |
| p4 1080×2010, 6 lines | 488 | 912 | 1.87× |
| p5 1080×2010, 9 lines | 432 | 773 | 1.79× |
| p6 1080×1138, 11 lines | 731 | 1282 | 1.75× |
| p7 1080×860, 3 lines | 388 | 845 | 2.18× |
| p8 1080×1520, 17 lines | 519 | 847 | 1.63× |
| **8 pages, medians summed** | **4804** | **8465** | **1.76×** |
| p9 1080×1178, 11 lines | 1014 | 1542 | 1.52× |
| area of p1 (3 zooms, 5 runs) | 500 (486–518) | 604 (560–784) | **1.21×** |
| test process after all reads: TOTAL PSS / Native Heap | 473887 / 413597 KB | 185122 / 143985 KB | 0.39 / 0.35 |

The 87 lines read (9 pages and the area) are the same, character for character. Whole pages stand
where stage 1 left them (1.74× then); area reads went from 2.95× to 1.21× with the zooms read at
once and the screen's detector plan kept (PROGRESS.md, the 5cc7d8b sync).

### RAM in the app

Hiroi force-stopped, accessibility service and assistant role set again, MainActivity at Help's
example sentences (`--es page try`), the overlay opened (KEYCODE_ASSIST), taps on 友達, 日本語 and
食べさせられた (its べ, as placed), a tap on the word in short to pull the results page up, then
`dumpsys meminfo io.github.kvth.hiroi` 6 s after and again 5 s later; 3 rounds per build. LFM2's
background translation of the screen's sentences was running in both (the round button's ring),
which maps LFM2's 230 MB from the APK (`.apk mmap` ~290 MB with the OCR models in both).

| | Kotlin | Rust | Rust / Kotlin |
|---|---|---|---|
| TOTAL PSS, 6 s after | 634574, 613388, 622819 KB | 509632, 508777, 508520 KB | 0.82 |
| TOTAL PSS, 11 s after | 610186, 607376, 609329 KB | 494778, 494538, 494405 KB | 0.81 |
| Native Heap (PSS), 11 s after | 256940, 256620, 257260 KB | 152512, 152672, 152408 KB | 0.59 |
| Java Heap (PSS), 11 s after | 16932, 17400, 17388 KB | 5144, 5152, 5160 KB | 0.30 |
| TOTAL RSS, 11 s after | 784284, 781248, 783240 KB | 668940, 668788, 668580 KB | 0.85 |
| TOTAL PSS less `.apk mmap` (one more dump) | 317709 KB | 200228 KB | 0.63 |

The lookup benchmark's own process (activity + one DictionaryLookup with its results page, after
its 141 lookups; no OCR, no LFM2): Kotlin TOTAL PSS 165086 KB (Native Heap 29631, Dalvik 37782),
Rust 147382 KB (Native Heap 38004, Dalvik 4250): 0.89, the Rust core's heap being native.

### Desktop

Packages: the Rust ones of 6.4.0 in `build/linux` (PROGRESS.md's Apps row; built from this branch
before 6.4.1–6.5.0 were ported, which changed the desktop little: the overlay's word in short)
against the JavaFX/jpackage ones as recorded in the desktop README (`hiroi-desktop/README.md`,
"Sizes"). (HANDOFF.md had the JavaFX ones as AppImage 125 MB, deb/rpm 114 MB; the README's
figures are 130 and 119 MB; 125.6 MB is the Rust AppImage.)

| | JavaFX (Kotlin) | Rust | Rust / JavaFX |
|---|---|---|---|
| deb | 119 MB | 32909300 (32.9 MB) | 0.28 |
| rpm | 119 MB | 34350783 (34.3 MB) | 0.29 |
| installed | 210 MB | 72 MB (binary 53.7 MB + OCR models 21 MB) | 0.34 |
| AppImage | 130 MB | 125557240 (125.6 MB, bundles GTK 4.8 and WebKitGTK 2.50.6) | 0.97 |

Startup and memory: the 6.4.0 AppImage (extracted, `AppRun --self-test DIR testdata/ocr/p1.png`)
in the desktop container (Debian 12 image, Weston headless, `GSK_RENDERER=cairo
WEBKIT_DISABLE_DMABUF_RENDERER=1`, Mesa llvmpipe, no GPU), Jitendex imported by the self-test
first; 3 runs:

| | runs | median |
|---|---|---|
| import Jitendex | 6.8, 7.0, 7.1 s | 7.0 s |
| exec → main | 87, 86, 76 ms | 86 ms |
| window's page loaded / painted | 252.7 / 268.8, 246.2 / 247.6, 254.0 / 272.3 ms | 252.7 / 268.8 ms |
| search 食べた → results painted | 231.3, 210.7, 171.6 ms | 210.7 ms |
| overlay: OCR of p1 (warm), click → results painted | 988 ms, 175 ms (run 2) | |
| PSS of Hiroi / of all 13 processes (with 11 WebKit web processes) after the overlay | 392.0 / 956.4, 383.9 / 944.0, 438.5 / 1002.6 MB | 392.0 / 956.4 MB |
| RSS of Hiroi / all | 491.7 / 2411.0, 483.2 / 2402.2, 538.3 / 2462.4 MB | |

No startup time or memory of the JavaFX desktop was ever recorded (git history of main's README,
`desktop/` and the Rust README has only package sizes), and running it would need a desktop
session, so the desktop has the Rust numbers alone.

### Not measured

- A real phone (arm64): everything above is the x86_64 emulator without AVX2/FMA, which handicaps
  tract (HANDOFF.md's item 7).
- The search page, the kanji page, cards (Anki) and audio: the lookup benchmark covers the
  DictionaryLookup path both the overlay and the search page use, without the word in short.
- Memory at its peak during an import (only after it), and with other dictionaries than Jitendex.
- Kotlin's import under the same JIT state as a user's phone (ART's profile-guided compile): the
  import ran once per process, interpreted/JIT; the lookups show compiling ahead made no
  difference there.
- The JavaFX desktop's startup and memory (above).

## OCR back on ONNX Runtime (the Android app)

The user's decision after the table above (tract 1.76× ONNX Runtime on pages): the app's Rust core
runs the models with ONNX Runtime again, through core's `ort` feature (`ort` 2.0.0-rc.15,
load-dynamic) over the libonnxruntime.so of onnxruntime-android 1.32.0, the same library main's
Kotlin app had, with its session options (intra-op threads min(cores, 4), one session per model,
lines read one after another). The Linux app stays on tract; `./podman-build-apk.sh --tract`
builds the app with tract, for the phone.

**Builds**: **Rust + ORT** = this branch at 9d6f8d3, `./podman-build-apk.sh` (LFM2, unit tests),
its release APK; **Rust + tract** = the release APK built just before (47fe2e9 plus the HTTP change,
the same OCR code on tract), kept aside; the test APK of 9d6f8d3 ran against both. **Kotlin +
ORT** = the numbers of "The Rust port against main's Kotlin build" (main at 041c6c0, not rebuilt).
Same emulator as there (`build/emulator-rust.sh`, example dictionary). Host: the Ryzen 7 1700 with
its swap full (8 of 8 GB) and other sessions' work running, load 1.6–4.

**Method**: OcrBenchmarkTest, three rounds taking turns (ORT, tract, ORT, tract, ORT, tract), each
after `adb install -r` of that release APK and `am force-stop`; each page read 5 times, its median
taken; the table has the median of the three rounds' medians (and the three, for the sums).

| | Kotlin + ORT | Rust + ORT | Rust + tract | Rust ORT / Kotlin | tract / Rust ORT |
|---|---|---|---|---|---|
| models loaded (HiroiOcr's log) | 507 | 328 (328, 324, 351) | 664 | 0.65 | 2.02 |
| p1's first read, models loaded (cold) | 2258 | 1204 (1808, 1121, 1204) | 2272 | 0.53 | 1.89 |
| p1 1080×2010, 10 lines | 1188 | 815 | 1452 | 0.69 | 1.78 |
| p2 1080×2010, 11 lines | 721 | 635 | 1247 | 0.88 | 1.96 |
| p3 1080×2010, 8 lines | 337 | 288 | 615 | 0.85 | 2.14 |
| p4 1080×2010, 6 lines | 488 | 435 | 914 | 0.89 | 2.10 |
| p5 1080×2010, 9 lines | 432 | 375 | 778 | 0.87 | 2.07 |
| p6 1080×1138, 11 lines | 731 | 632 | 1268 | 0.86 | 2.01 |
| p7 1080×860, 3 lines | 388 | 352 | 858 | 0.91 | 2.44 |
| p8 1080×1520, 17 lines | 519 | 421 | 850 | 0.81 | 2.02 |
| **8 pages, medians summed** | **4804** | **3912** (3892, 3912, 4068) | **7984** (7984, 7943, 8007) | **0.81** | **2.04** |
| p9 1080×1178, 11 lines | 1014 | 841 | 1557 | 0.83 | 1.85 |
| area of p1 (3 zooms, 5 runs) | 500 | 439 (426, 439, 463) | 605 (605, 576, 610) | 0.88 | 1.38 |
| test process after all reads: TOTAL PSS / Native Heap (KB) | 473887 / 413597 | 464387 / 411800 | 187375 / 145000 | 0.98 / 1.00 | 0.40 / 0.35 |

The text read is the same in all six rounds and as the tract and Kotlin runs before: the 87 lines
of p1–p9 and the area, character for character (`diff` of the logged lines). So with the same
ONNX Runtime and settings the Rust is faster than main's Kotlin on every page (0.81× for the 8
pages, 0.88× the area): the models' time is ONNX Runtime's in both, the rest (pixels into tensors,
the detector's boxes, decoding, the looks) is the Rust's. tract stands at 2.04× of it here (the
earlier 1.76× was against the Kotlin's slower total). ONNX Runtime keeps its memory arenas: the
test process holds ~410 MB of native heap after the reads, as the Kotlin's did, against tract's
~145 MB. In the app (the overlay over Help's example sentences, debug APK) OCR took 10.4 s for the
first screen with LFM2's background translation starting beside it, 5.1 s the next time; an area
read by hand 539 ms.

APK sizes (`unzip -lv`, release):

| | Kotlin (6.5.0) | Rust + tract | Rust + ORT | ORT − tract | ORT − Kotlin |
|---|---|---|---|---|---|
| release APK | 380307494 | 365006604 | 406589347 | +41582743 | +26281853 |
| lib/arm64-v8a | 50825424 | 46308864 | 65318288 | +19009424 | +14492864 |
| lib/x86_64 | 62187552 | 55458520 | 78000968 | +22542448 | +15813416 |
| libhiroi_android.so, arm64-v8a / x86_64 | — | 31883024 / 38329392 | 14584672 / 15901664 | −17298352 / −22427728 | |
| libonnxruntime.so, arm64-v8a / x86_64 | 36307776 / 44970176 | — | 36307776 / 44970176 | | 0 |
| libonnxruntime4j_jni.so and ONNX Runtime's Java classes | in | — | — (only the library is taken from the AAR) | | |

So tract in the library is 17.3 MB on arm64 against ONNX Runtime's 36.3 MB; the phone's install
(arm64 only) grows by 19.0 MB against the tract build and by 14.5 MB against main's Kotlin build
(libhiroi_android.so holds the whole core, which the Kotlin build had in its dex and resources).

## mimalloc and ONNX Runtime's memory on Android

After OCR the app kept ~410 MB of native heap: ONNX Runtime's CPU memory arena, which grows to the
largest run's needs and keeps it, and its memory patterns (a block planned per input size, kept in
the arena). And the Rust allocated through Android's own allocator (scudo). Now:

- **ONNX Runtime** (`ocr/engines.rs`, `OrtModel`): memory patterns off for both models, and the
  detector's runs end with `memory.enable_memory_arena_shrinkage` = `cpu:0` (`OrtModel::shrinking_after_runs`),
  which gives the arena's free parts back after each page. The arena itself stays on.
- **mimalloc** 3.7.3 (the `mimalloc` crate, its C built by the NDK's clang through cc, secure mode off)
  is libhiroi_android.so's global allocator, and `mi_collect(true)` runs after a dictionary's import
  and after each OCR read (`release_memory` in hiroi-android's lib.rs): without it mimalloc kept the
  memory those jobs freed for their thread (80 MB after importing Jitendex). ONNX Runtime and the
  C++ libraries keep the system's allocator. libhiroi_android.so grows by 548 KB (arm64).

**Builds** (all `./podman-build-apk.sh --benchmark`, LFM2, 6.9.0 on main at b65450a plus this work):
**A** = before (main's code, with a switch for the ONNX Runtime settings below read from the test's
arguments), **B** = A plus mimalloc (without `mi_collect`), **C** = the ONNX Runtime settings chosen
plus mimalloc, **D** = C plus `mi_collect` (with a switch to leave it out), the code as it is now.
Each APK contains its own checkout's Rust: A and B's switches only exist in this code, B has
mimalloc's symbols and A none, C and D compiled hiroi-core and hiroi-android themselves.
Emulator as before (`build/emulator-rust.sh`, 4 cores, `-memory 2048`, Jitendex imported), the host
loaded by other sessions' builds (load 5–20, swap full): rounds take turns between the builds, and
rounds the host disturbed (a load spike, one build 30–80% slower in that round only) are left out
of the medians where noted. The 141 lines read (p1–p12 and the area) were the same in every run,
character for character (md5 of the logged lines).

### ONNX Runtime's settings (OcrBenchmarkTest, build A)

Each page read 5 times, its median; per setting the median of three rounds (ms; memory of the test
process after all reads, `dumpsys meminfo`, KB). p1–p8 is the old 8-page sum (the test now reads
p1–p12).

| setting | p1–p8 | p9 | area | first read, cold | TOTAL PSS | Native Heap |
|---|---|---|---|---|---|---|
| default (arena, memory patterns) | 3901 (3901, 3860, 4030) | 842 | 449 | 1155 | 488186 | 436284 |
| memory patterns off | 3848 (3842, 3898, 3848) | 838 | 441 | 1106 | 345538 | 293557 |
| arena off | 4116 (4116, 5611, 4053) | 899 | 455 | 1932 | 180033 | 129029 |
| arena and memory patterns off | 5903 (5920, 5903, 5716) | 1115 | 714 | 1919 | 188291 | 136433 |
| arena shrunk after every run | 4028 (4102, 4006, 4028) | 886 | 457 | 1139 | 192251 | 140961 |
| patterns off, shrunk after every run | 4046 (4047, 4045, 4046) | 888 | 457 | 1151 | 204063 | 151761 |

A second set, the same rounds taking turns:

| setting | p1–p8 | p9 | area | first read, cold | TOTAL PSS | Native Heap |
|---|---|---|---|---|---|---|
| default | 3844 (3893, 3844, 3795) | 845 | 437 | 1086 | 487387 | 436269 |
| shrunk after the detector's runs | 3947 (3947, 3927, 3951) | 858 | 451 | 1114 | 235479 | 183929 |
| **patterns off, shrunk after the detector's runs** | **3896 (3887, 3896, 3955)** | **863** | **453** | **1109** | **217648** | **166293** |
| shrunk after every run | 4018 (4054, 4018, 4007) | 874 | 460 | 1141 | 192320 | 140749 |

So memory patterns cost ~140 MB and gain nothing here (the recognizer's input changes width with
every line, so its patterns are rarely reused). Without the arena the cold first read takes 1.7× as
long and pages 5% more (with patterns off too, 1.5×: every tensor a malloc). Shrinking after every
run gives back the most but costs 3–5% (a shrink after each line); after the detector's runs only,
with patterns off, it keeps 166 MB of native heap instead of 436 MB (0.38) at +1.4% on the pages,
+2% on p9 and +4% on the area: the setting chosen. (On the computer, glibc, the same order: RSS after the
8 pages 465 MB default, 321 MB patterns off, 182 MB shrunk after every run.)

### mimalloc: imports and lookups (A against B, three rounds taking turns)

ImportBenchmarkTest (example dictionary and Jitendex, 3 imports each, medians) and LookupBenchmarkTest
(`-e runs 5`, the 28 queries' medians summed), as in "The Rust port against main's Kotlin build":

| | A (scudo) | B (mimalloc) | B / A |
|---|---|---|---|
| import Jitendex | 13231 (13231, 13511, 13147) | 9310 (9282, 9394, 9310) | 0.70 |
| import the example dictionary | 21 (21, 14, 32) | 12 (12, 13, 12) | 0.57 |
| 28 lookups warm, lookUp → outcome | 126 (171, 126, 120) | 101 (101, 101, 96) | 0.80 |
| → first part shown | 382 | 346 | 0.91 |
| → whole page painted | 1298 | 1291 | 0.99 |
| → rest shown / painted | 732 / 1537 | 678 / 1451 | 0.93 / 0.94 |
| first lookup in a new process (lookUp → outcome) | 64 (64, 64, 86) | 53 (46, 53, 64) | 0.83 |
| import test's process after: TOTAL PSS | 48229 KB (Native Heap 24517) | 127159 KB (Native Heap 2599) | 2.64 |
| lookup test's process after: TOTAL PSS | 141501 KB (Native Heap 37453) | 162622 KB (Native Heap 15732) | 1.15 |

mimalloc's memory isn't "Native Heap" in `dumpsys meminfo` but "Unknown" (its own mappings). What
B kept after the imports was memory freed but held by the importing thread: mimalloc's options
didn't give it back (`MIMALLOC_PURGE_DELAY=0`: 121 MB; `ARENA_EAGER_COMMIT=0`: 115 MB; either with
`PURGE_DELAY=0` or `PAGE_FULL_RETAIN=0` too: 106–107 MB and imports 2.5× slower), `mi_collect(true)` at the end of the import did (build D,
alternating with the switch off, two rounds each):

| | D, mi_collect after the import | D without it (as B) | A |
|---|---|---|---|
| import Jitendex | 9238, 9152 | 9153, 9137 | 13231 |
| import test's process after: TOTAL PSS | 34889, 35027 KB | 119479, 137150 KB | 48229 KB |

The lookups' +21 MB stays (lookups run on the runtime's threads and are many and small; not
collected after each).

### The result for OCR (OcrBenchmarkTest)

A (before) against C (the settings chosen and mimalloc), three rounds taking turns; then D's
`mi_collect` after each read against D without it (= C), rounds taking turns, the three the host
didn't disturb:

| | A | C | C / A | D, mi_collect | D without | collect / without |
|---|---|---|---|---|---|---|
| models loaded | 307 (909, 307, 299) | 312 | 1.02 | 343 | 313, 334 | |
| first page read, cold | 1127 (2899, 1127, 1061) | 1074 | 0.95 | 1120 | 1108, 1126 | |
| **p1–p8, medians summed** | **3855 (4999, 3855, 3781)** | **3710 (3770, 3710, 3673)** | **0.96** | **3885 (3867, 3918, 3885)** | **3985, 3919** | **0.99** |
| p9 | 824 | 802 | 0.97 | 849 | 821, 824 | 1.03 |
| area of p1 (3 zooms) | 439 | 435 | 0.99 | 446 | 436, 437 | 1.02 |
| test process after the reads: TOTAL PSS | 489290 KB | 256366 KB | 0.52 | 217106 KB | 256587, 255804 KB | 0.85 |
| Native Heap | 436226 KB | 162827 KB | 0.37 | 162809 KB | 162890 KB | |

So OCR keeps 0.44 of the memory it did (TOTAL PSS 489 → 217 MB, the 8 decoded test pages, ~60 MB,
included) at the same speed: mimalloc's few percent gained on the pages make up for the shrinking.

### In the app: Open a picture

As in stage 1's "OCR in the app": Hiroi force-stopped, `am start -a io.github.kvth.hiroi.action.PICK_PICTURE
--ez translate false -n io.github.kvth.hiroi/.CameraActivity`, p1.png picked, `dumpsys meminfo
io.github.kvth.hiroi` 5 s after the overlay's "OCR took"; then twice more without force-stopping.
Release APKs A and D, four rounds each taking turns.

| | A | D | D / A |
|---|---|---|---|
| TOTAL PSS after the first (cold) | 299532, 275061, 298972, 298817 KB | 240940, 239474, 241120, 242189 KB | 0.81 |
| TOTAL PSS after the 2nd and 3rd | 367642–370882 KB | 253766–255684 KB | 0.69 |
| Native Heap after the 2nd and 3rd | 258898–261863 KB | 127676–128126 KB | 0.49 |
| Unknown (mimalloc's) after the 2nd and 3rd | ~5200 KB | ~22600 KB | |
| OCR took (in the app, all 12) | median 4016 ms (3304–4730) | median 4498 ms (3094–6012) | 1.12 |

In the app OCR competes with the UI's software rendering for the 4 cores, and the times scatter
widely (the same build 3.1–6.0 s); the test without UI above is the one to go by for speed.

### The APK build: a target directory per checkout, and sccache tried

Every checkout's build had the same cargo target directory (the cache mount `/root/cargo-target`),
with its sources at the same path (`/app`). Cargo tells changed files by their times, so a checkout
whose files were older than what another had compiled there took the other's hiroi-core. Now each
checkout has its own directory in the mount (`CARGO_TARGET_ID`, a hash of its path, from
podman-build-apk.sh), and one not used for 30 days is removed. (The builds measured above are each from this checkout's code: A and B's switches exist
only here, B has mimalloc's symbols and A none, C and D compiled hiroi-core and hiroi-android
themselves.)

sccache 0.23.0 was tried (pinned by its SHA-256, kept in a cache mount): `--quick` builds with
LFM2, one at a time, the host otherwise quiet (load 0.3–9), seconds for the whole script, cargo's
own time from the log:

| | whole build | cargo |
|---|---|---|
| without sccache, new target directory | 572 s | 3 min 35 s |
| without sccache, nothing changed | 352 s | 0.3 s |
| without sccache, one line changed in hiroi-core | 560 s | 3 min 21 s (hiroi-core, hiroi-android) |
| sccache, new target directory, its cache empty for these paths | 579 s, 605 s | 3 min 37 s, 3 min 38 s |
| sccache, new target directory, the cache filled by the build before | 570 s, 608 s, 644 s | 3 min 38 s, 3 min 44 s, 3 min 45 s |

sccache ran without an error in every build (8 with it), and turning it on or off didn't make cargo
compile anything again. But with the cache filled by the same crates it found none of the 117 Rust
crates again (0% hits, the C of mimalloc's crate 2 of 2): first because each target directory's
path differs (also with `SCCACHE_BASEDIRS` set to it), and still with the same `/root/target` for
all (through a link), for a reason not found. Where it could help at most, a one-line change costs the same with
or without it: hiroi-core and the fat-LTO link of libhiroi_android.so, which sccache can't cache
(cdylib). So it was taken out again.

## Desktop: ONNX Runtime, mimalloc, LFM2 for x86-64-v3, the dist profile

What changed in hiroi-desktop (PROGRESS.md's Apps row): OCR's models run by ONNX Runtime 1.32.0
(Microsoft's Linux library, in the packages) instead of tract; mimalloc 3.7.3 as the global
allocator, with `mi_collect` after imports and OCR; llama.cpp's ggml CPU backend for x86-64 with
AVX and F16C and again for x86-64-v3, chosen as LFM2 starts; the packages built with the new
`dist` profile (fat LTO, one codegen unit, stripped, the old `release`), `release` now thin LTO
with 16 codegen units.

Setup: Ryzen 7 1700 (8 cores, 16 threads, AVX2/FMA), the desktop container (Debian 12, Weston
headless, `GSK_RENDERER=cairo WEBKIT_DISABLE_DMABUF_RENDERER=1`, Mesa llvmpipe), host load 2–5
(other sessions idle, swap full), Jitendex imported by each run into an empty data folder, LFM2's
model beside the binary (so LFM2 translates the overlay's blocks in the background, as in the
packages). Builds compared run in turns, 3 runs each, medians. *Before* is main at d9c7fd1 (tract,
glibc's malloc, fat LTO), *after* this change's `dist` build.

### Self-test (`desktop-self-test.sh`)

| | before | after | after / before |
|---|---|---|---|
| import Jitendex | 6.7 s | 6.4 s | 0.96 |
| OCR models loaded | 430 ms | 210 ms | 0.49 |
| p1 read (1080×2010, the first read at that size) | 978 ms | 628 ms | 0.64 |
| the example sentences read (1600×1000) | 782 ms | 440 ms | 0.56 |
| drag around p1's title → read again and looked up | 583 ms | 412 ms | 0.71 |
| search 食べた → results painted | 227 ms | 194 ms | 0.85 |
| click on 喫 → results painted | 179 ms | 174 ms | 0.97 |
| the run's 35 lookups, their own times summed | 156 ms | 130 ms | 0.83 |
| window's page loaded / exec → main | 272 / 73 ms | 273 / 74 ms | 1.00 |
| Hiroi's PSS / RSS after the overlay | 781 / 880 MB | 868 / 966 MB | 1.11 |
| PSS of all 13 processes | 1340 MB | 1426 MB | 1.06 |
| binary | 53.9 MB | 33.7 MB | 0.63 |

The memory added is ONNX Runtime's (its arena and per-shape buffers; tract's plans were smaller,
as on the phone: MEASUREMENTS.md's "OCR back on ONNX Runtime", native heap 412 against 145 MB).
The Android track's OrtModel options (memory patterns off, the arena shrunk after the detector's
runs) apply to the desktop as well once merged.

OCR alone on the host (core's models through `OrtModel` and `TractModel`, p1..p8 read 3 times after
a first round, the middle sum; a throwaway example, thin-LTO release, load ~8): tract with 4
workers 8.1 s, ONNX Runtime one session of 4 threads 3.5–3.9 s, 2 sessions × 2 threads with 2
workers 2.9–3.8 s, 8 threads 4.0 s, 4 sessions × 1 thread 3.8 s: within the noise of each other,
so the desktop keeps the phone's setting (one session, the cores up to 4).

### The allocator alone (thin-LTO release builds with ONNX Runtime, otherwise the same)

| | glibc's malloc | mimalloc | mimalloc + `mi_collect` |
|---|---|---|---|
| import Jitendex | 7.0 s | 6.6 s | 6.5 s |
| p1 read | 658 ms | 695 ms | 685 ms |
| the example sentences read | 444 ms | 443 ms | 423 ms |
| search → painted / click → painted | 199 / 170 ms | 190 / 163 ms | 198 / 181 ms |
| Hiroi's PSS after the overlay | 906 MB | 899 MB | 859 MB |

mimalloc's gain is the import's (~6%); the rest is within the noise. Without `mi_collect` it keeps
what the import and OCR freed for their threads, as on the phone; with it Hiroi's PSS is 40 MB
lower, for no time measured.

### LFM2 (crates/hiroi-translation's `translate` example, dist builds, 11 sentences, after the first)

| | AVX + F16C (before) | x86-64-v3 | v3 / before |
|---|---|---|---|
| a sentence, 8 threads (the app's here) | 255 ms | 237 ms | 0.93 |
| a sentence, 4 threads | 325 ms | 296 ms | 0.91 |
| loaded | 0.21 s | 0.37 s | 1.8 (ggml repacks the weights for AVX2) |
| the example's binary | 7.0 MB | 8.3 MB | +1.2 MB |

Three rounds each, in turns with the same binary run with `HIROI_GGML_CPU=base` (as fast as the
build without the second copy: 254–265 ms). The translations are the same but for one word in one
sentence; `lfm2_translates_several_at_once_as_alone` passes with either copy.

### Build times, from clean (host load 2–7)

| | release (thin LTO, 16 units) | dist (fat LTO, 1 unit) | before (fat LTO, tract) |
|---|---|---|---|
| hiroi-core (the library, host) | 95 s | 207 s | |
| hiroi-android (host target, `--target x86_64-unknown-linux-gnu`) | 53 s, 22.0 MB | 193 s, 16.0 MB | |
| hiroi-desktop with the translation (container, C++ included) | 194 s, 47.3 MB | 360 s, 33.7 MB | ~673 s, 53.9 MB |

`dist` runs as fast as `release` here (p1 628 against 661 ms, the example sentences 440 against
449 ms, PSS the same): `release` is for working, `dist` for what's shipped. The *before* build
was measured in two parts (the dependencies 267 s, then the desktop crate's fat LTO over tract
406 s). Dependencies: `cargo tree -p hiroi-desktop -e normal --prefix none | sort -u | wc -l`
373 → 298.

### Packages (`scripts/package-linux.sh`)

| | 6.7.0 (tract) | now (ONNX Runtime) |
|---|---|---|
| deb | 247.5 MB | 252.7 MB |
| rpm | 249.1 MB | 254.7 MB |
| AppImage | 342.8 MB | 348.3 MB |
| deb's Installed-Size | | 312,332 KiB |

ONNX Runtime's library is 34.8 MB (13.4 MB as Microsoft's archive), the binary 20 MB smaller.
`scripts/smoke-test-linux.sh` and `HIROI_SMOKE_INSTALL=1 scripts/smoke-test-linux.sh` pass on
Fedora 45 (GTK 4.24, WebKitGTK 2.54), Ubuntu 26.04 (4.22, 2.52) and Debian 12 (4.8, 2.50), OCR
from the bundled library (p1 in 0.59–0.63 s), in 65–91 s each.

## hiroi-core split into crates

What changed (PORTING.md, "Layout"): hiroi-core's ~110 modules are five crates in layers,
`hiroi-base` → `hiroi-ocr` ∥ `hiroi-dictionary` → `hiroi-anki` → `hiroi-session`, with hiroi-core
a facade re-exporting them at the old paths. Same code, same 813 tests; the Android library's
`dist` build (fat LTO over all of them) is the size the section above gives (16,701,480 bytes for
x86_64).

Setup: Ryzen 7 1700 (8 cores, 16 threads), host load 2–5, one run each in a target directory of
its own (`CARGO_TARGET_DIR`), the debug profile as it is (line tables, dependencies at opt-level 2).
*Before* is the single crate (main at d9c7fd1 plus the other changes of this batch), *after* the
split. "Core only" removes just the core's crates (`cargo clean -p` each) and builds them again
over the dependencies built. An edit is a comment line put at the top of the file (so the file's
spans all move, as with a real edit), then: `cargo build -p hiroi-core` (core's library),
`cargo build -p hiroi-android` (core with `ort` and the JNI library over it, linked), and the
core's test build (`cargo test --no-run` of the core's crates: libraries and test binaries).

### From clean

| | before | after | after / before |
|---|---|---|---|
| test build, everything, -j16 | 195 s | 169 s | 0.87 |
| test build, everything, -j4 | 310 s | 298 s | 0.96 |
| test build, core only, -j16 | 35.3 s | 21.4 s | 0.61 |
| test build, core only, -j4 | 36.1 s | 29.2 s | 0.81 |
| release library, everything, -j16 | 95.6 s | 85.4 s | 0.89 |
| release library, core only, -j16 | 21.4 s | 17.1 s | 0.80 |
| release library, core only, -j4 | 26.4 s | 19.4 s | 0.73 |

### After an edit (-j16; at -j4 the same within about 1.5 s)

| file edited (crate after the split) | core library | Android library | core test build |
|---|---|---|---|
| dictionary/dictionary_db.rs (dictionary) | 3.6 → 3.1 s | 5.3 → 4.4 s | 6.4 → 4.5 s |
| ocr/paddle_ocr.rs (ocr) | 3.6 → 1.1 s | 5.3 → 2.6 s | 6.6 → 2.5 s |
| results_html.rs (session) | 3.7 → 1.2 s | 5.6 → 2.4 s | 7.1 → 2.8 s |
| lookup_session.rs (session) | 5.7 → 2.0 s | 8.3 → 3.9 s | 9.8 → 3.0 s |
| anki/card_creator.rs (anki), after only | 3.0 s | 5.5 s | 5.7 s |
| screen_text.rs (base: everything over it again), after only | 3.3 s | 3.8 s | 5.0 s |

Before the split, an edit anywhere took about the same (the one crate's incremental rebuild, then
its test binary of all 813 tests: 6.4–9.8 s, at -j4 6.7–10.4 s). After it, an edit costs what's
over the crate edited: OCR and the results page about a third of before, the dictionaries and
Anki, which most crates are over, about two thirds; base, under everything, still less than
before. From clean the gain is the crates' test binaries built side by side (one of ~24,000 test
lines before) and hiroi-ocr beside hiroi-dictionary; the dependencies (tract, reqwest…) are most of
a build from nothing and don't change.

## Profile-guided optimisation tried, and left out

PGO with rustc's own instrumentation (`-Cprofile-generate`, training runs, `llvm-profdata merge`
from rustup's `llvm-tools` for the pinned 1.100.1, then `-Cprofile-use`), measured on the core's
env-gated benchmarks: the `dist` test binaries of hiroi-dictionary, hiroi-session and hiroi-ocr
(`ort`) built three times in target directories of their own, plain, instrumented and with the
profile; the instrumented ones run once on the training (Jitendex imported and looked up,
results pages over it, the OCR test pages and p1's area read; 4 minutes, the instrumented import
alone 194 s, its threads' counters on shared cache lines), then plain and PGO in turns, three
rounds each, medians (Ryzen 7 1700, load 1–4):

| | dist | dist + PGO | PGO / dist |
|---|---|---|---|
| import Jitendex (`benchmark_jitendex`) | 4172 ms (4098, 4172, 4193) | 3777 ms (3777, 3842, 3758) | 0.91 |
| a lookup (5 words × 20 rounds) | 0.186 ms | 0.170 ms (0.168, 0.170, 0.184) | 0.91 |
| a results page and its parts (`benchmark_results_pages`) | 5.81 ms | 5.13 ms | 0.88 |
| OCR, 10 pictures, 4 workers (`dump_and_timings`, ONNX Runtime) | 4773 ms | 4710 ms | 0.99 |
| the same, 1 worker | 4146 ms | 4027 ms | 0.97 |
| of it the Rust's (total − detector − recognizer, 1 worker) | 546 ms | 525 ms | 0.96 |
| p1's area, reads 2–5 | 237 ms | 234 ms | 0.99 |
| test binaries' size | 6.7 / 32.4 / 14.6 MB | 5.9 / 27.3 / 13.6 MB | 0.88 / 0.84 / 0.93 |

So 9–12% on the dictionaries' and the results page's code, little on OCR (the models' time is
ONNX Runtime's, which PGO doesn't touch). It isn't used, because a profile only fits the very
build it was made with: the crate hash in every Rust symbol (v0 mangling, `Cs…_10hiroi_base`)
depends on the target, the profile and the features, though not on RUSTFLAGS (checked with
`llvm-nm` on hiroi-base's rlib: host and `--target x86_64-unknown-linux-gnu`, `dev` and `dist`,
with and without `test-support` each gave another hash; with `-Cprofile-generate` the same), and
LLVM finds a function's counts by that name. So:

- **Android**: a profile made on x86_64 (the computer or the emulator) matches nothing in the
  arm64 `libhiroi_android.so` (another target triple, another hash in every name); making it on
  arm64 needs an instrumented library run on a phone. Not possible in the build.
- **Linux app**: possible: an instrumented `dist` hiroi-desktop run through the self-test, then
  built again with its profile; but that's two fat-LTO builds instead of one (about 6 minutes each
  in the container), a training that needs Jitendex (not in the repository) and a display, a
  profile to make again for every change and toolchain, and a mismatch (a feature changed) only
  loses the gain without any error. For about 10% on work that takes milliseconds there (a lookup
  ~4 ms, a page painted ~170–190 ms, most of it WebKit's) and ~9% on an import of 6.4 s.

Profiles made from the tests don't help the apps either (other features, `test-support`).

## Translation on a phone (TranslationBenchmarkTest)

realme 11 Pro 5G (2x Cortex-A78, 6x Cortex-A55, Android 15), release APKs with LFM2 beside the
phone's Hiroi, 29 to 31.4 °C by the battery, thermal status 0 throughout. The 12 sentences are 7 to
about 45 characters long.

**A tap while the background is busy** (`lfm2TappedWhileBusy`, 3 sentences tapped 3 times each):

| | before, run 1 | run 2 | after, run 1 | run 2 |
|---|---|---|---|---|
| nothing else translated, median | 716 ms | 732 ms | 706 ms | 734 ms |
| background busy, median | 1611 ms | 1780 ms | 855 ms | 893 ms |
| background busy, longest | 7160 ms | 2566 ms | 1304 ms | 1130 ms |
| first words, median (longest) | | | 267 (574) ms | 363 (539) ms |
| the background meanwhile | 50 in 34.9 s | 45 in 29.2 s | 26 in 20.3 s | 30 in 20.6 s |

**Old and new in turns** (`lfm2Alone`, 4 at once, each figure the median of 3 within a run; CPU time
is the whole test process's):

| | 12 sentences one by one | a screen of 12 | CPU time |
|---|---|---|---|
| before, 2 threads | 8873, 8305, 10146 ms | 6957, 6930, 7087 ms | 90.8, 87.1, 98.7 s |
| after, 2 threads | 8793, 10357, 8874 ms | 7056, 6971, 6601 ms | 91.7, 99.4, 89.4 s |
| after, 4 threads | 8389, 8396, 8643 ms | 6036, 5843, 6048 ms | 156.1, 155.2, 158.6 s |

**Threads x sentences at once**, a screen of 12, a run or two each in changing order: 2x2 7909 ms,
2x4 7162, 2x6 7406 and 7740, 2x8 7515 and 7540, 3x4 6196 and 8030, 4x4 6090, 4x6 6699 and 5733, 1x4
8093. Total PSS after: 363 MB with 2 at once, about 413 with 4, 462 with 6.

LFM2 loads in 1 to 1.8 s, and its first sentence then takes about 0.5 s. Firefox's models: 0.5 to
0.8 s for the first sentence with loading them, 374 and 392 ms for the 12 one by one, 317 ms for the
screen, about 330 MB of PSS.

**The text**: of the 12, one differs between alone and in a screen ("due to the impact of the
typhoon", "due to the typhoon"), before as after, and with any number of threads; on a computer none
does. So a tapped sentence, now alone, can come out other than it did beside the background's: one of
the three did.

## 6.10.0 against 6.9.0

The whole of this batch (6.10.0: the core without serde_derive/thiserror/zip, the parallel
import, ONNX Runtime's memory options, mimalloc with `mi_collect`, the desktop's OCR on ONNX
Runtime, LFM2 for x86-64-v3, the `dist` profile, the core split into crates) against main at
d9c7fd1 (6.9.0), each built from its own checkout. The APKs: `./podman-build-apk.sh --benchmark`
(LFM2, all code, both ABIs); main's in a throwaway worktree with its Rust files touched first (its
Containerfile still has the shared cargo target directory), and its libhiroi_android.so has no
mimalloc in it (6.10.0's has), so each has its own code. The Linux app: `scripts/package-linux.sh`
in each checkout, the AppImages' `--self-test`. Ryzen 7 1700 (8 cores, 16 threads), host load
1–6 (other sessions' work), swap full throughout; builds compared run in turns, three runs each,
medians.

### Android (x86_64 emulator, 4 cores, `-memory 2048`, Jitendex imported)

OcrBenchmarkTest, LookupBenchmarkTest (`-e runs 5`), ImportBenchmarkTest (example dictionary and
Jitendex, 3 imports each), each after `am force-stop`; memory is the test process's `dumpsys
meminfo` at the end of the test. The 141 lines OCR read were the same in every run, character for
character.

| | 6.9.0 | 6.10.0 | 6.10.0 / 6.9.0 |
|---|---|---|---|
| OCR models loaded | 322 ms (333, 312, 322) | 316 ms (316, 334, 303) | 0.98 |
| first page read, cold | 1108 ms | 1073 ms | 0.97 |
| p1–p8, medians summed | 3814 ms (3803, 3814, 3839) | 3820 ms (3821, 3773, 3820) | 1.00 |
| p1–p12 | 7524 ms | 7507 ms | 1.00 |
| p9 / the area (3 zooms) | 839 / 440 ms | 828 / 443 ms | 0.99 / 1.01 |
| **after OCR: TOTAL PSS** | **489147 KB** | **217696 KB** | **0.45** |
| after OCR: Native Heap | 436221 KB | 162809 KB | 0.37 |
| **import Jitendex** | **13251 ms (13251, 13051, 14103)** | **8942 ms (8899, 8942, 9005)** | **0.67** |
| import the example dictionary | 35 ms | 37 ms | |
| after the imports: TOTAL PSS | 49873 KB | 35074 KB | 0.70 |
| **28 lookups warm, lookUp → outcome** | **118 ms (125, 118, 115)** | **101 ms (101, 107, 101)** | **0.86** |
| → first part shown / whole page painted | 363 / 1246 ms | 349 / 1256 ms | 0.96 / 1.01 |
| → rest shown / rest painted | 709 / 1494 ms | 669 / 1465 ms | 0.94 / 0.98 |
| first lookup in a new process | 78 ms (57, 78, 80) | 58 ms (58, 55, 63) | 0.74 |
| after the lookups: TOTAL PSS | 143349 KB | 165408 KB | 1.15 |
| after the lookups: Native Heap | 37400 KB | 15700 KB | |

OCR's time is the models' (ONNX Runtime, the same library in both): the same. The memory after OCR
is less than half. The lookups' +22 MB is mimalloc's memory for the runtime's threads
("Unknown" in `dumpsys`, not collected after each lookup), as "mimalloc and ONNX Runtime's memory
on Android" found.

### Linux (the AppImages' `--self-test` in the desktop container, Jitendex imported each run)

As "Desktop: ONNX Runtime, mimalloc, LFM2 for x86-64-v3, the dist profile", but the packaged
AppImages (LFM2's model in them, so it translates the overlay's blocks in the background), each
extracted and run with an empty data folder.

| | 6.9.0 (tract, glibc) | 6.10.0 (ONNX Runtime, mimalloc) | 6.10.0 / 6.9.0 |
|---|---|---|---|
| **import Jitendex** | **6.8 s (6.9, 6.8, 6.8)** | **3.8 s (3.9, 3.8, 3.8)** | **0.56** |
| OCR models loaded | 440 ms | 205 ms | 0.47 |
| **p1 read (1080×2010)** | **949 ms (952, 949, 946)** | **614 ms (598, 624, 614)** | **0.65** |
| the example sentences read (1600×1000) | 775 ms | 402 ms | 0.52 |
| drag around p1's title → read again and looked up | 564 ms | 422 ms | 0.75 |
| search 食べた → results painted | 225 ms | 210 ms | 0.94 |
| click on 喫 → results painted | 191 ms | 164 ms | 0.86 |
| the run's 34 lookups, their own times summed | 159 ms | 124 ms | 0.78 |
| LFM2 loaded | 203 ms | 383 ms | 1.89 (ggml repacks for AVX2) |
| Shift+T, a block translated by LFM2 | 3406 ms | 3706 ms | (the test polls in 0.3 s steps) |
| window's page loaded / exec → main | 273 / 84 ms | 273 / 83 ms | 1.00 |
| Hiroi's PSS after the overlay | 718 MB (708, 718, 779) | 888 MB (898, 888, 885) | 1.24 |
| PSS of all 13 processes | 1279 MB | 1455 MB | 1.14 |

The memory added is ONNX Runtime's (its library, 35 MB, and its buffers), which tract didn't
have; its options (memory patterns off, the arena shrunk after the detector) are on here too.

### The core on the computer (env-gated benchmarks, test binaries in the shipped profile)

6.9.0's hiroi-core test binary (`--release`, then fat LTO; `benchmark_results_pages` copied into
the throwaway worktree, which doesn't have it) against 6.10.0's crates' (`--profile dist`), both
on glibc's malloc (the tests don't use mimalloc), OCR on ONNX Runtime 1.32:

| | 6.9.0 | 6.10.0 | 6.10.0 / 6.9.0 |
|---|---|---|---|
| import Jitendex | 6914 ms (6896, 6914, 6932) | 4121 ms (4081, 4121, 4133) | 0.60 |
| a lookup (5 words × 20 rounds) | 0.195 ms | 0.186 ms | 0.95 |
| a results page and its parts | 6.01 ms | 5.87 ms | 0.98 |
| OCR, 10 pictures, 4 workers | 4784 ms | 4864 ms | 1.02 (noise: the models' time) |

### Sizes

| | 6.9.0 | 6.10.0 | |
|---|---|---|---|
| release APK (arm64, R8) | ~321.5 MB (6.10.0's less its libhiroi_android.so's growth) | 322.1 MB | +0.2% |
| benchmark APK (both ABIs) | 408.8 MB | 410.2 MB | |
| libhiroi_android.so arm64 / x86_64 | 14.70 / 16.05 MB | 15.35 / 16.81 MB | +0.65 / +0.76 MB (mimalloc, the parallel import) |
| deb / rpm / AppImage | 247.5 / 249.1 / 343.0 MB | 252.7 / 254.7 / 348.3 MB | +5.1–5.5 MB (ONNX Runtime's library) |
| deb's Installed-Size | 297,664 KiB | 312,432 KiB | |
| the Linux binary | 53.9 MB | 33.9 MB | 0.63 |

Both release APKs have LFM2's two arm64 CPU backends (`libggml-cpu-android_armv8.2_2.so`,
`libggml-cpu-android_armv8.6_1.so`, which `llm_c.cpp` loads by name, the better first), libllama,
libggml, libonnxruntime.so and libhiroi_android.so.

### Build times (host, -j16, a new target directory each, load 1–9)

| | 6.9.0 | 6.10.0 | 6.10.0 / 6.9.0 |
|---|---|---|---|
| Android library from clean, shipped profile (`--target x86_64-unknown-linux-gnu`) | 192 s (`release`, fat LTO) | 149 s (`dist`) | 0.78 |
| the same after an edit to results_html.rs | 183 s | 128 s | 0.70 |
| the same in `release` (thin LTO, for working) | | 49 s; after the edit 28 s | |
| core's test build from clean (dev) | 197 s | 168 s | 0.85 |
| the same after an edit to results_html.rs | 6.4 s | 2.1 s | 0.33 |
| Linux app from clean in the container (`package-linux.sh`'s cargo step) | 11 min 8 s | 5 min 57 s | 0.53 |
| `package-linux.sh`, all three packages, from clean | 831 s | 530 s | 0.64 |

The APK builds can't be compared from clean here (the shared caches); their cargo step: 6.9.0
with hiroi-core and hiroi-android compiled again (both ABIs, fat LTO) 3 min 20 s, 6.10.0 from a
new target directory (every crate, both ABIs) 2 min 50 s.

### Dependencies

| | 6.9.0 | 6.10.0 |
|---|---|---|
| hiroi-desktop (`cargo tree -e normal`, distinct crates besides Hiroi's) | 279 | 215 |
| hiroi-android (aarch64-linux-android) | 58 | 52 |
| hiroi-core as the app has it (`ort`, no `net`) | 50 | 35 |
| Cargo.lock, crates besides Hiroi's | 389 | 384 |
