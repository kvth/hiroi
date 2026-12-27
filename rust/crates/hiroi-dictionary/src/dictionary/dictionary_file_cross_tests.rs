//! Cross-checks with the Kotlin's files, skipped unless their variables are set:
//!
//! - `HIROI_KOTLIN_HD=<a .hd the Kotlin wrote>`: read it all (every key's terms, every glossary,
//!   facts) without fault; with `HIROI_YOMITAN_ZIP=<the Yomitan zip it was written from>` too,
//!   write the zip here as the Kotlin's import does and compare the files: every section but the
//!   deflated data (and the block offsets that depend on it) byte for byte, the info as JSON,
//!   every term and glossary. `HIROI_RUST_HD=<path>` keeps the file written here (for the Kotlin
//!   to read: core/src/tools' CompareDictionaryFiles, removed with the Kotlin core in Android
//!   stage 3 phase F; its files come from a checkout before it).
//! - `HIROI_BENCH_HD=<a .hd>`: times lookups of 500 of its words (each word's prefixes looked
//!   up, the results' glossaries and meta read), as CompareDictionaryFiles does on the JVM.
//!   Run it with `--release`.

use std::collections::HashMap;
use std::time::Instant;

use regex::Regex;

use super::super::*;
use super::Folder;
use crate::dictionary::dictionary_images;
use crate::dictionary::raster_header::size as raster_size;
use crate::dictionary::yomitan::{self, YomitanError};
use crate::dictionary::zip_archive::ZipArchive;

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Every key of `d`, in order
fn all_keys(d: &DictionaryFile) -> Vec<String> {
    d.find_keys("", false, usize::MAX, |_| true).unwrap()
}

/// Whether two glossaries are the same: as text, or as JSON (a glossary with images is
/// rewritten by org.json, whose JVM version orders keys by their hash)
fn same_glossary(a: &str, b: &str) -> bool {
    a == b
        || serde_json::from_str::<Value>(a)
            .ok()
            .is_some_and(|x| serde_json::from_str::<Value>(b).ok().is_some_and(|y| x == y))
}

#[test]
fn reads_a_file_the_kotlin_wrote() {
    let Some(kotlin) = env("HIROI_KOTLIN_HD") else {
        eprintln!("HIROI_KOTLIN_HD isn't set: skipped");
        return;
    };
    let k = DictionaryFile::open(&kotlin).unwrap();
    let keys = all_keys(&k);
    assert!(!keys.is_empty());
    let mut terms = 0;
    for chunk in keys.chunks(1000) {
        let found = k.find_terms(chunk, "K", 0).unwrap();
        terms += found.len();
        let glossaries = k.glossaries(found.iter().map(|e| e.id)).unwrap();
        assert_eq!(found.len(), glossaries.len());
        for g in glossaries.values() {
            assert!(serde_json::from_str::<Value>(g).is_ok(), "{g}");
        }
    }
    let facts = k.facts();
    eprintln!(
        "Kotlin's {}: {} keys, {terms} terms found by them; {}: {} terms, {} images, {:?} forms, {:?} tags",
        file_name(&kotlin),
        keys.len(),
        facts.title,
        facts.terms,
        facts.images,
        facts.forms,
        facts.tags
    );

    let Some(zip) = env("HIROI_YOMITAN_ZIP") else { return };
    let folder = Folder::new();
    let ours = env("HIROI_RUST_HD").unwrap_or_else(|| folder.root.join("rust.hd"));
    let started = Instant::now();
    write_yomitan(&zip, &ours);
    eprintln!("Written here in {} ms", started.elapsed().as_millis());
    let r = DictionaryFile::open(&ours).unwrap();

    // Every section but the deflated data and where its blocks are, byte for byte
    let ids = |d: &DictionaryFile| {
        let mut v: Vec<i32> = d.sections.keys().copied().collect();
        v.sort();
        v
    };
    assert_eq!(ids(&k), ids(&r));
    let section = |d: &DictionaryFile, id: i32| {
        let (o, l) = d.sections[&id];
        d.map[o as usize..(o + l) as usize].to_vec()
    };
    for id in ids(&k) {
        match id {
            DATA | GLOSSARY_BLOCKS => {}
            INFO => {
                let json = |d: &DictionaryFile| serde_json::from_slice::<Value>(&section(d, INFO)).unwrap();
                assert_eq!(json(&k), json(&r), "info");
            }
            _ => assert!(section(&k, id) == section(&r, id), "section {id} differs"),
        }
    }
    eprintln!("Sections {:?}: all the same but the data and its blocks' offsets", ids(&k));
    assert_eq!(k.facts(), r.facts());
    assert_eq!(k.block_offsets.len(), r.block_offsets.len());

    // Every term and glossary
    let n = k.term_count;
    let mut same_text = 0;
    for start in (0..n).step_by(2000) {
        let ids: Vec<i64> = (start..n.min(start + 2000)).map(|i| i as i64).collect();
        for &id in &ids {
            assert_eq!(k.term(id as usize, "", 0), r.term(id as usize, "", 0));
        }
        let gk = k.glossaries(ids.clone()).unwrap();
        let gr = r.glossaries(ids.clone()).unwrap();
        for id in ids {
            assert!(same_glossary(&gk[&id], &gr[&id]), "glossary {id}: {} vs {}", gk[&id], gr[&id]);
            if gk[&id] == gr[&id] {
                same_text += 1;
            }
        }
    }
    eprintln!(
        "{n} terms and glossaries the same ({same_text} as text, the rest as JSON); data {} bytes here, {} the Kotlin's",
        r.sections[&DATA].1, k.sections[&DATA].1
    );
}

/// Writes the Yomitan dictionary in `zip` at `out` as DictionaryDb.write does (on one thread)
fn write_yomitan(zip: &Path, out: &Path) {
    const CHUNK: usize = 2000;
    const SAMPLE: usize = 8000;
    let mut archive = ZipArchive::new(std::io::BufReader::new(File::open(zip).unwrap())).unwrap();
    let text = |archive: &mut ZipArchive<std::io::BufReader<File>>, name: &str| -> Option<String> {
        let mut entry = archive.by_name(name).ok()?;
        let mut s = String::new();
        entry.read_to_string(&mut s).unwrap();
        Some(s)
    };
    let index_json = text(&mut archive, "index.json").unwrap();
    let index = yomitan::parse_index(&index_json).unwrap();
    let styles = text(&mut archive, "styles.css");
    let bank = Regex::new(r"^(term_bank|term_meta_bank|kanji_bank|kanji_meta_bank|tag_bank)_(\d+)\.json$").unwrap();
    let names: Vec<String> = (0..archive.len())
        .map(|i| archive.entries()[i].name.clone())
        .collect();
    let mut banks: Vec<(String, String, u64)> = names
        .iter()
        .filter_map(|n| {
            bank.captures(n)
                .map(|c| (n.clone(), c[1].to_string(), c[2].parse::<u64>().unwrap()))
        })
        .collect();
    banks.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)));
    let images: Vec<String> = names
        .iter()
        .filter(|n| !n.ends_with('/') && dictionary_images::media_type(n).is_some())
        .cloned()
        .collect();

    enum Stop {
        Enough,
        Yomitan(YomitanError),
    }
    impl From<YomitanError> for Stop {
        fn from(e: YomitanError) -> Self {
            Stop::Yomitan(e)
        }
    }
    // What every glossary block starts from, from the start of the first term bank
    let mut sample: Vec<String> = Vec::new();
    if let Some((name, _, _)) = banks.iter().find(|b| b.1 == "term_bank") {
        let entry = archive.by_name(name).unwrap();
        let parsed = yomitan::parse_term_bank_from(entry, index.format, CHUNK, |rows| {
            sample.extend(rows.into_iter().map(|r| r.glossary));
            if sample.len() >= SAMPLE { Err(Stop::Enough) } else { Ok(()) }
        });
        if let Err(Stop::Yomitan(e)) = parsed {
            panic!("{e}");
        }
    }
    let index_value: Value = serde_json::from_str(&index_json).unwrap();
    let target = crate::org_json::opt_string(&index_value, "targetLanguage");
    let meanings = meanings::in_latin_letters(Some(target.as_str()).filter(|t| !t.is_empty()), &sample);
    let options = WriterOptions {
        meanings,
        ..Default::default()
    };
    let mut writer = Writer::with_options(out, train_dictionary(&sample), options).unwrap();
    // Images first, so the definitions can get their sizes as Yomitan stores them.
    let mut sizes: HashMap<String, (i32, i32)> = HashMap::new();
    for name in &images {
        let mut bytes = Vec::new();
        archive.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
        let media_type = dictionary_images::media_type(name).unwrap();
        let size = if media_type == "image/svg+xml" {
            dictionary_images::svg_size(&String::from_utf8_lossy(&bytes)).unwrap_or((100, 100))
        } else {
            raster_size(&bytes).filter(|s| s.0 > 0 && s.1 > 0).unwrap_or((100, 100))
        };
        writer.media(name, &bytes, media_type, size).unwrap();
        sizes.insert(name.clone(), size);
    }
    for (name, kind, _) in &banks {
        match kind.as_str() {
            "term_bank" => {
                let entry = archive.by_name(name).unwrap();
                let mut prepared = Vec::new();
                yomitan::parse_term_bank_from(entry, index.format, CHUNK, |mut rows| -> std::result::Result<(), YomitanError> {
                    if !sizes.is_empty() {
                        for row in rows.iter_mut() {
                            if let Cow::Owned(g) = dictionary_images::prepare(&row.glossary, |p| sizes.get(p).copied()) {
                                row.glossary = g;
                            }
                        }
                    }
                    prepared.push(writer.prepare_terms(&rows));
                    Ok(())
                })
                .unwrap();
                for p in prepared {
                    writer.terms_prepared(p).unwrap();
                }
            }
            "term_meta_bank" | "kanji_meta_bank" => {
                let entry = archive.by_name(name).unwrap();
                let of_kanji = kind == "kanji_meta_bank";
                let mut prepared = Vec::new();
                yomitan::parse_term_meta_bank_from(entry, CHUNK, |rows| -> std::result::Result<(), YomitanError> {
                    prepared.push(prepare_meta(&rows, of_kanji));
                    Ok(())
                })
                .unwrap();
                for p in prepared {
                    writer.meta_prepared(p).unwrap();
                }
            }
            "kanji_bank" => {
                let rows = yomitan::parse_kanji_bank(&text(&mut archive, name).unwrap(), index.format).unwrap();
                writer.kanji(&rows).unwrap();
            }
            "tag_bank" => writer.tags(&yomitan::parse_tag_bank(&text(&mut archive, name).unwrap()).unwrap()),
            _ => {}
        }
    }
    let facts = DictionaryFacts::new(index.title, index.revision, index.frequency_mode, Some(index_json), styles);
    writer.finish(facts, false).unwrap();
}

/// 500 words spread over `keys`, each with its prefixes (by code point), as CompareDictionaryFiles picks them
fn bench_words(keys: &[String]) -> Vec<Vec<String>> {
    let n = 500.min(keys.len());
    (0..n)
        .map(|i| {
            let word: Vec<char> = keys[i * keys.len() / n].chars().collect();
            (1..=word.len()).map(|end| word[..end].iter().collect()).collect()
        })
        .collect()
}

#[test]
fn times_lookups() {
    let Some(path) = env("HIROI_BENCH_HD") else {
        eprintln!("HIROI_BENCH_HD isn't set: skipped");
        return;
    };
    let started = Instant::now();
    let d = DictionaryFile::open(&path).unwrap();
    let opened = started.elapsed();
    let words = bench_words(&all_keys(&d));
    let mut rounds = Vec::new();
    let mut found = 0;
    for _ in 0..20 {
        let start = Instant::now();
        found = 0;
        for forms in &words {
            let terms = d.find_terms(forms, "T", 0).unwrap();
            found += terms.len();
            found += d.glossaries(terms.iter().map(|e| e.id)).unwrap().len();
            found += d.find_term_meta(forms, "T", 0).unwrap().len();
        }
        rounds.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let mut last: Vec<f64> = rounds[5..].to_vec();
    last.sort_by(|a, b| a.partial_cmp(b).unwrap());
    eprintln!(
        "Rust: opened in {:.2} ms; {} words, {found} found: first round {:.1} ms, then median {:.1} ms, best {:.1} ms ({:.1} µs a word)",
        opened.as_secs_f64() * 1000.0,
        words.len(),
        rounds[0],
        last[last.len() / 2],
        last[0],
        last[last.len() / 2] * 1000.0 / words.len() as f64
    );
}
