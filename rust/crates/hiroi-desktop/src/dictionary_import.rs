//! Dictionaries out of the Dictionaries page and their updates, as the Kotlin app's
//! DictionaryImport.kt (its import is [crate::desktop::import_dictionary], which the command line
//! uses too) and the phone's dictionaries page (MainActivity's checkForUpdates and
//! updateDictionaries, which the Kotlin desktop app doesn't have): Hiroi's collection (all of them
//! in one file, as the phone exports it), and newer revisions of the dictionaries whose index.json
//! says where they come from (core's DictionaryUpdates), kept until installed (FoundUpdates).

use std::path::Path;

use hiroi_core::anki::anki_markers;
use hiroi_core::anki::anki_settings::AnkiSettings;
use hiroi_core::dictionary::dictionary_db::Progress;
use hiroi_core::dictionary::dictionary_info::DictionaryInfo;
use hiroi_core::dictionary::dictionary_settings::DictionarySettings;
use hiroi_core::dictionary::dictionary_updates::{self, Update};
use hiroi_core::dictionary::found_updates::FoundUpdates;
use hiroi_core::settings::profiles::{self, Profiles};
use hiroi_core::stats::lookup_history::now_millis;
use hiroi_core::translation::online_translation::ReqwestHttp;
use hiroi_core::lookup_session::TextArg;
use indexmap::IndexMap;

use crate::{desktop, download, texts};

/// The app's string `name` with `args`
fn text(name: &str, args: &[String]) -> String {
    let args: Vec<TextArg> = args.iter().map(|it| TextArg::Text(it.clone())).collect();
    texts::get(name, &args)
}

/// Writes all dictionaries, in their order and with their switches, to `file` as a collection; how many
pub fn export(file: &Path, on_progress: &mut dyn FnMut(Progress)) -> Result<usize, String> {
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let out = std::io::BufWriter::new(std::fs::File::create(&part).map_err(|it| it.to_string())?);
    let count = desktop::dictionaries()
        .export_collection(out, &mut |done, total| on_progress(Progress::new("Exporting", done, total)))
        .map_err(|it| it.to_string())?;
    let name = file.file_name().map(|it| it.to_string_lossy().into_owned()).unwrap_or_default();
    std::fs::rename(&part, file).map_err(|_| format!("Can't write {name}"))?;
    Ok(count)
}

/// Where the updates found are kept: apart from the settings (and their backup), as they name
/// dictionaries by their id here
fn found() -> std::sync::Arc<crate::json_store::JsonStore> {
    desktop::store("dictionary_updates")
}

/// The updates still to install, by dictionary id
pub fn pending(installed: &[DictionaryInfo]) -> IndexMap<i64, Update> {
    FoundUpdates::new(&*found()).pending(installed)
}

/// Whether the weekly check is on and due
pub fn weekly_due() -> bool {
    let store = desktop::preferences("dictionaries");
    DictionarySettings::new(&*store).weekly_update_check() && FoundUpdates::new(&*found()).due(now_millis())
}

/// What a check found
pub struct Checked {
    /// What to show; None if `quiet` and there's nothing to say
    pub text: String,
    /// The dictionaries with a newer revision
    pub found: Vec<DictionaryInfo>,
}

/// Asks each dictionary's update link for its latest revision (on tokio), and keeps what's newer;
/// `quiet` (the weekly check) finds it done if another check did it meanwhile
pub async fn check(quiet: bool) -> Checked {
    let db = desktop::dictionaries();
    if quiet && !FoundUpdates::new(&*found()).due(now_millis()) {
        return Checked {
            text: String::new(),
            found: Vec::new(),
        };
    }
    let installed = db.dictionaries();
    let sources: Vec<_> = installed
        .iter()
        .filter_map(|info| dictionary_updates::source(db.summary(info.id).as_deref()).map(|it| (info.id, it)))
        .collect();
    let count = sources.len();
    let checked = dictionary_updates::check_all(sources, &ReqwestHttp::updates()).await;
    let by_id = |id: &i64| installed.iter().find(|it| it.id == *id).cloned();
    for (id, error) in &checked.failed {
        log::warn!("Update check of {} failed: {error}", by_id(id).map(|it| it.title).unwrap_or_default());
    }
    // The weekly check tries again the next time if none was reached (most likely no connection),
    // or there were none to check yet
    let reached = checked.failed.len() < count;
    let found_infos: Vec<(DictionaryInfo, Update)> = checked
        .found
        .iter()
        .filter_map(|(id, update)| by_id(id).map(|info| (info, update.clone())))
        .collect();
    let mut checked_infos: Vec<DictionaryInfo> = found_infos.iter().map(|(info, _)| info.clone()).collect();
    checked_infos.extend(checked.current.iter().filter_map(by_id));
    FoundUpdates::new(&*found()).record(&checked_infos, &found_infos, reached, now_millis());
    let text = if count == 0 {
        text("updates_none_updatable", &[])
    } else {
        let mut lines = Vec::new();
        if !found_infos.is_empty() {
            let list: Vec<String> = found_infos.iter().map(|(i, u)| format!("{} → {}", i.title, u.revision)).collect();
            lines.push(text("updates_available", &[list.join(", ")]));
        }
        let current: Vec<String> = checked.current.iter().filter_map(by_id).map(|it| it.title).collect();
        if !current.is_empty() {
            lines.push(text("updates_up_to_date", &[current.join(", ")]));
        }
        if !checked.failed.is_empty() {
            let list: Vec<String> = checked
                .failed
                .iter()
                .map(|(id, error)| format!("{} ({error})", by_id(id).map(|it| it.title).unwrap_or_default()))
                .collect();
            lines.push(text("updates_failed", &[list.join(", ")]));
        }
        lines.join("\n")
    };
    Checked {
        text,
        found: found_infos.into_iter().map(|(info, _)| info).collect(),
    }
}

/// Downloads each new version of `ids` and imports it in place of the old one (on tokio); settings
/// that name the old one by its title (an update can change it) then name the new one
pub async fn install(ids: Vec<i64>, on_progress: impl Fn(Progress) + Send + Sync + Clone + 'static) -> Result<String, String> {
    let db = desktop::dictionaries();
    let list: Vec<DictionaryInfo> = db.dictionaries().into_iter().filter(|it| ids.contains(&it.id)).collect();
    let pending = pending(&list);
    let mut done = Vec::new();
    for old in list {
        let Some(update) = pending.get(&old.id) else { continue };
        let zip = crate::paths::cache().join("update.zip");
        let title = old.title.clone();
        let progress = on_progress.clone();
        let downloaded = download::to_file(&update.download_url, &zip, move |bytes, total| {
            progress(match total {
                Some(total) => Progress::new(
                    text(
                        "updates_downloading_of",
                        &[title.clone(), download::size(bytes), download::size(total)],
                    ),
                    bytes,
                    total,
                ),
                None => Progress::new(text("updates_downloading", &[title.clone(), download::size(bytes)]), 0, 0),
            })
        })
        .await;
        let replaced = match downloaded {
            Ok(()) => {
                let (db, zip, progress, id) = (db.clone(), zip.clone(), on_progress.clone(), old.id);
                tokio::task::spawn_blocking(move || db.replace(id, &zip, &mut |p| progress(p)).map_err(|it| it.to_string()))
                    .await
                    .map_err(|it| it.to_string())
                    .and_then(|it| it)
            }
            Err(error) => Err(error.to_string()),
        };
        let _ = tokio::fs::remove_file(&zip).await;
        let info = replaced?;
        rename_dictionary(&old.title, &info.title);
        FoundUpdates::new(&*found()).remove(old.id);
        done.push(info.title);
    }
    Ok(text("updates_done", &[done.join(", ")]))
}

/// Settings that name dictionary `old` name `new`, in every profile: sorting, grouping, the part
/// of speech switch, and the card format's per-dictionary markers
fn rename_dictionary(old: &str, new: &str) {
    if old == new {
        return;
    }
    let markers: Vec<(String, String)> = ["single-glossary-", "single-frequency-number-"]
        .iter()
        .map(|it| {
            (
                format!("{{{it}{}}}", anki_markers::kebab_case(old)),
                format!("{{{it}{}}}", anki_markers::kebab_case(new)),
            )
        })
        .collect();
    for profile in Profiles::new(&*desktop::store(profiles::PREFS)).list() {
        let store = desktop::preferences_of("dictionaries", profile.id);
        DictionarySettings::new(&*store).rename(old, new);
        let store = desktop::preferences_of("anki", profile.id);
        let anki = AnkiSettings::new(&*store);
        let mut format = anki.card_format();
        let fields: IndexMap<String, String> = format
            .fields
            .iter()
            .map(|(name, value)| {
                let value = markers.iter().fold(value.clone(), |v, (from, to)| v.replace(from, to));
                (name.clone(), value)
            })
            .collect();
        if fields != format.fields {
            format.fields = fields;
            anki.set_card_format(&format);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example dictionary in, out as a collection and in again (the Kotlin desktop's
    /// DictionaryImportTest.aYomitanZipAndACollectionAreImported)
    #[test]
    fn a_yomitan_zip_and_a_collection_are_imported() {
        let _folders = crate::paths::test_folders();
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/example-dictionary.zip");
        let db = desktop::dictionaries();
        for it in db.dictionaries() {
            db.delete(it.id).unwrap();
        }
        assert!(desktop::import_dictionary(&example, &mut |_| {}).unwrap().starts_with("Imported "));
        let all = db.dictionaries();
        assert_eq!(1, all.len());
        let title = all[0].title.clone();

        let dir = crate::paths::cache().join("collection-test");
        std::fs::create_dir_all(&dir).unwrap();
        let collection = dir.join("hiroi-dictionaries.zip");
        assert_eq!(Ok(1), export(&collection, &mut |_| {}));
        assert_eq!(Ok(format!("Already here: {title}")), desktop::import_dictionary(&collection, &mut |_| {}));
        db.delete(db.dictionaries()[0].id).unwrap();
        assert_eq!(
            Ok("Added 1 dictionaries from hiroi-dictionaries.zip".to_owned()),
            desktop::import_dictionary(&collection, &mut |_| {})
        );
        assert_eq!(vec![title], db.dictionaries().into_iter().map(|it| it.title).collect::<Vec<_>>());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
