//! Imports Yomitan dictionaries on the computer, as the app does: into `<out>/dictionaries` and
//! `<out>/dictionaries.json`, the files the app keeps in its files folder. scripts/emulator.sh
//! copies them onto the emulator, where importing big dictionaries takes many minutes. The
//! dictionaries are listed in the order given; pictures' sizes come from their headers, as
//! Android's BitmapFactory tells them.
//!
//! Usage: `cargo run --release -p hiroi-core --example import_dictionaries -- <out> <dictionary.zip>...`

use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use hiroi_core::dictionary::dictionary_db::DictionaryDb;
use hiroi_core::dictionary::raster_header;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: import_dictionaries <out> <dictionary.zip>...");
        return ExitCode::from(2);
    }
    let out = Path::new(&args[0]);
    if out.read_dir().is_ok_and(|mut d| d.next().is_some()) {
        eprintln!("{} isn't empty", out.display());
        return ExitCode::FAILURE;
    }
    let folder = out.join("dictionaries");
    if let Err(e) = std::fs::create_dir_all(&folder) {
        eprintln!("{}: {e}", folder.display());
        return ExitCode::FAILURE;
    }
    let db = DictionaryDb::new(folder, out.join("dictionaries.json"), || 0, raster_header::size);
    let started = Instant::now();
    for zip in &args[1..] {
        let start = Instant::now();
        match db.import(Path::new(zip), &mut |_| {}) {
            Ok(info) => println!(
                "    {}: {} terms, {} meta, {} kanji in {} ms",
                info.title,
                info.terms,
                info.meta,
                info.kanji,
                start.elapsed().as_millis()
            ),
            Err(e) => {
                eprintln!("{zip}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    println!("    {} dictionaries in {} s", args.len() - 1, started.elapsed().as_secs());
    ExitCode::SUCCESS
}
