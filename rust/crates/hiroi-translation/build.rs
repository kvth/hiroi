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
//! links with the C++ library. On x86_64 ggml's CPU backend is in it twice ([x86_64_v3]): for
//! x86-64 with AVX and F16C, and for x86-64-v3, the one the processor runs chosen as LFM2 starts
//! (`HIROI_GGML_V3=0` builds the first alone). With `HIROI_GGML_VARIANTS=1` llama.cpp is shared
//! libraries instead, with ggml's CPU backend once per processor family beside them
//! (`DEP_HIROI_TRANSLATION_LIB` tells the app's build where they are).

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
    println!("cargo:rerun-if-env-changed=HIROI_GGML_V3");
    println!("cargo::rustc-check-cfg=cfg(hiroi_ggml_v3, hiroi_ggml_variants)");
    if !slimt && !lfm2 {
        return;
    }
    let variants = lfm2 && std::env::var("HIROI_GGML_VARIANTS").is_ok_and(|it| it == "1");
    let v3 = lfm2
        && !variants
        && std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|it| it == "x86_64")
        && !std::env::var("HIROI_GGML_V3").is_ok_and(|it| it == "0");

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
        .define("HIROI_GGML_V3", on(v3))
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
    // ggml's CPU backend as it was built, and again for x86-64-v3, each as one object of its own
    let mut objects = Vec::new();
    if v3 {
        let cpu = |libraries: &[PathBuf]| {
            libraries
                .iter()
                .find(|it| it.ends_with("libggml-cpu.a"))
                .cloned()
                .expect("libggml-cpu.a")
        };
        let base = cpu(&libraries);
        libraries.retain(|it| *it != base);
        objects.push(cpu_object(&base, "base", &lib));
        objects.push(cpu_object(&x86_64_v3(&sources.join("llama.cpp"), &out), "v3", &lib));
        println!("cargo:rustc-cfg=hiroi_ggml_v3");
    }
    let merged = lib.join("libhiroi_translation_native.a");
    let _ = fs::remove_file(&merged);
    let mut script = format!("create {}\n", merged.display());
    for library in &libraries {
        script += &format!("addlib {}\n", library.display());
    }
    for object in &objects {
        script += &format!("addmod {}\n", object.display());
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
        println!("cargo:rustc-cfg=hiroi_ggml_variants");
    }
    println!("cargo:rustc-link-lib=dylib=stdc++");
}

/// ggml's CPU backend (libggml-cpu.a) built again, for x86-64-v3: AVX2, FMA, F16C and BMI2, as
/// ggml's own `haswell` variant (its other options as CMakeLists.txt sets them)
fn x86_64_v3(llama: &Path, out: &Path) -> PathBuf {
    let mut config = cmake::Config::new(llama);
    config.profile("Release").out_dir(out.join("ggml-cpu-v3"));
    for option in [
        "LLAMA_BUILD_COMMON",
        "LLAMA_BUILD_TESTS",
        "LLAMA_BUILD_TOOLS",
        "LLAMA_BUILD_EXAMPLES",
        "LLAMA_BUILD_SERVER",
        "LLAMA_BUILD_APP",
        "LLAMA_OPENSSL",
        "LLAMA_CURL",
        "GGML_NATIVE",
        "GGML_OPENMP",
        "GGML_CPU_KLEIDIAI",
        "BUILD_SHARED_LIBS",
        "GGML_AVX512",
        "GGML_AVX_VNNI",
    ] {
        config.define(option, "OFF");
    }
    for option in [
        "GGML_AVX",
        "GGML_AVX2",
        "GGML_FMA",
        "GGML_F16C",
        "GGML_BMI2",
        "CMAKE_POSITION_INDEPENDENT_CODE",
    ] {
        config.define(option, "ON");
    }
    let flags = "-ffunction-sections -fdata-sections -fvisibility=hidden";
    config.cflag(flags).cxxflag(format!("{flags} -fvisibility-inlines-hidden"));
    let built = config.build_target("ggml-cpu").build();
    let mut found = None;
    find(&built.join("build"), &mut |path| {
        if path.ends_with("libggml-cpu.a") {
            found = Some(path.to_path_buf());
        }
    });
    found.expect("the x86-64-v3 build's libggml-cpu.a")
}

/// `archive` (a libggml-cpu.a) as one object in `dir` whose symbols are all local but
/// ggml_backend_cpu_reg, renamed hiroi_ggml_backend_cpu_reg_`name` (ggml_cpu_choice.c calls it), so
/// two of them link into one program. Its section groups (C++'s inline functions and templates)
/// are made plain sections first: else the linker would keep one copy of each for both, maybe the
/// one built for a processor this one isn't.
fn cpu_object(archive: &Path, name: &str, dir: &Path) -> PathBuf {
    let object = dir.join(format!("ggml-cpu-{name}.o"));
    let run = |command: &mut Command| {
        let status = command.status().unwrap_or_else(|e| panic!("{command:?}: {e}"));
        assert!(status.success(), "{command:?} failed");
    };
    run(Command::new("ld")
        .args(["-r", "--force-group-allocation", "-o"])
        .arg(&object)
        .arg("--whole-archive")
        .arg(archive));
    run(Command::new("objcopy")
        .arg("--keep-global-symbol=ggml_backend_cpu_reg")
        .arg(&object));
    run(Command::new("objcopy")
        .arg(format!("--redefine-sym=ggml_backend_cpu_reg=hiroi_ggml_backend_cpu_reg_{name}"))
        .arg(&object));
    // Unique objects (an inline function's static constants, the same in every copy) can't be made
    // local: weak then, so the linker takes one of the copies
    let globals = || -> Vec<(String, String)> {
        let symbols = Command::new("nm").args(["-g", "--defined-only"]).arg(&object).output().expect("nm");
        String::from_utf8_lossy(&symbols.stdout)
            .lines()
            .filter_map(|line| match line.split(' ').collect::<Vec<_>>()[..] {
                [_, kind, name] => Some((kind.to_owned(), name.to_owned())),
                _ => None,
            })
            .collect()
    };
    let unique: Vec<String> = globals()
        .into_iter()
        .filter(|(kind, _)| kind == "u")
        .map(|(_, name)| name)
        .collect();
    if !unique.is_empty() {
        run(Command::new("objcopy")
            .args(unique.iter().map(|it| format!("--weaken-symbol={it}")))
            .arg(&object));
    }
    // Nothing else of it may be seen from outside, nor run before main (code for another processor)
    let seen: Vec<String> = globals()
        .into_iter()
        .filter(|(_, name)| !unique.contains(name))
        .map(|(_, name)| name)
        .collect();
    assert_eq!(
        seen,
        [format!("hiroi_ggml_backend_cpu_reg_{name}")],
        "{} has other global symbols",
        object.display()
    );
    let sections = Command::new("readelf").args(["-SW"]).arg(&object).output().expect("readelf");
    let sections = String::from_utf8_lossy(&sections.stdout);
    assert!(
        !sections.contains(".init_array") && !sections.contains(".ctors"),
        "{} has static initializers",
        object.display()
    );
    object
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
