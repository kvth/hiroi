//! Hiroi for Linux: reads the screen with OCR and looks up the words clicked, in GTK windows whose
//! screens are HTML pages in WebKitGTK ([web]). This is its command line, as the Kotlin app's
//! Main.kt: a Hiroi already running takes the command ([instance]) and this one ends; else this
//! one starts ([hiroi_app]) and keeps running for the next ones.

mod active_app;
mod active_screen;
mod anki_templates;
mod assets;
mod audio;
mod block_join;
mod block_words;
mod command;
mod desktop;
mod dialogs;
mod dictionary_import;
mod download;
mod hiroi_app;
mod images;
mod instance;
mod json_store;
mod kanji_pane;
mod kwin_screenshot;
mod logging;
mod main_messages;
mod main_window;
mod marks;
mod ocr;
mod offline_examples;
mod offline_translation;
mod overlay;
mod paths;
mod portal;
mod results_view;
mod runtime;
mod screen_decor;
mod screen_grabber;
mod self_test;
mod self_test_overlay;
mod self_test_translation;
mod self_test_window;
mod settings_import;
mod settings_pages;
mod share_targets;
mod texts;
mod theme;
mod translated_text;
mod translations;
mod tray;
mod web;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use command::Command;
use hiroi_app::Start;

const USAGE: &str = "Usage: hiroi [--capture | --open FILE… | --search TEXT | --quit]
  (nothing)       opens Hiroi's window
  --capture       reads the screen: bind it to a shortcut in your desktop's settings
  --open FILE…    reads pictures, or opens saved screens (.hiroi.webp)
  --search TEXT   looks TEXT up
  --quit          stops the Hiroi running in the background

  --import-dictionary ZIP
                  imports a Yomitan dictionary (or Hiroi's collection) and quits: a development
                  aid until the Dictionaries page is ported
  --self-test DIR [PICTURE]
                  with settings and data of its own in DIR/home (a dictionary imported there
                  first: $HIROI_SELF_TEST_DICTIONARY, else the example one): shows the window
                  and an overlay on PICTURE (core's OCR page p1), reads it, looks a word up,
                  saves snapshots in DIR, prints timings and memory, and quits";

/// Rust's allocations go to mimalloc instead of glibc's malloc (GTK's, WebKit's and the C++'s stay there)
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    self_test::STARTED.get_or_init(Instant::now);
    logging::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let start = match parse(&args) {
        Ok(Some(start)) => start,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(()) => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Start::Import(file) = &start {
        return import(file);
    }
    if let Start::Command(command) = &start
        && (instance::send(command) || *command == Command::Quit)
    {
        return ExitCode::SUCCESS;
    }
    if let Start::SelfTest { dir, .. } = &start {
        paths::set_root(dir.join("home"));
    }
    hiroi_app::run(start)
}

/// `--import-dictionary ZIP`, with its progress on stderr
fn import(file: &Path) -> ExitCode {
    let started = Instant::now();
    let mut last = Instant::now();
    let result = desktop::import_dictionary(file, &mut |progress| {
        if last.elapsed().as_millis() >= 1000 {
            last = Instant::now();
            eprintln!("{}: {} of {}", progress.text, progress.done, progress.total);
        }
    });
    match result {
        Ok(done) => {
            println!(
                "{done} in {:.1} s into {}",
                started.elapsed().as_secs_f64(),
                paths::data().display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Can't import {}: {error}", file.display());
            ExitCode::FAILURE
        }
    }
}

/// What the command line asks; None for --help, Err if it makes no sense
fn parse(args: &[String]) -> Result<Option<Start>, ()> {
    let command = match args.first().map(String::as_str) {
        None => Command::Show,
        Some("--capture" | "-c") => Command::Capture,
        Some("--open" | "-o") if args.len() >= 2 => Command::Open(absolute(&args[1..])),
        Some("--search" | "-s") => Command::Search(args[1..].join(" ")),
        Some("--quit" | "-q") => Command::Quit,
        Some("--help" | "-h") => return Ok(None),
        Some("--import-dictionary") if args.len() == 2 => return Ok(Some(Start::Import(absolute(&args[1..]).remove(0)))),
        Some("--self-test") if (2..=3).contains(&args.len()) => {
            return Ok(Some(Start::SelfTest {
                dir: absolute(&args[1..2]).remove(0),
                picture: args.get(2).map(|it| absolute(std::slice::from_ref(it)).remove(0)),
            }));
        }
        Some(_) if absolute(&args[..1])[0].is_file() => Command::Open(absolute(args)),
        Some(_) => return Err(()),
    };
    Ok(Some(Start::Command(command)))
}

/// `files` from the folder Hiroi was started in: the working folder, or `$HIROI_CWD` where it's
/// set (the AppImage's AppRun, which works in another, where WebKit finds its processes)
fn absolute(files: &[String]) -> Vec<PathBuf> {
    let started_in = std::env::var_os("HIROI_CWD").map(PathBuf::from).filter(|it| it.is_absolute());
    absolute_from(files, started_in.as_deref())
}

fn absolute_from(files: &[String], started_in: Option<&Path>) -> Vec<PathBuf> {
    files
        .iter()
        .map(|it| match started_in {
            Some(dir) => dir.join(it),
            None => std::path::absolute(it).unwrap_or_else(|_| PathBuf::from(it)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(args: &[&str]) -> Option<Command> {
        let args: Vec<String> = args.iter().map(|it| it.to_string()).collect();
        match parse(&args) {
            Ok(Some(Start::Command(command))) => Some(command),
            _ => None,
        }
    }

    #[test]
    fn reads_the_command_line() {
        assert_eq!(command(&[]), Some(Command::Show));
        assert_eq!(command(&["-c"]), Some(Command::Capture));
        assert_eq!(command(&["--search", "見る", "こと"]), Some(Command::Search("見る こと".into())));
        assert_eq!(command(&["--quit"]), Some(Command::Quit));
        assert_eq!(command(&["--open", "/a.png"]), Some(Command::Open(vec!["/a.png".into()])));
        assert_eq!(command(&["--open"]), None);
        assert_eq!(command(&["--dance"]), None);
        assert!(matches!(parse(&["-h".into()]), Ok(None)));
    }

    #[test]
    fn files_are_where_hiroi_was_started() {
        let files = ["a.png".to_string(), "/b.png".to_string()];
        assert_eq!(
            absolute_from(&files, Some(Path::new("/home/me/Pictures"))),
            vec![PathBuf::from("/home/me/Pictures/a.png"), PathBuf::from("/b.png")]
        );
        assert_eq!(absolute_from(&files, None)[0], std::env::current_dir().unwrap().join("a.png"));
    }

    #[test]
    fn a_file_alone_is_opened() {
        let file = env!("CARGO_MANIFEST_DIR").to_owned() + "/Cargo.toml";
        assert_eq!(command(&[&file]), Some(Command::Open(vec![file.clone().into()])));
    }
}
