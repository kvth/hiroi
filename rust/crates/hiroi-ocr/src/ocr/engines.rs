//! The engines that run OCR's models ([OcrModel]): tract (pure Rust, the `tract` feature, on by
//! default) and ONNX Runtime (the `ort` feature: the apps', its library loaded when the first
//! model is: onnxruntime-android's libonnxruntime.so, the Linux app's beside it).
//!
//! See rust/spikes/ocr-bench/RESULTS.md: tract gives the same text as ONNX Runtime on every test
//! line (outputs within ~1e-4) but is slower, more so for the recognizer, whose input is as wide
//! as each line: it runs one plan made for any width (symbolic), shared by the threads
//! [PaddleOcr] reads lines with. The detector can't have one plan for every size (tract can't
//! prove its feature pyramid's shapes agree, not even for sides that are multiples of 32), so it
//! has a plan per input size, made the first time (~0.2 s here, most of it tract's decluttering,
//! more on a phone): [PaddleOcr::warm_up] makes the screen's ahead and keeps it ahead of the
//! others ([PINNED_PLANS]), so areas read don't push it out. The last [CACHED_PLANS] used are
//! kept, each ~7 MB here (its packed weights).

use std::path::{Path, PathBuf};

#[cfg(any(feature = "tract", feature = "ort"))]
use std::sync::{Arc, Mutex, MutexGuard};

#[allow(unused_imports)]
use crate::ocr::paddle_ocr::{OcrError, OcrModel, PaddleOcr, Tensor};

/// How many detector plans (input sizes) tract keeps, ~7 MB each: a phone's screen upright and
/// turned, and an area's three zooms and one more (an area read again, or one as big)
pub const CACHED_PLANS: usize = 6;

/// How many of the sizes warmed up for ([OcrModel::prepare]: the screen's) are kept ahead of the
/// others, the last ones warmed up for: the screen upright and turned
pub const PINNED_PLANS: usize = 2;

#[derive(Debug)]
pub enum Error {
    Read(PathBuf, std::io::Error),
    Model(PathBuf, String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Read(path, e) => write!(f, "can't read {}: {e}", path.display()),
            Error::Model(path, message) => write!(f, "can't load the model {}: {message}", path.display()),
        }
    }
}

impl std::error::Error for Error {}

/// The model files in `dir` (the build's ocr-models/ocr: det.onnx, rec.onnx, characters.txt)
#[derive(Debug, Clone)]
pub struct ModelFiles {
    pub detector: PathBuf,
    pub recognizer: PathBuf,
    pub characters: PathBuf,
}

impl ModelFiles {
    pub fn in_dir(dir: &Path) -> ModelFiles {
        ModelFiles { detector: dir.join("det.onnx"), recognizer: dir.join("rec.onnx"), characters: dir.join("characters.txt") }
    }

    pub fn read_characters(&self) -> Result<String, Error> {
        std::fs::read_to_string(&self.characters).map_err(|e| Error::Read(self.characters.clone(), e))
    }
}

#[cfg(any(feature = "tract", feature = "ort"))]
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(feature = "tract")]
pub use tract_engine::{TractModel, tract_paddle_ocr, tract_paddle_ocr_from_bytes};

#[cfg(feature = "tract")]
mod tract_engine {
    use super::*;
    use tract_onnx::prelude::{
        Datum, Framework, InferenceFact, InferenceModel, InferenceModelExt, TDim, TVec, TypedRunnableModel, tvec,
    };
    use tract_onnx::tract_core::prelude::RunOptions;
    use tract_onnx::tract_core::prelude::multithread::Executor;

    type Plan = Arc<TypedRunnableModel>;

    /// The recognizer's input height ([PaddleOcr] scales each line to it)
    const REC_HEIGHT: usize = 48;

    /// A model run by tract, on the thread that runs it: tract's own threads need rayon (not
    /// wanted, PORTING.md), and the lines are read in parallel instead.
    pub struct TractModel {
        path: PathBuf,
        kind: Kind,
    }

    enum Kind {
        /// One plan for every input, made for a shape with symbols
        Symbolic(Plan),
        /// A plan per input shape, made when first needed, the last [CACHED_PLANS] used kept,
        /// pinned ones before others. A slot is filled by whoever needs it first; others wait for it.
        PerShape { model: std::boxed::Box<InferenceModel>, plans: Mutex<Plans>, kept: usize },
    }

    type Slot = Arc<Mutex<Option<Plan>>>;

    /// The plans by input shape, most recently used last
    #[derive(Default)]
    struct Plans {
        entries: Vec<Entry>,
        /// Counts pins, so the latest [PINNED_PLANS] stay pinned
        pins: u64,
    }

    struct Entry {
        shape: Vec<usize>,
        slot: Slot,
        /// When it was last warmed up for ([OcrModel::prepare]), 0 if never or no longer pinned
        pinned: u64,
    }

    impl Plans {
        /// `shape`'s slot, made (empty) if it has none, now the most recently used; `pin`: kept
        /// ahead of the others. Past `kept`, the least recently used that isn't pinned is
        /// dropped (a plan being run or made lives on where it's used).
        fn slot(&mut self, shape: &[usize], pin: bool, kept: usize) -> Slot {
            let mut entry = match self.entries.iter().position(|e| e.shape == shape) {
                Some(at) => self.entries.remove(at),
                None => Entry { shape: shape.to_vec(), slot: Arc::new(Mutex::new(None)), pinned: 0 },
            };
            if pin {
                self.pins += 1;
                entry.pinned = self.pins;
                let mut pinned: Vec<u64> = self.entries.iter().map(|e| e.pinned).filter(|&p| p > 0).collect();
                pinned.sort_unstable();
                if pinned.len() >= PINNED_PLANS {
                    let last_unpinned = pinned[pinned.len() - PINNED_PLANS];
                    for e in self.entries.iter_mut().filter(|e| e.pinned > 0 && e.pinned <= last_unpinned) {
                        e.pinned = 0;
                    }
                }
            }
            let slot = Arc::clone(&entry.slot);
            self.entries.push(entry);
            while self.entries.len() > kept {
                let at = self.entries.iter().position(|e| e.pinned == 0).unwrap_or(0);
                self.entries.remove(at);
            }
            slot
        }
    }

    /// PaddleOcr with the models in `dir` run by tract, the recognizer on each of the threads reading lines
    pub fn tract_paddle_ocr(dir: &Path) -> Result<PaddleOcr, Error> {
        let files = ModelFiles::in_dir(dir);
        let characters = files.read_characters()?;
        let detector = TractModel::detector(&files.detector)?;
        let recognizer = TractModel::recognizer(&files.recognizer)?;
        Ok(PaddleOcr::new(Arc::new(detector), Arc::new(recognizer), &characters))
    }

    /// PaddleOcr with the models given as their files' bytes (an Android app's assets, which have
    /// no path), run by tract as [tract_paddle_ocr]'s; `characters` is characters.txt's text
    pub fn tract_paddle_ocr_from_bytes(detector: &[u8], recognizer: &[u8], characters: &str) -> Result<PaddleOcr, Error> {
        let detector = TractModel::detector_from_bytes(Path::new("det.onnx"), detector)?;
        let recognizer = TractModel::recognizer_from_bytes(Path::new("rec.onnx"), recognizer)?;
        Ok(PaddleOcr::new(Arc::new(detector), Arc::new(recognizer), characters))
    }

    impl TractModel {
        /// PaddleOCR's detector: a plan for each picture size
        pub fn detector(path: &Path) -> Result<TractModel, Error> {
            Ok(Self::per_shape_of(path, parse(path)?))
        }

        /// [TractModel::detector] from the model file's bytes; `name` names it in errors
        pub fn detector_from_bytes(name: &Path, bytes: &[u8]) -> Result<TractModel, Error> {
            Ok(Self::per_shape_of(name, parse_bytes(name, bytes)?))
        }

        fn per_shape_of(path: &Path, model: InferenceModel) -> TractModel {
            TractModel { path: path.to_owned(), kind: Kind::PerShape { model: std::boxed::Box::new(model), plans: Mutex::default(), kept: CACHED_PLANS } }
        }

        /// PaddleOCR's recognizer: one plan for lines of any width, [1, 3, 48, w]
        pub fn recognizer(path: &Path) -> Result<TractModel, Error> {
            Self::symbolic(path, &[Some(1), Some(3), Some(REC_HEIGHT), None])
        }

        /// [TractModel::recognizer] from the model file's bytes; `name` names it in errors
        pub fn recognizer_from_bytes(name: &Path, bytes: &[u8]) -> Result<TractModel, Error> {
            Self::symbolic_of(name, parse_bytes(name, bytes)?, &[Some(1), Some(3), Some(REC_HEIGHT), None])
        }

        /// A model with one plan for inputs of `dims`, None where any size goes
        pub fn symbolic(path: &Path, dims: &[Option<usize>]) -> Result<TractModel, Error> {
            Self::symbolic_of(path, parse(path)?, dims)
        }

        fn symbolic_of(path: &Path, model: InferenceModel, dims: &[Option<usize>]) -> Result<TractModel, Error> {
            let error = |e: tract_onnx::prelude::TractError| Error::Model(path.to_owned(), format!("{e:#}"));
            let names = ["n", "c", "h", "w"];
            let shape: TVec<TDim> = dims
                .iter()
                .enumerate()
                .map(|(i, d)| match d {
                    Some(v) => TDim::from(*v as i64),
                    None => TDim::from(model.sym(names.get(i).copied().unwrap_or("d"))),
                })
                .collect();
            let model = model.with_input_fact(0, InferenceFact::dt_shape(f32::datum_type(), shape)).map_err(error)?;
            let plan = model.into_optimized().map_err(error)?.into_runnable_with_options(&options()).map_err(error)?;
            Ok(TractModel { path: path.to_owned(), kind: Kind::Symbolic(plan) })
        }

        /// A model with a plan for each input shape
        pub fn per_shape(path: &Path) -> Result<TractModel, Error> {
            Self::detector(path)
        }

        /// Keeping the plans for `kept` input shapes (at least one) rather than [CACHED_PLANS]
        pub fn with_cached_plans(mut self, kept: usize) -> TractModel {
            if let Kind::PerShape { kept: k, .. } = &mut self.kind {
                *k = kept.max(1);
            }
            self
        }

        /// The plan for `shape`: the one for every shape, or the shape's own, made if it isn't
        /// cached; `pin`: kept ahead of others ([PINNED_PLANS])
        fn plan(&self, shape: &[usize], pin: bool) -> Result<Plan, Error> {
            let (model, plans, kept) = match &self.kind {
                Kind::Symbolic(plan) => return Ok(Arc::clone(plan)),
                Kind::PerShape { model, plans, kept } => (model, plans, *kept),
            };
            let slot = locked(plans).slot(shape, pin, kept);
            let mut plan = locked(&slot);
            if let Some(plan) = &*plan {
                return Ok(Arc::clone(plan));
            }
            let error = |e: tract_onnx::prelude::TractError| Error::Model(self.path.clone(), format!("{e:#}"));
            let fact = InferenceFact::dt_shape(f32::datum_type(), shape.iter().map(|&d| TDim::from(d as i64)).collect::<TVec<_>>());
            let made = model
                .clone()
                .with_input_fact(0, fact)
                .map_err(error)?
                .into_optimized()
                .map_err(error)?
                .into_runnable_with_options(&options())
                .map_err(error)?;
            *plan = Some(Arc::clone(&made));
            Ok(made)
        }

        /// How many input shapes have a plan made (for the tests)
        pub fn cached_plans(&self) -> Vec<Vec<usize>> {
            match &self.kind {
                Kind::Symbolic(_) => Vec::new(),
                Kind::PerShape { plans, .. } => {
                    locked(plans).entries.iter().filter(|e| locked(&e.slot).is_some()).map(|e| e.shape.clone()).collect()
                }
            }
        }
    }

    impl OcrModel for TractModel {
        fn run(&self, input: &[f32], shape: &[usize]) -> Result<Tensor, OcrError> {
            let error = |e: tract_onnx::prelude::TractError| OcrError(format!("{}: {e:#}", self.path.display()));
            let plan = self.plan(shape, false).map_err(|e| OcrError(e.to_string()))?;
            let tensor = tract_onnx::prelude::Tensor::from_shape(shape, input).map_err(error)?;
            let out = plan.run(tvec!(tensor.into())).map_err(error)?;
            let output = out.first().ok_or_else(|| OcrError(format!("{}: no output", self.path.display())))?;
            let values = output.try_as_plain_ram().and_then(|o| o.as_slice::<f32>().map(<[f32]>::to_vec)).map_err(error)?;
            Ok(Tensor { values, shape: output.shape().to_vec() })
        }

        fn prepare(&self, shape: &[usize]) {
            // A failure shows again when the model's run on that shape
            let _ = self.plan(shape, true);
        }
    }

    /// The model without the shapes the file records for its inner values and outputs: they're
    /// in the exporter's own symbols (DynamicDimension.0 for the batch), which then can't be set
    /// to 1 or a size (tract fails to unify them)
    fn parse(path: &Path) -> Result<InferenceModel, Error> {
        onnx().model_for_path(path).map_err(|e| Error::Model(path.to_owned(), format!("{e:#}")))
    }

    /// [parse] from the file's bytes
    fn parse_bytes(name: &Path, bytes: &[u8]) -> Result<InferenceModel, Error> {
        onnx().model_for_read(&mut std::io::Cursor::new(bytes)).map_err(|e| Error::Model(name.to_owned(), format!("{e:#}")))
    }

    fn onnx() -> tract_onnx::Onnx {
        tract_onnx::onnx().with_ignore_value_info(true).with_ignore_output_shapes(true)
    }

    fn options() -> RunOptions {
        // tract's own thread pool needs rayon (not wanted, PORTING.md); lines are read in parallel instead
        RunOptions { executor: Some(Executor::SingleThread), ..Default::default() }
    }
}

#[cfg(feature = "ort")]
pub use ort_engine::{ORT_LIBRARY, OrtModel, ort_paddle_ocr, ort_paddle_ocr_from_bytes, use_ort_library};

#[cfg(feature = "ort")]
mod ort_engine {
    use super::*;
    use ort::environment::Environment;
    use ort::logging::LogLevel;
    use ort::session::builder::SessionBuilder;
    use ort::session::{RunOptions, Session};
    use ort::value::TensorRef;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The ONNX Runtime library loaded when the first model is (`ort`'s load-dynamic, so nothing is
    /// downloaded or linked at build time): this name, which the Android app's libonnxruntime.so
    /// (onnxruntime-android's, in the APK beside libhiroi_android.so) is found by, unless
    /// ORT_DYLIB_PATH names another (on a computer: the onnxruntime jar's linux-x64 library)
    pub const ORT_LIBRARY: &str = "libonnxruntime.so";

    /// A model run by ONNX Runtime: `sessions` of it (a session runs one input at a time; threads
    /// reading lines at once take a free one), each with `threads` of ONNX Runtime's own for an input
    pub struct OrtModel {
        sessions: Vec<Mutex<Session>>,
        next: AtomicUsize,
        /// The model's file, for errors
        path: PathBuf,
        /// Set by [OrtModel::shrinking_after_runs]
        run_options: Option<RunOptions>,
    }

    /// PaddleOcr with the models in `dir` run by ONNX Runtime, as the Kotlin app did: one
    /// session each with `threads` (the cores, at most 4, in its PaddleScreenOcr.kt), lines read one after another
    pub fn ort_paddle_ocr(dir: &Path, threads: usize) -> Result<PaddleOcr, Error> {
        let files = ModelFiles::in_dir(dir);
        let characters = files.read_characters()?;
        let detector = OrtModel::load(&files.detector, 1, threads)?.shrinking_after_runs()?;
        let recognizer = OrtModel::load(&files.recognizer, 1, threads)?;
        Ok(PaddleOcr::new(Arc::new(detector), Arc::new(recognizer), &characters).with_workers(1))
    }

    /// [ort_paddle_ocr] with the models given as their files' bytes (an Android app's assets,
    /// which have no path); `characters` is characters.txt's text
    pub fn ort_paddle_ocr_from_bytes(detector: &[u8], recognizer: &[u8], characters: &str, threads: usize) -> Result<PaddleOcr, Error> {
        let detector = OrtModel::from_bytes(Path::new("det.onnx"), detector, 1, threads)?.shrinking_after_runs()?;
        let recognizer = OrtModel::from_bytes(Path::new("rec.onnx"), recognizer, 1, threads)?;
        Ok(PaddleOcr::new(Arc::new(detector), Arc::new(recognizer), characters).with_workers(1))
    }

    /// The library an app has of its own (the Linux app's, beside the program), see [use_ort_library]
    static LIBRARY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

    /// ONNX Runtime loaded from `path` instead of [ORT_LIBRARY] (ORT_DYLIB_PATH still comes first);
    /// before the first model is loaded
    pub fn use_ort_library(path: PathBuf) {
        let _ = LIBRARY.set(path);
    }

    /// The process's one environment, made (the library loaded) the first time
    fn environment() -> Result<Environment, Error> {
        static ENVIRONMENT: Mutex<Option<Environment>> = Mutex::new(None);
        let mut environment = locked(&ENVIRONMENT);
        if let Some(environment) = &*environment {
            return Ok(environment.clone());
        }
        let library = std::env::var_os("ORT_DYLIB_PATH")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| LIBRARY.get().cloned())
            .unwrap_or_else(|| PathBuf::from(ORT_LIBRARY));
        let error = |e: String| Error::Model(library.clone(), e);
        let made = ort::init_from(&library).map_err(|e| error(e.to_string()))?.build().map_err(|e| error(e.to_string()))?;
        *environment = Some(made.clone());
        Ok(made)
    }

    impl OrtModel {
        pub fn load(path: &Path, sessions: usize, threads: usize) -> Result<OrtModel, Error> {
            Self::made(path, sessions, threads, |builder| builder.commit_from_file(path))
        }

        /// [OrtModel::load] from the model file's bytes; `name` names it in errors
        pub fn from_bytes(name: &Path, bytes: &[u8], sessions: usize, threads: usize) -> Result<OrtModel, Error> {
            Self::made(name, sessions, threads, |builder| builder.commit_from_memory(bytes))
        }

        /// The Kotlin app's session options: `threads` within an operator, its warnings about the
        /// models' unused values not logged; the rest ONNX Runtime's defaults (all graph optimizations,
        /// sequential execution, the CPU memory arena) but memory patterns: they're planned per input
        /// size, and kept a block as big as the largest picture's in the arena for good, about 140 MB
        /// after the test pages, without making reads faster (rust/MEASUREMENTS.md)
        fn made(path: &Path, sessions: usize, threads: usize, commit: impl Fn(&mut SessionBuilder) -> ort::Result<Session>) -> Result<OrtModel, Error> {
            let environment = environment()?;
            let error = |e: ort::Error| Error::Model(path.to_owned(), e.to_string());
            let sessions = (0..sessions.max(1))
                .map(|_| {
                    let mut builder = Session::builder(&environment)
                        .map_err(error)?
                        .with_intra_threads(threads.max(1))
                        .map_err(|e| error(e.into()))?
                        .with_log_level(LogLevel::Error)
                        .map_err(|e| error(e.into()))?
                        .with_memory_pattern(false)
                        .map_err(|e| error(e.into()))?;
                    commit(&mut builder).map(Mutex::new).map_err(error)
                })
                .collect::<Result<Vec<_>, Error>>()?;
            Ok(OrtModel { sessions, next: AtomicUsize::new(0), path: path.to_owned(), run_options: None })
        }

        /// Gives the memory arena's free parts back after each run: for the detector, whose
        /// buffers for a whole screen the arena would otherwise keep (another ~130 MB after the
        /// test pages). Costs about 1% of a page's time; after each line too it cost 3–4% more
        pub fn shrinking_after_runs(mut self) -> Result<OrtModel, Error> {
            let error = |e: ort::Error| Error::Model(self.path.clone(), e.to_string());
            let mut options = RunOptions::new().map_err(error)?;
            options.set("memory.enable_memory_arena_shrinkage", "cpu:0").map_err(error)?;
            self.run_options = Some(options);
            Ok(self)
        }
    }

    impl OcrModel for OrtModel {
        fn run(&self, input: &[f32], shape: &[usize]) -> Result<Tensor, OcrError> {
            let mut session = match self.sessions.iter().find_map(|s| s.try_lock().ok()) {
                Some(free) => free,
                None => locked(&self.sessions[self.next.fetch_add(1, Ordering::Relaxed) % self.sessions.len()]),
            };
            fn error(e: impl std::fmt::Display) -> OcrError {
                OcrError(e.to_string())
            }
            let tensor = TensorRef::from_array_view((shape.to_vec(), input)).map_err(error)?;
            let out = match &self.run_options {
                Some(options) => session.run_with_options(ort::inputs![tensor], options),
                None => session.run(ort::inputs![tensor]),
            }
            .map_err(error)?;
            let (_, output) = out.iter().next().ok_or_else(|| error("no output"))?;
            let (dims, values) = output.try_extract_tensor::<f32>().map_err(error)?;
            Ok(Tensor { values: values.to_vec(), shape: dims.iter().map(|&d| d as usize).collect() })
        }
    }
}
