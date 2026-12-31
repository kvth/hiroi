# Speed: the Rust port against main's Kotlin build

What the Android app's speed tests found, in one place, and how to run them again on a phone.
The details behind every number (setup, each round, RAM, APK contents) are in `MEASUREMENTS.md`:
"The Rust port against main's Kotlin build" and "OCR back on ONNX Runtime".

## 6.10.0 against 6.9.0

The performance batch of 6.10.0 (mimalloc, ONNX Runtime's memory options, the parallel import,
the desktop's OCR on ONNX Runtime, the `dist` profile, the core in crates) against main's 6.9.0,
both `--benchmark` APKs on the emulator and the AppImages' self-test, three rounds each in turns
(`MEASUREMENTS.md`, "6.10.0 against 6.9.0"):

| | 6.9.0 | 6.10.0 | 6.10.0 / 6.9.0 |
|---|---|---|---|
| phone: memory after OCR (test process, TOTAL PSS) | 489 MB | 218 MB | 0.45 |
| phone: OCR, 8 test pages | 3814 ms | 3820 ms | 1.00 |
| phone: import Jitendex | 13.3 s | 8.9 s | 0.67 |
| phone: 28 lookups warm (lookUp → outcome) | 118 ms | 101 ms | 0.86 |
| phone: first lookup in a new process | 78 ms | 58 ms | 0.74 |
| phone: whole results page painted | 1246 ms | 1256 ms | 1.01 |
| Linux: import Jitendex | 6.8 s | 3.8 s | 0.56 |
| Linux: p1 read / the example sentences read | 949 / 775 ms | 614 / 402 ms | 0.65 / 0.52 |
| Linux: Hiroi's PSS after the overlay | 718 MB | 888 MB | 1.24 |
| release APK / AppImage | 321.5 / 343.0 MB | 322.1 / 348.3 MB | +0.2% / +1.6% |
| Linux app built from clean / Android library after an edit | 11.1 min / 183 s | 6.0 min / 128 s | 0.53 / 0.70 |

Profile-guided optimisation was tried and left out: 9–12% on the core's lookups, pages and
import on the computer, but a profile made on x86_64 can't be used for the arm64 library
(`MEASUREMENTS.md`, "Profile-guided optimisation tried, and left out").

## The builds

All 6.5.0 with LFM2, release APKs signed with the same debug key, installed over each other.

- **Kotlin + ORT**: main at 041c6c0, the Kotlin core, OCR on ONNX Runtime 1.32 (onnxruntime-android).
- **Rust + tract**: this branch with OCR's models run by tract (pure Rust) in `libhiroi_android.so`;
  now `./podman-build-apk.sh --tract` → `build/outputs/hiroi-<version>-tract-release.apk`.
- **Rust + ORT**: this branch's default: the Rust core runs the models through the same ONNX
  Runtime 1.32 library (`ort` crate, load-dynamic), with the Kotlin's session options (intra-op
  threads min(cores, 4)); `./podman-build-apk.sh` → `build/outputs/hiroi-<version>-release.apk`.

Measured on the x86_64 emulator (Android 15, 4 virtual CPUs, `-memory 2048`, software
rendering) on a Ryzen 7 1700 host whose processor features the emulator doesn't pass on (no
AVX2/FMA), with Jitendex imported. The host was loaded (swap full, other work running), so rounds
took turns between the builds.

## OCR (OcrBenchmarkTest)

Each test page read 5 times, the median taken; three rounds per build, the median of those.

| | Kotlin + ORT | Rust + ORT | Rust + tract | Rust ORT / Kotlin | tract / Rust ORT |
|---|---|---|---|---|---|
| models loaded | 507 ms | 328 ms | 664 ms | 0.65 | 2.02 |
| first page read, cold | 2258 ms | 1204 ms | 2272 ms | 0.53 | 1.89 |
| **8 test pages, summed** | **4804 ms** | **3912 ms** | **7984 ms** | **0.81** | **2.04** |
| p9 (pale vertical columns) | 1014 ms | 841 ms | 1557 ms | 0.83 | 1.85 |
| an area (3 zooms) | 500 ms | 439 ms | 605 ms | 0.88 | 1.38 |
| native heap after the reads | 414 MB | 412 MB | 145 MB | 1.00 | 0.35 |

Since then ONNX Runtime runs without memory patterns and gives the detector's memory back after
each page, and the Rust allocates through mimalloc (`MEASUREMENTS.md`, "mimalloc and ONNX Runtime's
memory on Android"): after the test pages the test process keeps 163 MB of native heap instead of
436 MB (TOTAL PSS 217 MB instead of 489 MB) at the same speed (8 pages 0.96–1.01×), and in the
overlay after OCR the app's PSS is 0.69 of what it was. Jitendex imports in 0.70 of the time,
lookups (lookUp → outcome) take 0.80.

All three read the same 87 lines, character for character. With the same ONNX Runtime the Rust is
faster than the Kotlin: the models take the same time, and the rest (pixels into tensors, the
detector's boxes, decoding) is quicker in Rust.

## Dictionaries, lookups and the results page

Kotlin + ORT against Rust (the OCR engine plays no part here).

| | Kotlin | Rust | Rust / Kotlin |
|---|---|---|---|
| import Jitendex (ImportBenchmarkTest, median of 3) | 24443 ms | 13338 ms | 0.55 |
| import the example dictionary | 66 ms | 15 ms | 0.23 |
| 28 lookups warm, lookUp → outcome (LookupBenchmarkTest, medians summed) | 315 ms | 134 ms | 0.43 |
| the app's own "Lookup took" over a run | 1750 ms | 472 ms | 0.27 |
| the rest of the results made | 2927 ms | 697 ms | 0.24 |
| first part shown in the page | 576 ms | 392 ms | 0.68 |
| whole page painted | 1966 ms | 1577 ms | 0.80 |
| first lookup in a new process | 282 ms | 74 ms | 0.26 |
| RAM in the overlay (total PSS, LFM2 translating in both) | 609 MB | 495 MB | 0.81 |

What the user sees gains less than the lookups: the emulator's WebView paints in software, which
takes most of the time once the results are made.

## Why tract is slower than ONNX Runtime here

- On x86_64, tract's matrix kernels need AVX2 and FMA (it has FMA and AVX-512 kernels, nothing
  older). The emulator's CPU has neither, so tract falls back to plain Rust code; ONNX Runtime has
  SSE kernels and keeps its speed. On the host itself (with FMA), tract with fixed shapes measured
  about as fast as ONNX Runtime (`spikes/ocr-bench/RESULTS.md`).
- tract's detector runs on one thread here (its multithreaded matrix code needs rayon, which was
  left out); ONNX Runtime splits each operation over 4 threads.
- Lines come in every width: tract's plan for any width is ~1.35× slower single-threaded and gains
  little from threads, and a plan for one size costs ~170 ms to make; ONNX Runtime takes any size
  without that.
- ONNX Runtime fuses operations and loads the models faster (328 against 664 ms).

On an arm64 phone the first reason goes away: tract has hand-written NEON kernels, fp16 kernels and
kernels tuned for the Cortex-A53/A55. The others stay, and weigh more on a phone's slower cores.
So tract is much closer there, and faster on the slowest pages ("On a phone", below).

## The Linux app

Since its OCR runs on ONNX Runtime too (Microsoft's 1.32.0 library, in the packages), with mimalloc
and LFM2 for x86-64-v3, its self-test on a Ryzen 7 1700 (`MEASUREMENTS.md`, "Desktop: ONNX Runtime,
mimalloc, LFM2 for x86-64-v3, the dist profile"), before → after:

| | tract, glibc | ONNX Runtime, mimalloc | after / before |
|---|---|---|---|
| OCR models loaded | 430 ms | 210 ms | 0.49 |
| p1 read | 978 ms | 628 ms | 0.64 |
| the example sentences read | 782 ms | 440 ms | 0.56 |
| an area read again and looked up | 583 ms | 412 ms | 0.71 |
| import Jitendex | 6.7 s | 6.4 s | 0.96 |
| LFM2 a sentence (8 threads) | 255 ms | 237 ms | 0.93 |
| Hiroi's PSS after the overlay | 781 MB | 868 MB | 1.11 |

## Running the tests on a phone

Needs USB debugging on, `adb` on the computer, and the three APKs from one build each:

```
./podman-build-apk.sh --benchmark            # hiroi-<version>-benchmark-release.apk, hiroi-<version>-benchmark-debug-androidTest.apk
./podman-build-apk.sh --tract --benchmark    # hiroi-<version>-tract-benchmark-release.apk, …
```

`--benchmark` keeps all the app's code in the release APK and adds the emulator's libraries: the
everyday release APK is without the code nothing uses (R8), some of which the tests call.

Both are signed with the build container's debug key. If the phone's Hiroi was signed with
another key, `adb install -r` refuses it, and uninstalling Hiroi deletes its data: export the
settings and the dictionaries (Settings backup, Export a collection) first.

The test APK runs inside the installed app, so the OCR engine measured is the installed app's.
For each build, in turns (ORT, tract, ORT, tract…):

```
adb install -r build/outputs/hiroi-<version>-benchmark-release.apk          # or …-tract-benchmark-release.apk
adb install -r build/outputs/hiroi-<version>-benchmark-debug-androidTest.apk # or …-tract-benchmark-debug-androidTest.apk
adb shell am force-stop io.github.kvth.hiroi
adb logcat -c
adb shell am instrument -w -e class io.github.kvth.hiroi.OcrBenchmarkTest \
  io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
adb logcat -d -s HiroiOcrBenchmark:I HiroiOcr:D > ocr-<build>-<round>.txt
```

The log has the models' load time (HiroiOcr), the first read, each page's median and lines, the
pages' sum, the area's median and the memory after the reads. Keep the phone plugged in, the
screen on and nothing else running; a phone that gets warm slows down, so let it cool between
rounds.

The lookup and import tests need dictionaries on the phone (see their sections in
`MEASUREMENTS.md` for the arguments):

```
adb shell am instrument -w -e class io.github.kvth.hiroi.LookupBenchmarkTest -e runs 5 \
  io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
adb push jitendex.zip /data/local/tmp/jitendex.zip
adb shell am instrument -w -e class io.github.kvth.hiroi.ImportBenchmarkTest#timesImports \
  -e zips /data/local/tmp/jitendex.zip -e runs 3 \
  io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
```

## On a phone

realme 11 Pro 5G (MediaTek Dimensity 7050: 2× Cortex-A78, 6× Cortex-A55; Android 15), 6.18.0 as
release APKs with LFM2 under a package name of their own, beside the phone's Hiroi; three rounds in
turns, the median of those, the phone cooled down before each. Both engines read the same text,
line for line.

| | Rust + ORT | Rust + tract | tract / ORT |
|---|---|---|---|
| models loaded | 532 ms | 798 ms | 1.50 |
| first page read, cold (models loaded in it) | 2896 ms | 2972 ms | 1.03 |
| 8 test pages (p1 to p8), summed | 10102 ms | 10459 ms | 1.04 |
| all 12 test pages, summed | 20859 ms | 19642 ms | 0.94 |
| p9 | 2223 ms | 2168 ms | 0.98 |
| an area (3 zooms) | 1074 ms | 846 ms | 0.79 |
| native heap after the reads | 209 MB | 85 MB | 0.41 |
| TOTAL PSS after the reads | 269 MB | 220 MB | 0.82 |
| test APK | 316 MB | 299 MB | 0.95 |

tract is faster on 5 of the 12 pages, the slowest ones (p1, p2, p9, p10, p11: 0.73–0.98), and slower
on the other 7 (1.05–1.35).

With profile-guided optimisation, the profile made on this phone (Jitendex imported, the 28 lookups,
the saved screens read), against the same build without it:

| | ORT | ORT + PGO | tract | tract + PGO |
|---|---|---|---|---|
| all 12 test pages, summed | 20859 ms | 20869 ms | 19642 ms | 19452 ms |
| an area (3 zooms) | 1074 ms | 1075 ms | 846 ms | 828 ms |
| import Jitendex (median of 3) | 12963 ms | 11876 ms | 12608 ms | 11811 ms |
| 28 lookups warm, lookUp → outcome | 341 ms | 282 ms | 324 ms | 302 ms |
| 28 lookups warm, first part painted | 1494 ms | 1437 ms | 1460 ms | 1493 ms |
| `libhiroi_android.so` | 15.4 MB | 14.3 MB | 33.1 MB | 28.8 MB |

So 6–8% on imports and nothing to speak of on OCR; the lookups' rounds differ by more (244–372 ms)
than the builds. Not used: the profile would have to be made again on an arm64 device for every
change (`MEASUREMENTS.md`, "Profile-guided optimisation tried, and left out").

### Translation there (TranslationBenchmarkTest)

LFM2 and Firefox's models, 6.26.0 against 6.27.0, each as a release APK with LFM2 under a package
name of its own; never a heat warning. How to run it is in the test's comment, all the numbers in
`MEASUREMENTS.md` ("Translation on a phone").

| | 6.26.0 | 6.27.0 | after / before |
|---|---|---|---|
| a sentence tapped, LFM2 busy with others | 1611, 1780 ms | 855, 893 ms | 0.52 |
| the longest of the 9 taps | 7160, 2566 ms | 1304, 1130 ms | |
| its first words | none until all of it | 267, 363 ms | |
| a sentence tapped, nothing else to do | 716, 732 ms | 706, 734 ms | 1.00 |
| a screen's 12 sentences | 6957 ms | 6971 ms | 1.00 |

(The first four rows: the medians of 9 taps, two runs each; the last: the median of three runs'
medians.)

A sentence somebody waits for has LFM2 to itself, the background's standing still where they are;
their work isn't lost, but it comes later: 26 and 30 sentences in 20 s with a tap every other second
or so.

More threads than the fast cores (2 there), or more than four sentences at once, aren't worth it:
four threads take 0.87 of the time for a screen and 1.70 of the CPU time, and six or eight at once
are no faster than four. So both stay as they were.

### ONNX Runtime's threads there

Why tract wins on the slowest pages: it reads up to 4 lines at once, ONNX Runtime one after another,
each split over 4 threads, which a line is too small for. A test build whose settings could be chosen
as it ran, each page read once, three rounds in changing order, never with a heat warning; the same
141 lines read in all:

| lines at once × threads each (detector) | 12 pages | of it the detector | an area | CPU time | TOTAL PSS after |
|---|---|---|---|---|---|
| **1 × 4 (4), as 6.18.0** | 20874 ms | 4638 ms | 1079 ms | 90.6 s | 251 MB |
| 1 × 6 (6) | 19893 ms | 4404 ms | 1074 ms | 127.9 s | 252 MB |
| 1 × 2 (2), only on the two A78 | 20260 ms | 4730 ms | 1064 ms | 45.2 s | 232 MB |
| 2 × 1 (4) | 18583 ms | 4571 ms | 1009 ms | 50.5 s | 294 MB |
| 2 × 2 (4) | 18066 ms | 4609 ms | 842 ms | 76.8 s | 327 MB |
| **4 × 1 (4)** | 16201 ms | 4638 ms | 798 ms | 66.1 s | 451 MB |
| 4 × 1 (4), threads not spinning | 17158 ms | 5411 ms | 909 ms | 64.4 s | 449 MB |

- Four lines at once take 0.78 of the time and 0.73 of the CPU time, and are faster on every page, also
  than tract. The first read is faster too (2573 against 2782 ms), though the models load 0.4 s slower.
- The six A55 add little: two threads on the A78 alone are as fast as four anywhere, with half the
  CPU time.
- The memory is the recogniser loaded once per line read at once (4 sessions).

So the same with one session run by all the threads. ONNX Runtime allows that on the CPU; the `ort`
crate's `run` takes `&mut` because other backends don't, so `OrtModel` calls ONNX Runtime's own `Run`
(the test build went round it with copies of the session's handle). Again three rounds, one read per page, the same text in all:

| recogniser | 12 pages | an area | first read, cold | CPU time | TOTAL PSS after |
|---|---|---|---|---|---|
| **as 6.18.0** (1 line × 4 threads) | 19591 ms | 1003 ms | 2583 ms | 85.6 s | 251 MB |
| 4 lines, 4 sessions | 16301 ms | 878 ms | 2605 ms | 65.8 s | 430 MB |
| 4 lines, 1 session | 15133 ms | 791 ms | 2055 ms | 61.8 s | 292 MB |
| **4 lines, 1 session, its arena shrunk after each run** | 15127 ms | 754 ms | 2031 ms | 60.8 s | 261 MB |
| 4 lines, 1 session without an arena | 15283 ms | 803 ms | 2008 ms | 61.6 s | 277 MB |
| 6 lines, 1 session | 14708 ms | 781 ms | 1936 ms | 73.6 s | 297 MB |
| 6 lines, 1 session without an arena | 14930 ms | 809 ms | 1989 ms | 73.8 s | 273 MB |

Four lines at once on one session, shrunk after each run, take 0.77 of the time and 0.71 of the CPU
time for 10 MB more. Six lines gain 3% more for a fifth more CPU time. Without an arena, an area took
twice as long in one run of eight. So the app reads four lines at once like this since 6.18.1.

The Linux app still reads them one after another. On a computer (Ryzen 7 1700, glibc's malloc, p1 to
p12, the median of five runs in changing order, the same text in all) it hardly gains:

| recogniser | 12 pages | an area | first read | CPU time, whole run | RSS after |
|---|---|---|---|---|---|
| **as it is** (1 line × 4 threads) | 6107 ms | 305 ms | 607 ms | 81.2 s | 232 MB |
| 4 lines, 1 session, shrunk after each run | 5887 ms | 273 ms | 727 ms | 71.6 s | 376 MB |
| 4 lines, 1 session | 5838 ms | 284 ms | 697 ms | 71.9 s | 352 MB |
| 8 lines, 1 session, shrunk after each run | 6548 ms | 275 ms | 866 ms | 119.4 s | 427 MB |
