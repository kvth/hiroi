# Speed: the Rust port against main's Kotlin build

What the Android app's speed tests found, in one place, and how to run them again on a phone.
The details behind every number (setup, each round, RAM, APK contents) are in `MEASUREMENTS.md`:
"The Rust port against main's Kotlin build" and "OCR back on ONNX Runtime".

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
So tract is expected to be slower there too, but by less than on the emulator; only a measurement
says how much.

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

To fill in: realme 11 Pro 5G (MediaTek Dimensity 7050: 2× Cortex-A78, 6× Cortex-A55).

| | Rust + ORT | Rust + tract | tract / ORT |
|---|---|---|---|
| models loaded | | | |
| first page read, cold | | | |
| 8 test pages, summed | | | |
| p9 | | | |
| an area (3 zooms) | | | |
| native heap after the reads | | | |
