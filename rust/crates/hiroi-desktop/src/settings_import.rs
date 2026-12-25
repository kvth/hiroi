//! A settings backup from the phone (hiroi-settings-….zip, the app's Settings backup → Export)
//! taken in as the app takes it in (core's SettingsBackup): every profile's settings (Anki's card
//! format, the dictionaries' order and switches, audio, translation…), the comments and the
//! lookups. And one written here, for the phone or another computer, as the app writes it. The
//! Kotlin app's SettingsImport.kt.

use std::path::Path;

use hiroi_core::settings::profiles::{self, Profile, Profiles};
use hiroi_core::settings::settings_archive::{self, Contents};
use hiroi_core::settings::settings_backup::{self, DictionaryState, PrefFile, PrefValue, Preferences, ProfileSettings};
use hiroi_core::stats::word_comments;
use indexmap::{IndexMap, IndexSet};

use crate::desktop;
use crate::json_store::Value;

fn profiles_store() -> std::sync::Arc<crate::json_store::JsonStore> {
    desktop::store(profiles::PREFS)
}

/// A settings file's values as a backup has them (its keys sorted, as the file has them)
pub fn pref_file(name: &str, profile: i32) -> PrefFile {
    let all = desktop::preferences_of(name, profile).all();
    let mut keys: Vec<&String> = all.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let value = match &all[key] {
                Value::String(it) => PrefValue::String(it.clone()),
                Value::Boolean(it) => PrefValue::Boolean(*it),
                Value::Int(it) => match i32::try_from(*it) {
                    Ok(int) => PrefValue::Int(int),
                    Err(_) => PrefValue::Long(*it),
                },
                Value::Double(it) => PrefValue::Float(*it as f32),
                Value::Set(it) => PrefValue::StringSet(it.clone()),
            };
            (key.clone(), value)
        })
        .collect()
}

/// The local time now as ISO 8601 with its offset (2026-12-24T10:00:00+01:00)
fn now_iso() -> String {
    gtk::glib::DateTime::now_local()
        .and_then(|it| it.format("%Y-%m-%dT%H:%M:%S%:z"))
        .map(|it| it.to_string())
        .unwrap_or_default()
}

/// Writes every profile's settings (the one in use first), API keys if `include_keys`, the comments and the lookups, to `file`
pub fn export(file: &Path, include_keys: bool) -> Result<(), String> {
    let store = profiles_store();
    let profiles = Profiles::new(&*store);
    let default = profiles.default();
    let mut list = profiles.list();
    // Kotlin's sortedByDescending (stable): the one in use first, the rest in their order
    list.sort_by_key(|it| it.id != default);
    let db = desktop::dictionaries();
    let settings: Vec<ProfileSettings> = list
        .iter()
        .map(|profile| ProfileSettings {
            name: profile.name.clone(),
            apps: profile.apps.clone(),
            preferences: settings_backup::FILES
                .iter()
                .map(|name| ((*name).to_owned(), pref_file(name, profile.id)))
                .collect(),
            dictionaries: db
                .dictionaries_of(profile.id)
                .iter()
                .map(|it| DictionaryState::new(&it.title, it.enabled))
                .collect(),
        })
        .collect();
    let version = desktop::version();
    let json = settings_backup::to_json(&settings, include_keys, &format!("{version} (Linux)"), &now_iso());
    let text = serde_json::to_string_pretty(&json).map_err(|it| it.to_string())?;
    let contents = Contents {
        settings: text,
        comments: Some(desktop::comments().json()),
        lookups: Some(desktop::history().text()),
    };
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let out = std::fs::File::create(&part).map_err(|it| it.to_string())?;
    settings_archive::write(std::io::BufWriter::new(out), &contents).map_err(|it| it.to_string())?;
    let name = file.file_name().map(|it| it.to_string_lossy().into_owned()).unwrap_or_default();
    std::fs::rename(&part, file).map_err(|_| format!("Can't write {name}"))
}

/// What an import did
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// The dictionaries the backup names that aren't here
    pub missing: Vec<String>,
    pub comments: usize,
    pub lookups: usize,
    pub includes_keys: bool,
    pub profiles: Vec<String>,
}

impl Imported {
    /// What the Settings page says, as the Kotlin's
    pub fn describe(&self) -> String {
        let mut parts = vec![if self.profiles.len() > 1 {
            format!("Imported the profiles {}.", self.profiles.join(", "))
        } else {
            "Imported.".to_owned()
        }];
        if !self.missing.is_empty() {
            parts.push(format!("Not here yet: {} (import them on Dictionaries).", self.missing.join(", ")));
        }
        if !self.includes_keys {
            parts.push("Without API keys (AnkiConnect's, DeepL's…): enter them again.".into());
        }
        if self.comments + self.lookups > 0 {
            parts.push(format!("{} comments and {} lookups added.", self.comments, self.lookups));
        }
        parts.push("Restart Hiroi for every page to show them.".into());
        parts.join(" ")
    }
}

pub fn import(file: &Path) -> Result<Imported, String> {
    let input = std::fs::File::open(file).map_err(|it| it.to_string())?;
    let contents = settings_archive::read(std::io::BufReader::new(input)).map_err(|it| it.to_string())?;
    let backup = settings_backup::parse(&contents.settings).map_err(|it| it.to_string())?;
    let missing = apply(&backup)?;
    let comments = match contents.comments.as_deref().map(word_comments::parse) {
        Some(Ok(comments)) if !comments.is_empty() => desktop::comments().merge(&comments),
        _ => 0,
    };
    let lookups = match contents.lookups.as_deref() {
        Some(text) if !text.trim().is_empty() => desktop::history().merge(text),
        _ => 0,
    };
    Ok(Imported {
        missing,
        comments,
        lookups,
        includes_keys: backup.includes_keys,
        profiles: backup.profiles.iter().map(|it| it.name.clone()).collect(),
    })
}

/// A file with profiles replaces all of them, the first being the default one; one of a single
/// profile's settings replaces the default profile's. Each settings file is replaced as a whole,
/// keeping the API keys a file without them lacks. Returns the dictionaries it names that aren't here.
fn apply(backup: &settings_backup::Backup) -> Result<Vec<String>, String> {
    let store = profiles_store();
    let profiles = Profiles::new(&*store);
    if backup.profiles.is_empty() {
        let default = profiles.default();
        return apply_to(default, default, &backup.preferences, &backup.dictionaries);
    }
    let old = profiles.list();
    let default_before = profiles.default();
    let mut ids: Vec<i32> = Vec::new();
    for i in 0..backup.profiles.len() {
        let id = match old.get(i) {
            Some(it) => it.id,
            None => profiles.new_id(&ids),
        };
        ids.push(id);
    }
    let mut missing = IndexSet::new();
    for (i, imported) in backup.profiles.iter().enumerate() {
        let keys_from = if old.get(i).is_some() { ids[i] } else { default_before };
        missing.extend(apply_to(ids[i], keys_from, &imported.preferences, &imported.dictionaries)?);
    }
    let db = desktop::dictionaries();
    for gone in old.iter().skip(backup.profiles.len()) {
        for name in settings_backup::FILES {
            desktop::preferences_of(name, gone.id).clear();
        }
        db.remove_profile(gone.id).map_err(|it| it.to_string())?;
    }
    let mut named: Vec<Profile> = Vec::new();
    for (i, p) in backup.profiles.iter().enumerate() {
        let before: Vec<Profile> = backup.profiles[..i]
            .iter()
            .enumerate()
            .map(|(j, q)| Profile::new(ids[j], &q.name))
            .collect();
        named.push(Profile {
            id: ids[i],
            name: profiles::unique_name(&p.name, &before),
            apps: p.apps.clone(),
        });
    }
    profiles.replace_all(&named);
    Ok(missing.into_iter().collect())
}

fn apply_to(id: i32, keys_from: i32, preferences: &Preferences, dictionaries: &[DictionaryState]) -> Result<Vec<String>, String> {
    for (name, imported) in preferences {
        let values: IndexMap<String, PrefValue> = settings_backup::merged(name, imported, &pref_file(name, keys_from));
        desktop::preferences_of(name, id).put_all(&values, true);
    }
    desktop::dictionaries().apply_order(dictionaries, id).map_err(|it| it.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_says_what_it_did() {
        let imported = Imported {
            missing: vec!["JMdict".into()],
            comments: 2,
            lookups: 3,
            includes_keys: false,
            profiles: vec!["Default".into(), "Manga".into()],
        };
        assert_eq!(
            imported.describe(),
            "Imported the profiles Default, Manga. Not here yet: JMdict (import them on Dictionaries). \
             Without API keys (AnkiConnect's, DeepL's…): enter them again. 2 comments and 3 lookups added. \
             Restart Hiroi for every page to show them."
        );
    }

    /// A backup written here and read again, as the phone reads it (the Kotlin desktop's
    /// SettingsImportTest.aBackupComesBackAsItWas)
    #[test]
    fn a_backup_comes_back_as_it_was() {
        let _folders = crate::paths::test_folders();
        let dir = crate::paths::cache().join("backup-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("hiroi-settings.zip");
        let store = desktop::anki();
        let anki = hiroi_core::anki::anki_settings::AnkiSettings::new(&*store);
        anki.set_url("http://127.0.0.1:8765");
        anki.set_api_key("secret");
        let fields: IndexMap<String, String> = [("Word".to_owned(), "{expression}".to_owned())].into_iter().collect();
        anki.set_card_format(&hiroi_core::anki::card_format::CardFormat::new("Japanese", "Hiroi", fields.clone()));
        desktop::comments().set("猫", "ねこ", "a cat");
        export(&file, false).unwrap();
        assert!(settings_archive::is_settings(&mut std::io::BufReader::new(std::fs::File::open(&file).unwrap())).unwrap());

        anki.set_card_format(&hiroi_core::anki::card_format::CardFormat::new("Other", "", IndexMap::new()));
        let imported = import(&file).unwrap();
        assert_eq!("Japanese", anki.card_format().deck);
        assert_eq!(fields, anki.card_format().fields);
        // Without keys in the file, the one here stays
        assert!(!imported.includes_keys);
        assert_eq!("secret", anki.api_key());
        assert_eq!(Some("a cat".to_owned()), desktop::comments().get("猫", "ねこ"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
