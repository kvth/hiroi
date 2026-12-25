//! Builds the C++ of Hiroi's on-device translation (CMakeLists.txt) for the features on: slimt
//! with its libraries, llama.cpp, and the C shims over them (app/src/main/cpp).
//!
//! The sources are GitHub's archives at the commits the Android build takes them at
//! (app/build.gradle.kts's nativeSources), each checked against its SHA-256 and kept in
//! `$HIROI_NATIVE_SOURCES` (else `$XDG_CACHE_HOME/hiroi/native-sources`, else
//! `~/.cache/hiroi/native-sources`) as `<sha256>.tar.gz`: downloaded with curl the first time, so
//! a build without the network needs them put there. Unpacked into OUT_DIR, slimt's libraries as
//! its git submodules would be.
//!
//! What CMake makes is static libraries, put together into one (`ar`'s MRI script), which Rust
//! links with the C++ library. With `HIROI_GGML_VARIANTS=1` llama.cpp is shared libraries instead,
//! with ggml's CPU backend once per processor family beside them (`DEP_HIROI_TRANSLATION_LIB`
//! tells the app's build where they are).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// An archive: its URL, SHA-256, and the folder it's unpacked into
struct Source {
    url: &'static str,
    sha256: &'static str,
    dir: &'static str,
}

/// DavidVentura's slimt, which runs Firefox's newer models (two vocabularies, more layers), with
/// the libraries it builds with
const SLIMT: [Source; 4] = [
    Source {
        url: "https://github.com/DavidVentura/slimt/archive/fdc0f98706b193bf17cb419f2fe08bf1d9913607.tar.gz",
        sha256: "b49c8d3b9fc2294cfbc0619e04334b381a017a14cd6c4cc2b92df88452811072",
        dir: "slimt",
    },
    Source {
        url: "https://github.com/browsermt/sentencepiece/archive/8cbdf13794284c30877936f91c6f31e2c1d5aef7.tar.gz",
        sha256: "9886d4590faaae5f795ed2e4991f109d84ea3d18f84e7012adc70f969bbd7bf1",
        dir: "slimt/3rd-party/sentencepiece",
    },
    Source {
        url: "https://github.com/google/ruy/archive/c04e5e52ae6b144f74ac032652e3c538bda15c9b.tar.gz",
        sha256: "b28e82104e1f13c4377ee8709a4f46aef84c2337a3e6b4928badf0fa1dfa2618",
        dir: "slimt/3rd-party/ruy",
    },
    Source {
        url: "https://github.com/pytorch/cpuinfo/archive/082deffc80ce517f81dc2f3aebe6ba671fcd09c9.tar.gz",
        sha256: "4379348ec3127b37e854a0a66f85ea1d3c606e5f3a6dce235dc9c69ce663c026",
        dir: "slimt/3rd-party/ruy/third_party/cpuinfo",
    },
];

/// llama.cpp's release b13171, for LFM2
const LLAMA: Source = Source {
    url: "https://github.com/ggml-org/llama.cpp/archive/refs/tags/b13171.tar.gz",
    sha256: "87436fb8d5c089eb4949cb6cc5374108dfb30617b9f57cf4f886295cc4133499",
    dir: "llama.cpp",
};

fn main() {
    let slimt = std::env::var_os("CARGO_FEATURE_SLIMT").is_some();
    let lfm2 = std::env::var_os("CARGO_FEATURE_LFM2").is_some();
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let shims = manifest.join("../../../app/src/main/cpp");
    println!("cargo:rerun-if-changed=CMakeLists.txt");
    for file in ["hiroi_translation.h", "slimt_c.cpp", "llm_c.cpp"] {
        println!("cargo:rerun-if-changed={}", shims.join(file).display());
    }
    println!("cargo:rerun-if-env-changed=HIROI_NATIVE_SOURCES");
    println!("cargo:rerun-if-env-changed=HIROI_GGML_VARIANTS");
    if !slimt && !lfm2 {
        return;
    }
    let variants = lfm2 && std::env::var("HIROI_GGML_VARIANTS").is_ok_and(|it| it == "1");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let sources = out.join("sources");
    let mut wanted: Vec<&Source> = Vec::new();
    if slimt {
        wanted.extend(SLIMT.iter());
    }
    if lfm2 {
        wanted.push(&LLAMA);
    }
    // slimt before its libraries, which go inside it
    wanted.sort_by_key(|it| it.dir.len());
    for source in wanted {
        unpack(source, &archive(source), &sources.join(source.dir));
    }

    let on = |it: bool| if it { "ON" } else { "OFF" };
    let built = cmake::Config::new(&manifest)
        .profile("Release")
        .define("HIROI_SHIMS_DIR", &shims)
        .define("SLIMT_SOURCE_DIR", sources.join("slimt"))
        .define("LLAMA_SOURCE_DIR", sources.join("llama.cpp"))
        .define("HIROI_SLIMT", on(slimt))
        .define("HIROI_LFM2", on(lfm2))
        .define("HIROI_GGML_VARIANTS", on(variants))
        .build_target("hiroi_translation_c")
        .build();
    let build = built.join("build");

    // Every static library CMake made is the shims' or one they need (nothing else is built)
    let mut libraries = Vec::new();
    find(&build, &mut |path| {
        if path.extension().is_some_and(|it| it == "a") {
            libraries.push(path.to_path_buf());
        }
    });
    libraries.sort();
    let lib = out.join("lib");
    fs::create_dir_all(&lib).unwrap();
    let merged = lib.join("libhiroi_translation_native.a");
    let _ = fs::remove_file(&merged);
    let mut script = format!("create {}\n", merged.display());
    for library in &libraries {
        script += &format!("addlib {}\n", library.display());
    }
    script += "save\nend\n";
    let mut ar = Command::new(std::env::var("AR").unwrap_or_else(|_| "ar".into()))
        .arg("-M")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("ar");
    use std::io::Write;
    ar.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(ar.wait().unwrap().success(), "ar couldn't put the libraries together");

    println!("cargo:rustc-link-search=native={}", lib.display());
    println!("cargo:rustc-link-lib=static=hiroi_translation_native");
    if variants {
        // llama.cpp's shared libraries, and ggml's CPU backends beside them
        let bin = build.join("bin");
        println!("cargo:rustc-link-search=native={}", bin.display());
        for name in ["llama", "ggml", "ggml-base"] {
            println!("cargo:rustc-link-lib=dylib={name}");
        }
        println!("cargo:lib={}", bin.display());
    }
    println!("cargo:rustc-link-lib=dylib=stdc++");
}

/// Where `source`'s archive is, downloaded first if it isn't there as it should be
fn archive(source: &Source) -> PathBuf {
    let dir = std::env::var_os("HIROI_NATIVE_SOURCES")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(|it| PathBuf::from(it).join("hiroi/native-sources")))
        .or_else(|| std::env::var_os("HOME").map(|it| PathBuf::from(it).join(".cache/hiroi/native-sources")))
        .expect("HIROI_NATIVE_SOURCES, XDG_CACHE_HOME or HOME");
    let file = dir.join(format!("{}.tar.gz", source.sha256));
    if file.is_file() && sha256(&file) == source.sha256 {
        return file;
    }
    fs::create_dir_all(&dir).unwrap();
    let part = file.with_extension("part");
    let status = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(&part)
        .arg(source.url)
        .status()
        .expect("curl, to download the sources (or put them in HIROI_NATIVE_SOURCES)");
    assert!(status.success(), "couldn't download {}", source.url);
    let hash = sha256(&part);
    if hash != source.sha256 {
        let _ = fs::remove_file(&part);
        panic!("{}: SHA-256 is {hash}, not {}", source.url, source.sha256);
    }
    fs::rename(&part, &file).unwrap();
    file
}

fn sha256(file: &Path) -> String {
    let mut hasher = Sha256::new();
    let mut input = fs::File::open(file).unwrap();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let n = input.read(&mut buffer).unwrap();
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// `archive` into `dir` without its top folder (GitHub's archives have everything in one, named
/// after the repository and commit), unless it's there already
fn unpack(source: &Source, archive: &Path, dir: &Path) {
    let mark = dir.join(".hiroi-sha256");
    if fs::read_to_string(&mark).is_ok_and(|it| it == source.sha256) {
        return;
    }
    if source.dir == "slimt" && dir.exists() {
        fs::remove_dir_all(dir).unwrap();
    }
    fs::create_dir_all(dir).unwrap();
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(dir)
        .arg("--strip-components=1")
        .status()
        .expect("tar");
    assert!(status.success(), "couldn't unpack {}", archive.display());
    fs::write(mark, source.sha256).unwrap();
}

fn find(dir: &Path, each: &mut dyn FnMut(&Path)) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find(&path, each);
        } else {
            each(&path);
        }
    }
}
