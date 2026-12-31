//! Hiroi's on-device translation, as the Android app has it: Firefox's translation models run by
//! slimt ([slimt], feature `slimt`) and LFM2 run by llama.cpp ([llm], feature `lfm2`), through the
//! C shims in app/src/main/cpp (hiroi_translation.h), whose functions are declared here by hand.
//!
//! The handles aren't thread-safe: each is `Send`, not `Sync`, and is used from one thread (the
//! app keeps each on a worker thread of its own). Everything here blocks.

use std::fmt;

/// Why the C++ failed, as it says it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// The room the shims get to say why they failed
#[cfg(any(feature = "slimt", feature = "lfm2"))]
const ERROR_SIZE: usize = 512;

#[cfg(any(feature = "slimt", feature = "lfm2"))]
fn error_of(buffer: &[u8]) -> Error {
    let end = buffer.iter().position(|it| *it == 0).unwrap_or(buffer.len());
    let text = String::from_utf8_lossy(&buffer[..end]).into_owned();
    Error(if text.is_empty() { "failed".into() } else { text })
}

#[cfg(any(feature = "slimt", feature = "lfm2"))]
fn c_path(path: &std::path::Path) -> Result<std::ffi::CString, Error> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| Error(format!("{}: a NUL in the path", path.display())))
}

/// Firefox's translation models, run by slimt
#[cfg(feature = "slimt")]
#[allow(unsafe_code)]
pub mod slimt {
    use std::ffi::{c_char, c_int, c_void};
    use std::path::Path;
    use std::ptr::NonNull;

    use super::{ERROR_SIZE, Error, c_path, error_of};

    #[repr(C)]
    struct RawService {
        _private: [u8; 0],
    }

    #[repr(C)]
    struct RawModel {
        _private: [u8; 0],
    }

    type Each = unsafe extern "C" fn(user: *mut c_void, index: usize, text: *const c_char, length: usize);

    unsafe extern "C" {
        fn hiroi_slimt_service_new(error: *mut c_char, error_size: usize) -> *mut RawService;
        fn hiroi_slimt_service_free(service: *mut RawService);
        fn hiroi_slimt_model_new(
            model: *const c_char,
            vocabulary: *const c_char,
            target_vocabulary: *const c_char,
            shortlist: *const c_char,
            error: *mut c_char,
            error_size: usize,
        ) -> *mut RawModel;
        fn hiroi_slimt_model_free(model: *mut RawModel);
        fn hiroi_slimt_translate(
            service: *mut RawService,
            model: *mut RawModel,
            pivot: *mut RawModel,
            texts: *const *const c_char,
            lengths: *const usize,
            count: usize,
            each: Each,
            user: *mut c_void,
            error: *mut c_char,
            error_size: usize,
        ) -> c_int;
    }

    /// slimt's translator: one worker, no cache
    pub struct Service(NonNull<RawService>);

    // Used from one thread at a time (`&mut self`), as slimt wants
    unsafe impl Send for Service {}

    /// A language pair's model, loaded
    pub struct Model(NonNull<RawModel>);

    unsafe impl Send for Model {}

    impl Service {
        pub fn new() -> Result<Service, Error> {
            let mut error = [0u8; ERROR_SIZE];
            // SAFETY: the buffer is ERROR_SIZE bytes
            let raw = unsafe { hiroi_slimt_service_new(error.as_mut_ptr().cast(), ERROR_SIZE) };
            NonNull::new(raw).map(Service).ok_or_else(|| error_of(&error))
        }

        /// Each of `texts` by `model`, and then by `pivot` if there's one (Japanese → English →
        /// German), in one go
        pub fn translate(&mut self, model: &mut Model, pivot: Option<&mut Model>, texts: &[&str]) -> Result<Vec<String>, Error> {
            let pointers: Vec<*const c_char> = texts.iter().map(|it| it.as_ptr().cast()).collect();
            let lengths: Vec<usize> = texts.iter().map(|it| it.len()).collect();
            let mut out: Vec<Option<String>> = vec![None; texts.len()];
            unsafe extern "C" fn each(user: *mut c_void, index: usize, text: *const c_char, length: usize) {
                // SAFETY: `user` is `out`, alive for the call; `text` has `length` bytes
                let out = unsafe { &mut *user.cast::<Vec<Option<String>>>() };
                let bytes = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), length) };
                if let Some(slot) = out.get_mut(index) {
                    *slot = Some(String::from_utf8_lossy(bytes).into_owned());
                }
            }
            let mut error = [0u8; ERROR_SIZE];
            let pivot = pivot.map_or(std::ptr::null_mut(), |it| it.0.as_ptr());
            // SAFETY: the handles are alive and ours alone; the texts and lengths are `texts.len()` long
            let failed = unsafe {
                hiroi_slimt_translate(
                    self.0.as_ptr(),
                    model.0.as_ptr(),
                    pivot,
                    pointers.as_ptr(),
                    lengths.as_ptr(),
                    texts.len(),
                    each,
                    (&mut out as *mut Vec<Option<String>>).cast(),
                    error.as_mut_ptr().cast(),
                    ERROR_SIZE,
                )
            };
            if failed != 0 {
                return Err(error_of(&error));
            }
            out.into_iter()
                .map(|it| it.ok_or_else(|| Error("slimt gave fewer translations than texts".into())))
                .collect()
        }
    }

    impl Drop for Service {
        fn drop(&mut self) {
            // SAFETY: made by hiroi_slimt_service_new, freed once
            unsafe { hiroi_slimt_service_free(self.0.as_ptr()) }
        }
    }

    impl Model {
        /// A model from its files; `target_vocabulary` only where the model has one for each language
        pub fn load(model: &Path, vocabulary: &Path, target_vocabulary: Option<&Path>, shortlist: &Path) -> Result<Model, Error> {
            let model = c_path(model)?;
            let vocabulary = c_path(vocabulary)?;
            let target = target_vocabulary.map(c_path).transpose()?;
            let shortlist = c_path(shortlist)?;
            let mut error = [0u8; ERROR_SIZE];
            // SAFETY: NUL-terminated paths (or NULL for no target vocabulary), the buffer ERROR_SIZE bytes
            let raw = unsafe {
                hiroi_slimt_model_new(
                    model.as_ptr(),
                    vocabulary.as_ptr(),
                    target.as_ref().map_or(std::ptr::null(), |it| it.as_ptr()),
                    shortlist.as_ptr(),
                    error.as_mut_ptr().cast(),
                    ERROR_SIZE,
                )
            };
            NonNull::new(raw).map(Model).ok_or_else(|| error_of(&error))
        }
    }

    impl Drop for Model {
        fn drop(&mut self) {
            // SAFETY: made by hiroi_slimt_model_new, freed once
            unsafe { hiroi_slimt_model_free(self.0.as_ptr()) }
        }
    }
}

/// LFM2 (or another chat model in a GGUF file), run by llama.cpp
#[cfg(feature = "lfm2")]
#[allow(unsafe_code)]
pub mod llm {
    use std::ffi::{c_char, c_int, c_void};
    use std::path::Path;
    use std::ptr::NonNull;

    use super::{ERROR_SIZE, Error, c_path, error_of};

    #[repr(C)]
    struct RawLlm {
        _private: [u8; 0],
    }

    type Piece = unsafe extern "C" fn(user: *mut c_void, piece: *const c_char, length: usize) -> c_int;
    type Next = unsafe extern "C" fn(user: *mut c_void, only_waited: c_int, text: *mut *const c_char, length: *mut usize) -> c_int;
    type Waited = unsafe extern "C" fn(user: *mut c_void, index: usize) -> c_int;
    type PieceOf = unsafe extern "C" fn(user: *mut c_void, index: usize, piece: *const c_char, length: usize) -> c_int;
    type End = unsafe extern "C" fn(user: *mut c_void, index: usize, error: *const c_char) -> c_int;

    unsafe extern "C" {
        fn hiroi_llm_init(backends: *const c_char);
        fn hiroi_llm_load(
            path: *const c_char,
            threads: c_int,
            at_once: c_int,
            error: *mut c_char,
            error_size: usize,
        ) -> *mut RawLlm;
        fn hiroi_llm_free(llm: *mut RawLlm);
        fn hiroi_llm_generate(
            llm: *mut RawLlm,
            system: *const c_char,
            system_length: usize,
            text: *const c_char,
            text_length: usize,
            max_tokens: c_int,
            on_piece: Piece,
            user: *mut c_void,
            error: *mut c_char,
            error_size: usize,
        ) -> c_int;
        fn hiroi_llm_generate_each(
            llm: *mut RawLlm,
            system: *const c_char,
            system_length: usize,
            max_tokens: c_int,
            next: Next,
            waited: Waited,
            on_piece: PieceOf,
            on_end: End,
            user: *mut c_void,
            error: *mut c_char,
            error_size: usize,
        ) -> c_int;
    }

    /// Up to the last whole character of `bytes` (a token may end within one)
    fn whole(bytes: &[u8]) -> &str {
        match std::str::from_utf8(bytes) {
            Ok(text) => text,
            // SAFETY: valid up to there
            Err(error) => unsafe { std::str::from_utf8_unchecked(&bytes[..error.valid_up_to()]) },
        }
    }

    #[cfg(hiroi_ggml_v3)]
    unsafe extern "C" {
        fn hiroi_llm_use_x86_64_v3(on: c_int);
    }

    /// llama.cpp's backends, once, before the first [Llm::load]: `backends` is the folder of ggml's
    /// CPU backends where they're libraries of their own (a build with HIROI_GGML_VARIANTS), else None
    pub fn init(backends: Option<&Path>) {
        // SAFETY: a plain setter, read when llama.cpp starts below
        #[cfg(hiroi_ggml_v3)]
        unsafe {
            hiroi_llm_use_x86_64_v3(c_int::from(cpu_code() == CpuCode::X86_64V3))
        }
        let backends = backends.and_then(|it| c_path(it).ok());
        // SAFETY: a NUL-terminated path or NULL; the shim does it once
        unsafe { hiroi_llm_init(backends.as_ref().map_or(std::ptr::null(), |it| it.as_ptr())) }
    }

    /// Which of ggml's CPU code runs LFM2
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum CpuCode {
        /// x86-64 with AVX and F16C (or the platform's own)
        Base,
        /// x86-64-v3: AVX2, FMA, F16C, BMI2, where the processor has them (a build with both)
        X86_64V3,
        /// ggml's CPU backends as libraries, the best one chosen by ggml (HIROI_GGML_VARIANTS)
        Variants,
    }

    /// The CPU code [init] chooses: x86-64-v3's where the build has it and the processor runs it,
    /// unless `HIROI_GGML_CPU=base` (to compare the two)
    pub fn cpu_code() -> CpuCode {
        #[cfg(hiroi_ggml_v3)]
        {
            let v3 = std::arch::is_x86_feature_detected!("avx2")
                && std::arch::is_x86_feature_detected!("fma")
                && std::arch::is_x86_feature_detected!("f16c")
                && std::arch::is_x86_feature_detected!("bmi1")
                && std::arch::is_x86_feature_detected!("bmi2");
            if v3 && std::env::var("HIROI_GGML_CPU").as_deref() != Ok("base") {
                return CpuCode::X86_64V3;
            }
        }
        if cfg!(hiroi_ggml_variants) {
            CpuCode::Variants
        } else {
            CpuCode::Base
        }
    }

    /// A model loaded, with its context
    pub struct Llm(NonNull<RawLlm>);

    // Used from one thread at a time (`&mut self`)
    unsafe impl Send for Llm {}

    impl Llm {
        /// The model in the GGUF file at `path`, mapped into memory, run with `threads` threads,
        /// with room for up to `at_once` texts at once
        pub fn load(path: &Path, threads: usize, at_once: usize) -> Result<Llm, Error> {
            init(None);
            let path = c_path(path)?;
            let mut error = [0u8; ERROR_SIZE];
            // SAFETY: a NUL-terminated path, the buffer ERROR_SIZE bytes
            let raw = unsafe {
                hiroi_llm_load(
                    path.as_ptr(),
                    threads.clamp(1, 64) as c_int,
                    at_once.clamp(1, 16) as c_int,
                    error.as_mut_ptr().cast(),
                    ERROR_SIZE,
                )
            };
            NonNull::new(raw).map(Llm).ok_or_else(|| error_of(&error))
        }

        /// The model's answer to `system` and `text`, greedily, at most `max_tokens` tokens;
        /// `on_text` gets the answer so far as it grows (whole characters only), and stops it by
        /// returning false
        pub fn generate(
            &mut self,
            system: &str,
            text: &str,
            max_tokens: usize,
            on_text: &mut dyn FnMut(&str) -> bool,
        ) -> Result<String, Error> {
            struct State<'a> {
                bytes: Vec<u8>,
                on_text: &'a mut dyn FnMut(&str) -> bool,
            }
            unsafe extern "C" fn piece(user: *mut c_void, piece: *const c_char, length: usize) -> c_int {
                // SAFETY: `user` is the State, alive for the call; `piece` has `length` bytes
                let State { bytes, on_text } = unsafe { &mut *user.cast::<State<'_>>() };
                bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(piece.cast::<u8>(), length) });
                // A character may be split between two pieces: up to the last whole one
                let whole = whole(bytes);
                // A panic mustn't unwind into C++: it stops the answer
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| on_text(whole))) {
                    Ok(true) => 0,
                    _ => 1,
                }
            }
            let mut state = State {
                bytes: Vec::new(),
                on_text,
            };
            let mut error = [0u8; ERROR_SIZE];
            // SAFETY: the handle is alive and ours alone; the texts with their lengths; `state` outlives the call
            let failed = unsafe {
                hiroi_llm_generate(
                    self.0.as_ptr(),
                    system.as_ptr().cast(),
                    system.len(),
                    text.as_ptr().cast(),
                    text.len(),
                    max_tokens.min(c_int::MAX as usize) as c_int,
                    piece,
                    (&mut state as *mut State<'_>).cast(),
                    error.as_mut_ptr().cast(),
                    ERROR_SIZE,
                )
            };
            if failed != 0 {
                return Err(error_of(&error));
            }
            Ok(String::from_utf8_lossy(&state.bytes).into_owned())
        }

        /// The model's answers to `system` and each text `next` gives (None for none now), as
        /// [Llm::generate]'s, up to [Llm::load]'s `at_once` at a time: `next` is asked whenever
        /// there's room for a text, so one it has later joins those being translated; asked with
        /// true, only for one someone waits for. While `waited` is true of any, the others stand
        /// still, and one waited for has room unless as many others are. The texts are numbered in
        /// the order `next` gave them: `on_text` gets a text's answer so far as it grows (whole
        /// characters only), and ends it by returning false; `on_end` gets each one's answer when
        /// it's done, or why it has none, and stops them all by returning false. Returns once
        /// `next` has none and every text is done.
        pub fn generate_each(
            &mut self,
            system: &str,
            max_tokens: usize,
            next: &mut dyn FnMut(bool) -> Option<String>,
            waited: &mut dyn FnMut(usize) -> bool,
            on_text: &mut dyn FnMut(usize, &str) -> bool,
            on_end: &mut dyn FnMut(usize, Result<String, Error>) -> bool,
        ) -> Result<(), Error> {
            struct State<'a> {
                next: &'a mut dyn FnMut(bool) -> Option<String>,
                waited: &'a mut dyn FnMut(usize) -> bool,
                on_text: &'a mut dyn FnMut(usize, &str) -> bool,
                on_end: &'a mut dyn FnMut(usize, Result<String, Error>) -> bool,
                text: String,
                answers: Vec<Vec<u8>>,
            }
            // A panic mustn't unwind into C++: it counts as none, or as stopping
            unsafe extern "C" fn next_text(
                user: *mut c_void,
                only_waited: c_int,
                text: *mut *const c_char,
                length: *mut usize,
            ) -> c_int {
                // SAFETY: `user` is the State, alive for the call; `text` and `length` are the shim's
                let state = unsafe { &mut *user.cast::<State<'_>>() };
                let Ok(Some(given)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (state.next)(only_waited != 0))) else {
                    return 0;
                };
                state.text = given;
                state.answers.push(Vec::new());
                // SAFETY: the shim's pointers; the text stays in `state` until the next call
                unsafe {
                    *text = state.text.as_ptr().cast();
                    *length = state.text.len();
                }
                1
            }
            unsafe extern "C" fn waited_of(user: *mut c_void, index: usize) -> c_int {
                // SAFETY: `user` is the State, alive for the call
                let state = unsafe { &mut *user.cast::<State<'_>>() };
                let waited = &mut state.waited;
                c_int::from(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| waited(index))).unwrap_or(false))
            }
            unsafe extern "C" fn piece_of(user: *mut c_void, index: usize, piece: *const c_char, length: usize) -> c_int {
                // SAFETY: `user` is the State, alive for the call; `piece` has `length` bytes
                let state = unsafe { &mut *user.cast::<State<'_>>() };
                let Some(bytes) = state.answers.get_mut(index) else { return 1 };
                bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(piece.cast::<u8>(), length) });
                let so_far = whole(bytes);
                let on_text = &mut state.on_text;
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| on_text(index, so_far))) {
                    Ok(true) => 0,
                    _ => 1,
                }
            }
            unsafe extern "C" fn end_of(user: *mut c_void, index: usize, error: *const c_char) -> c_int {
                // SAFETY: `user` is the State, alive for the call; `error` NULL or NUL-terminated
                let state = unsafe { &mut *user.cast::<State<'_>>() };
                let answer = if error.is_null() {
                    let bytes = state.answers.get_mut(index).map(std::mem::take).unwrap_or_default();
                    Ok(String::from_utf8_lossy(&bytes).into_owned())
                } else {
                    Err(Error(unsafe { std::ffi::CStr::from_ptr(error) }.to_string_lossy().into_owned()))
                };
                let on_end = &mut state.on_end;
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| on_end(index, answer))) {
                    Ok(true) => 0,
                    _ => 1,
                }
            }
            let mut state = State {
                next,
                waited,
                on_text,
                on_end,
                text: String::new(),
                answers: Vec::new(),
            };
            let mut error = [0u8; ERROR_SIZE];
            // SAFETY: the handle is alive and ours alone; the system prompt with its length; `state` outlives the call
            let failed = unsafe {
                hiroi_llm_generate_each(
                    self.0.as_ptr(),
                    system.as_ptr().cast(),
                    system.len(),
                    max_tokens.min(c_int::MAX as usize) as c_int,
                    next_text,
                    waited_of,
                    piece_of,
                    end_of,
                    (&mut state as *mut State<'_>).cast(),
                    error.as_mut_ptr().cast(),
                    ERROR_SIZE,
                )
            };
            if failed != 0 {
                return Err(error_of(&error));
            }
            Ok(())
        }
    }

    impl Drop for Llm {
        fn drop(&mut self) {
            // SAFETY: made by hiroi_llm_load, freed once
            unsafe { hiroi_llm_free(self.0.as_ptr()) }
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(any(feature = "slimt", feature = "lfm2"))]
    #[test]
    fn errors_are_the_shims_text() {
        let mut buffer = [0u8; 16];
        buffer[..5].copy_from_slice(b"Oops!");
        assert_eq!(super::error_of(&buffer).0, "Oops!");
        assert_eq!(super::error_of(&[0u8; 4]).0, "failed");
    }

    /// With `HIROI_FIREFOX_MODEL` (a folder with Firefox's ja→en model, lex and vocab)
    #[cfg(feature = "slimt")]
    #[test]
    fn firefox_translates() {
        use crate::slimt::{Model, Service};
        let Some(dir) = std::env::var_os("HIROI_FIREFOX_MODEL").map(std::path::PathBuf::from) else {
            return;
        };
        let mut model = Model::load(&dir.join("model"), &dir.join("vocab"), None, &dir.join("lex")).unwrap();
        let out = Service::new()
            .unwrap()
            .translate(&mut model, None, &["毎日、日本語を勉強しています。", "𠮷野家"])
            .unwrap();
        assert_eq!(out.len(), 2);
        assert!(out[0].contains("Japanese"), "{out:?}");
        assert!(Model::load(&dir.join("missing"), &dir.join("vocab"), None, &dir.join("lex")).is_err());
    }

    /// With `HIROI_LFM2_MODEL` (LFM2-350M-ENJP-MT's GGUF)
    #[cfg(feature = "lfm2")]
    #[test]
    fn lfm2_translates_as_it_grows() {
        use crate::llm::Llm;
        let Some(path) = std::env::var_os("HIROI_LFM2_MODEL").map(std::path::PathBuf::from) else {
            return;
        };
        crate::llm::init(None);
        let mut llm = Llm::load(&path, 4, 4).unwrap();
        let mut grown = Vec::new();
        let out = llm
            .generate(
                "Translate to English.",
                "毎日、日本語を勉強しています。",
                64,
                &mut |so_far| {
                    grown.push(so_far.to_owned());
                    true
                },
            )
            .unwrap();
        assert!(out.contains("Japanese"), "{out}");
        assert_eq!(grown.last(), Some(&out));
        // Stopped after the first piece
        let first = llm
            .generate("Translate to English.", "毎日、日本語を勉強しています。", 64, &mut |_| false)
            .unwrap();
        assert!(first.len() < out.len());
    }

    /// With `HIROI_LFM2_MODEL`: several at once, each as alone, one given while the others are translated
    #[cfg(feature = "lfm2")]
    #[test]
    fn lfm2_translates_several_at_once_as_alone() {
        use crate::llm::Llm;
        let Some(path) = std::env::var_os("HIROI_LFM2_MODEL").map(std::path::PathBuf::from) else {
            return;
        };
        let texts = [
            "毎日、日本語を勉強しています。",
            "ちょっと待って、今行くから！",
            "桜が満開で、公園は花見客でいっぱいだった。",
            "設定を保存しますか？",
            "彼は何も言わずに部屋を出ていった。",
        ];
        // As the app: x86-64-v3's code where the processor runs it (HIROI_GGML_CPU=base: the other)
        crate::llm::init(None);
        let mut llm = Llm::load(&path, 4, 4).unwrap();
        let alone: Vec<String> = texts
            .iter()
            .map(|text| llm.generate("Translate to English.", text, 64, &mut |_| true).unwrap())
            .collect();
        let mut given = texts.iter().take(4).map(|it| it.to_string()).collect::<Vec<_>>().into_iter();
        let mut answers = vec![String::new(); texts.len()];
        let mut grown = vec![0; texts.len()];
        let ended = std::cell::Cell::new(0);
        let mut late = Some(texts[4].to_string());
        llm.generate_each(
            "Translate to English.",
            64,
            // The last one only once one is done
            &mut |_| given.next().or_else(|| if ended.get() > 0 { late.take() } else { None }),
            &mut |_| true,
            &mut |index, _| {
                grown[index] += 1;
                true
            },
            &mut |index, answer| {
                answers[index] = answer.unwrap();
                ended.set(ended.get() + 1);
                true
            },
        )
        .unwrap();
        assert_eq!(alone, answers);
        assert!(grown.iter().all(|it| *it > 0), "{grown:?}");
        // Stopped by on_end after the first
        let mut count = 0;
        let mut given = texts.iter().map(|it| it.to_string()).collect::<Vec<_>>().into_iter();
        llm.generate_each("Translate to English.", 64, &mut |_| given.next(), &mut |_| true, &mut |_, _| true, &mut |_, _| {
            count += 1;
            false
        })
        .unwrap();
        assert_eq!(1, count);
    }

    /// With `HIROI_LFM2_MODEL`: the background's texts stand still while one is waited for, are put
    /// aside where there's no room, and all come out as alone
    #[cfg(feature = "lfm2")]
    #[test]
    fn lfm2_translates_those_waited_for_first() {
        use crate::llm::Llm;
        use std::cell::{Cell, RefCell};
        let Some(path) = std::env::var_os("HIROI_LFM2_MODEL").map(std::path::PathBuf::from) else {
            return;
        };
        let background = [
            "桜が満開で、公園は花見客でいっぱいだった。",
            "彼は何も言わずに部屋を出ていった。",
            "駅前に新しくできた喫茶店で、友達と二時間も話し込んでしまった。",
        ];
        let tapped = ["毎日、日本語を勉強しています。", "ちょっと待って、今行くから！", "設定を保存しますか？"];
        crate::llm::init(None);
        // Two at once: the first tapped has to put one aside, the second both
        let mut llm = Llm::load(&path, 4, 2).unwrap();
        let mut alone = |text: &str| llm.generate("Translate to English.", text, 64, &mut |_| true).unwrap();
        let expected: Vec<(String, String)> = background.iter().chain(&tapped).map(|it| (it.to_string(), alone(it))).collect();

        let mut left = background.iter();
        // Tapped after the background's fifth piece, all three together
        let mut waiting = tapped.iter();
        let pieces = Cell::new(0);
        let taken: RefCell<Vec<&str>> = RefCell::default();
        let ended: RefCell<Vec<(String, String)>> = RefCell::default();
        let after_tap = Cell::new(0);
        let is_tapped = |text: &str| tapped.contains(&text);
        llm.generate_each(
            "Translate to English.",
            64,
            &mut |only_waited| {
                let tap = if pieces.get() >= 5 { waiting.next() } else { None };
                let next = tap.or_else(|| if only_waited { None } else { left.next() })?;
                taken.borrow_mut().push(next);
                Some(next.to_string())
            },
            &mut |index| is_tapped(taken.borrow()[index]),
            &mut |index, _| {
                pieces.set(pieces.get() + 1);
                let tapped_ended = ended.borrow().iter().filter(|(it, _)| is_tapped(it)).count();
                let tapped_taken = taken.borrow().iter().filter(|it| is_tapped(it)).count();
                if tapped_taken > tapped_ended && !is_tapped(taken.borrow()[index]) {
                    after_tap.set(after_tap.get() + 1);
                }
                true
            },
            &mut |index, answer| {
                ended.borrow_mut().push((taken.borrow()[index].to_string(), answer.unwrap()));
                true
            },
        )
        .unwrap();
        let ended = ended.into_inner();
        assert_eq!(6, ended.len());
        assert!(ended[..3].iter().all(|(it, _)| is_tapped(it)), "{ended:?}");
        // None of the background's went on while one was waited for
        assert_eq!(0, after_tap.get());
        for (text, answer) in &ended {
            assert_eq!(Some(answer), expected.iter().find(|(it, _)| it == text).map(|it| &it.1), "{text}");
        }
    }

    /// With `HIROI_LFM2_MODEL`: one of the background's that someone waits for later goes first from
    /// then on, also one put aside
    #[cfg(feature = "lfm2")]
    #[test]
    fn lfm2_translates_the_backgrounds_first_once_waited_for() {
        use crate::llm::Llm;
        use std::cell::{Cell, RefCell};
        let Some(path) = std::env::var_os("HIROI_LFM2_MODEL").map(std::path::PathBuf::from) else {
            return;
        };
        let texts = [
            "駅前に新しくできた喫茶店で、友達と二時間も話し込んでしまった。",
            "桜が満開で、公園は花見客でいっぱいだった。",
            "彼は何も言わずに部屋を出ていった。",
        ];
        crate::llm::init(None);
        let mut llm = Llm::load(&path, 4, 1).unwrap();
        let alone: Vec<String> = texts
            .iter()
            .map(|text| llm.generate("Translate to English.", text, 64, &mut |_| true).unwrap())
            .collect();
        // One at once: the third, waited for, puts the first aside, which then is waited for too,
        // before the second
        let pieces = Cell::new(0);
        let given = RefCell::new(Vec::new());
        let ended = RefCell::new(Vec::new());
        llm.generate_each(
            "Translate to English.",
            64,
            &mut |only_waited| {
                let mut given = given.borrow_mut();
                let next = if pieces.get() >= 3 && !given.contains(&2) {
                    2
                } else if only_waited {
                    return None;
                } else {
                    (0..2).find(|it| !given.contains(it))?
                };
                given.push(next);
                Some(texts[next].to_string())
            },
            &mut |index| given.borrow()[index] == 2 || given.borrow()[index] == 0 && !ended.borrow().is_empty(),
            &mut |_, _| {
                pieces.set(pieces.get() + 1);
                true
            },
            &mut |index, answer| {
                ended.borrow_mut().push((given.borrow()[index], answer.unwrap()));
                true
            },
        )
        .unwrap();
        let expected: Vec<(usize, String)> = [2, 0, 1].into_iter().map(|it| (it, alone[it].clone())).collect();
        assert_eq!(expected, ended.into_inner());
    }
}
