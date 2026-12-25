# OCR engine benchmark: tract vs ort

PaddleOCR PP-OCRv5 mobile (`det.onnx` 4.8 MB, `rec.onnx` 16.5 MB, from the Kotlin build's
`build/ocr-models/ocr`), fed exactly as `core/.../ocr/PaddleOcr.kt` feeds them: the detector a
`[1, 3, h, w]` BGR picture, ImageNet-normalized, its longer side scaled to at most 960 and both
sides rounded to multiples of 32; the recognizer one line at a time (batch 1), `[1, 3, 48, w]`
with `w = max(16, ceil(48 * width / height))`, normalized to [-1, 1].

## Versions

| | |
|---|---|
| Rust | 1.100.1 (rust-toolchain.toml), `--release` with `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`; no `target-cpu` (both engines pick SIMD kernels at run time) |
| tract | `tract-onnx` 0.23.12, `tract-linalg` 0.23.12 with `multithread-mm` (rayon 1.12) for its thread pool |
| ort | `ort` / `ort-sys` 2.0.0-rc.15 = ONNX Runtime **1.31.0** (pyke's prebuilt, `download-binaries`, linked **statically**: `libonnxruntime.a` 112 MB in `~/.cache/ort.pyke.io`) |
| Kotlin app, for reference | onnxruntime-android 1.32.0 (`libonnxruntime.so` arm64-v8a 36.3 MB stripped, 13.7 MB gzipped; plus 0.1 MB JNI) |

Machine: 16 cores, shared with other builds and an emulator (load average 3-20, often 20-38
during the reruns). Timings vary up to 2x with the load: **compare engines within one table**,
not across tables. The cleanest numbers are the interleaved runs (`duel`: the engines take turns on
the same input, so whatever else runs slows each alike).

## Commands

```
cd rust/spikes/ocr-bench
cargo build --release                       # both engines (~6-20 min: fat LTO over tract)
./target/release/ocr-bench info             # tract: declared inputs, operators, optimization
./target/release/ocr-bench duel --engines tract-sym,tract-fixed,ort --threads 4 --reps 9
./target/release/ocr-bench bench --engine tract-sym|tract-fixed|ort --threads 1|4|16 --reps 5
./target/release/ocr-bench pages-par --engine tract-sym|ort --threads 4 --reps 2
./target/release/ocr-bench compare --threads 4
# binary size: one engine each (copy target/release/min away between builds)
cargo build --release --no-default-features --features tract-mt --bin min
cargo build --release --no-default-features --features tract --bin min      # tract single-threaded
cargo build --release --no-default-features --features ort --bin min
```

Models are read from `/home/kevth/repos/hiroi/build/ocr-models/ocr` (`HIROI_OCR_MODELS`
overrides), the pictures from `testdata/ocr/p1..p8.png` (1080 wide; p1-p5
1080x2010 → detector 512x960, p6 → 896x960, p7 → 960x768, p8 → 672x960). The phone
screenshot is a synthetic 1080x2400 → detector 448x960 (what any 1080x2400 screen gives).

Engines in the tables:
- **tract-sym**: recognizer optimized once with a symbolic width `[1, 3, 48, w]`; detector a plan
  per input size (it can't be symbolic, below), made the first time the size is seen.
- **tract-fixed**: a plan per input size for both models.
- **ort**: one session per model, `GraphOptimizationLevel::Level3`, intra-op threads as given,
  inter-op 1 (as `PaddleScreenOcr.kt`: intra-op threads = cores, at most 4).

`page` = the pipeline on a test picture: detector, a crude version of PaddleOcr.kt's boxes
(patches > 0.3, grown by PaddleOCR's unclip, columns turned to rows), each strip recognized
(p1..p8 give 13, 15, 10, 9, 9, 12, 6, 17 strips, 91 in all; widths 50-1138). It includes the
picture scaling and input building (same Rust code for every engine).

## 6. Operator support and shapes (tract)

- **Every operator of both models is supported.** det: Conv, ConvTranspose, BatchNorm,
  HardSigmoid, Resize, GlobalAvgPool, Concat, Sigmoid, Clip… rec (SVTR neck): MatMul, Softmax,
  ReduceMean, Pow/Sqrt (LayerNorm), Reshape, Transpose, Slice, AveragePool… No conversion of
  the ONNX files needed.
- **But the files must be loaded with `onnx().with_ignore_value_info(true).with_ignore_output_shapes(true)`**:
  the exporter recorded inner shapes in its own symbols (`DynamicDimension.0` for the batch), and
  with them tract can't set the batch to 1 or a size to a number ("Impossible to unify
  Sym(DynamicDimension.0) with Val(1)").
- **Recognizer: symbolic width works** (`[1, 3, 48, w]` → output `[1, (w+3)/8, 18385]`), optimized
  in ~350 ms; one plan for all widths. Batch must then be fixed (1, as the Kotlin feeds it).
- **Detector: symbolic sides fail** to analyse: the feature pyramid's upsampled branches have
  `2*((h+31)/32)` vs `(h+15)/16` rows, equal only for h a multiple of 32, which tract can't prove,
  not even with `h = 32*a` (it doesn't simplify `(32a+31)/32` to `a`). So the detector needs a
  plan per input size: `into_optimized()` with a concrete `[1, 3, h, w]` takes ~185 ms here.
  Kotlin feeds a phone's screenshots always the same size (448x960 for 1080x2400; two with
  landscape), so a small cache works; a picture opened or an area read adds sizes.
- tract only re-optimizing for each new size ("tract-fixed") costs **~170-250 ms per new
  recognizer width** and **~20 MB of memory per cached plan** (the packed weights are copied per
  plan): the bench process grew to **1.8 GB** with ~90 cached plans vs 0.24 GB for tract-sym
  (ort: 0.5 GB). Widths vary with every line, so per-width plans are out unless widths are
  bucketed (padding changes the SVTR's output slightly) and the cache bounded.

## 1. Model load time (ms, median of 3 runs, 4 threads; same with 1 and 16)

| | det | rec |
|---|---|---|
| tract-sym | 15 (parse only; plan on first use: +~185 per size) | 375 (parse + optimize symbolic) |
| tract-fixed | 17 (+~185 per size) | 35 (+~170-250 per width) |
| ort | 88 | 190 |

## 2./3. Inference, interleaved (`duel`, median of 7, load average ~4, the quietest run)

Milliseconds. tract-sym's detector = tract-fixed's (both a plan for the size).

| input | 1 thread tract | 1 thread ort | 4 threads tract | 4 threads ort | 16 threads tract | 16 threads ort |
|---|---|---|---|---|---|---|
| det phone 1080x2400 (448x960) | 301 | 199 | 188 | 114 | 114 | 104 |
| det p1 (512x960) | 333 | 230 | 189 | 127 | 126 | 115 |
| det p6 (896x960) | 585 | 432 | 254 | 228 | 191 | 218 |
| rec 48x160 (tract-sym) | 35 | 21 | 30 | 21 | 32 | 15 |
| rec 48x320 (tract-sym) | 61 | 42 | 57 | 37 | 46 | 26 |
| rec 48x960 (tract-sym) | 168 | 134 | 113 | 75 | 101 | 57 |

Separate runs per engine (`bench`, median of 3 runs × 5 reps, load average median 6.8), the
recognizer with a fixed plan per width too, after its first run:

| rec, 4 threads | tract-sym | tract-fixed (warm) | tract-fixed first run | ort |
|---|---|---|---|---|
| 48x80 | 24 | 13 | 170 | 12 |
| 48x160 | 38 | 16 | 181 | 18 |
| 48x320 | 60 | 28 | 199 | 23 |
| 48x640 | 97 | 52 | 238 | 40 |
| 48x960 | 127 | 65 | 233 | 55 |
| 48x1600 | 224 | 99 | 271 | 105 |
| 48x320 batch 6 (PaddleOCR-style, not Kotlin's) | – (batch fixed) | 333 | 462 | 130 |

| rec 48x320, threads | 1 | 4 | 16 |
|---|---|---|---|
| tract-sym | 61 | 60 | 52 |
| tract-fixed | 47 | 28 | 34 |
| ort | 45 | 23 | 28 |

tract with a fixed shape is about as fast as ONNX Runtime; with a symbolic width it is ~1.35x
slower single-threaded and gains almost nothing from more threads (~2x slower at 4).

Interleaved again during heavy load (load average 20-29, every number ~2x the table above):
at 4 threads det phone tract 320-340 vs ort 247, rec 48x320 tract-sym 148 / tract-fixed 99 /
ort 74, rec 48x960 351 / 237 / 298. Same picture.

## The pipeline: all 8 pages (ms, sum; `bench`, median of 3 runs)

| threads | tract-sym | tract-fixed cold (plans made) | tract-fixed warm | ort |
|---|---|---|---|---|
| 1 | 8634 | 20688 | 7827 | 6841 |
| 4 | 6956 | 21753 | 4718 | 3676 |
| 16 | 5100 | 19101 | 4521 | 3424 |

Per page at 4 threads, warm: p1 (13 long lines) tract-sym 1673 / tract-fixed 869 / ort 684;
p3 (10 short) 468 / 364 / 287; p8 (17 short) 772 / 639 / 437.

**Lines read in parallel** (`pages-par`: detector with 4 threads, then the strips spread over 4
threads each running a single-threaded recognizer; tract-sym shares one plan, `Arc`; ort needs
a session per thread since `Session::run` takes `&mut self`). Under load (load average 10-29),
alternating, 8 pages: tract-sym 3464 / 4593 / 6799, ort parallel 2836-5116, ort sequential (4
intra-op threads) 3459-6608, tract-sym sequential 6470-11994. So reading the lines in parallel
brings tract-sym from ~1.9x to ~1.0-1.3x ort's sequential pipeline. (PaddleOcr.kt reads the lines
one after another, but they are independent until `readShort`'s guides, which come after all
lines are read.)

## 4. Output agreement (`compare`, release)

| | max abs diff of the outputs, tract vs ort | effect |
|---|---|---|
| det, p1..p8 and phone | 4.8e-7 … 5.3e-4 (probabilities 0..1) | 0 pixels change side of the 0.3 threshold |
| rec, 91 strips from p1..p8 (widths 50-1138) | ≤ 1.2e-4 (softmax probabilities) | 91 of 91 decode to the same text (greedy CTC, `characters.txt`, class 0 blank, allowed classes as PaddleOcr.kt), tract-sym, tract-fixed and ort alike |

E.g. 営業時間：午前七時～午後九時定休日：水曜日, 祖母は薔薇の庭を眺めながら昔の話を始めた, 犇.

## 5. Binary size (`min`: loads both models, runs each once; x86_64, stripped, fat LTO)

| | size | gzip | links dynamically to |
|---|---|---|---|
| tract (`tract-mt`, rayon) | 27.1 MB | 8.9 MB | libc, libm, libgcc_s |
| tract single-threaded | 21.9 MB | 7.9 MB | libc, libm, libgcc_s |
| tract-mt without tract-onnx's default `transformers` feature (works; Cargo.toml now has it off) | 26.2 MB | 8.6 MB | libc, libm, libgcc_s |
| ort (ONNX Runtime 1.31 static) | 24.5 MB | 9.1 MB | libc, libm, libgcc_s, **libstdc++** |

tract's size is nearly all `.text` (18-23 MB: its kernels for every x86 SIMD level, and
generic code monomorphized per type); arm64 builds have fewer kernel variants, so expect less
there, but not measured. ONNX Runtime's static library is complete (all CPU operators), 112 MB as
an archive, ~20 MB of it linked in; for Android, ort-sys offers only
`aarch64-linux-android+nnapi`/`x86_64-linux-android+nnapi` prebuilts (1.31), else build ONNX
Runtime with its CMake (minimal build with only these operators would be much smaller) or
`load-dynamic` the AAR's `libonnxruntime.so` (36 MB arm64) as the app ships today. tract cross
compiles with `cargo build --target aarch64-linux-android` and the NDK linker only.

## Recommendation

**tract by default, with ort as an optional cargo feature behind the same `OcrModel` trait.**

- tract runs both models unchanged, agrees with ONNX Runtime to ~1e-4 and gives the same text on
  every test line; it's pure Rust (no C++ toolchain, no 100 MB prebuilt download, no libstdc++),
  so the Android build stays `cargo` + NDK linker, and it fits the "builds in years" goal.
- It costs speed: the detector ~1.1-1.6x ort, the recognizer (symbolic width) ~1.35x ort on one
  thread and ~2x at 4 threads. On a phone (3-6x slower than this desktop) a text-heavy screenshot
  like p1 would go from ~2-4 s (ort, as today) to ~5-10 s with tract read the Kotlin way. That's
  too slow as it is, so the port should:
  1. read the lines **in parallel**, one single-threaded tract state per worker sharing the
     symbolic recognizer plan (measured: within ~1.0-1.3x of ort's sequential pipeline);
  2. keep a **small cache of detector plans per input size** (one or two for a phone's screen),
     and make the screen's plan in the background when the app starts, so the first OCR doesn't
     pay ~185 ms (desktop; ~0.5-1 s on a phone) for it;
  3. not cache recognizer plans per width (20 MB and ~200 ms each); if the recognizer remains the
     bottleneck, try width buckets (multiples of 64) with a bounded LRU and check the text stays
     the same.
- Keep an `ort` feature (it's ~40 lines here) for the desktop build and as the fallback if a
  real phone shows tract too slow. **Check on a real arm64 phone before deciding for good**:
  tract's NEON kernels and ONNX Runtime's MLAS differ from x86 here, and this machine was loaded.

Disk: the `target/` of this crate is ~1.4 GB (release only; the debug build was 6.5 GB and was
deleted); ort-sys's download cache `~/.cache/ort.pyke.io` is 107 MB.
