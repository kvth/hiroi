use super::*;

const SERVICES: &str = r#"[{"type":"deepl","url":"","key":"secret:fx"},{"type":"libretranslate","url":"https://lt.example.com","key":"lt-key"},{"type":"mlkit","url":"","key":""}]"#;

fn file(values: &[(&str, PrefValue)]) -> PrefFile {
    values.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

fn set(values: &[&str]) -> StringSet {
    values.iter().map(|s| s.to_string()).collect()
}

fn preferences() -> Preferences {
    [
        ("hiroi", file(&[("freeze_screen", false.into()), ("search_romaji", true.into())])),
        (
            "anki",
            file(&[
                ("deck", "Mining".into()),
                ("key", "anki-secret".into()),
                ("card_format", r#"{"deck":"Mining"}"#.into()),
            ]),
        ),
        (
            "audio",
            file(&[("volume", 80.into()), ("sources", r#"[{"type":"jpod101","url":""}]"#.into())]),
        ),
        (
            "marks",
            file(&[("excluded_apps", set(&["com.b", "com.a"]).into()), ("opacity", 35.into())]),
        ),
        (
            "translation",
            file(&[("services", SERVICES.into()), ("target", "de".into()), ("auto", true.into())]),
        ),
        ("other", file(&[("x", "not a settings file".into())])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

fn dictionaries() -> Vec<DictionaryState> {
    vec![DictionaryState::new("JPDB", true), DictionaryState::new("Jitendex", false)]
}

fn round_trip(include_keys: bool) -> Backup {
    let profile = ProfileSettings {
        name: "Default".into(),
        apps: StringSet::new(),
        preferences: preferences(),
        dictionaries: dictionaries(),
    };
    let json = to_json(&[profile], include_keys, "1.0", "2026-11-18T10:00:00+01:00");
    parse(&serde_json::to_string_pretty(&json).unwrap()).unwrap()
}

fn keys_of(services: &PrefValue) -> Vec<String> {
    let PrefValue::String(s) = services else { panic!("{services:?}") };
    let list: Vec<Value> = serde_json::from_str(s).unwrap();
    list.iter().map(|s| s["key"].as_str().unwrap().to_string()).collect()
}

#[test]
fn values_come_back_as_they_were() {
    let backup = round_trip(true);
    let mut expected = preferences();
    expected.shift_remove("other");
    assert_eq!(expected, backup.preferences);
    assert_eq!(dictionaries(), backup.dictionaries);
    assert!(backup.includes_keys);
    assert_eq!("1.0", backup.app);
    assert_eq!("2026-11-18T10:00:00+01:00", backup.exported);
    // Numbers stay ints, string sets sets
    assert_eq!(Some(&PrefValue::Int(80)), backup.preferences["audio"].get("volume"));
    assert_eq!(
        Some(&PrefValue::StringSet(set(&["com.a", "com.b"]))),
        backup.preferences["marks"].get("excluded_apps")
    );
}

#[test]
fn keys_only_when_asked_for() {
    let backup = round_trip(false);
    assert!(!backup.includes_keys);
    assert!(!backup.preferences["anki"].contains_key("key"));
    assert_eq!(Some(&PrefValue::from("Mining")), backup.preferences["anki"].get("deck"));
    let services = &backup.preferences["translation"]["services"];
    assert_eq!(vec!["", "", ""], keys_of(services));
    let PrefValue::String(s) = services else { unreachable!() };
    let exported: Vec<Value> = serde_json::from_str(s).unwrap();
    assert_eq!("https://lt.example.com", exported[1]["url"]);
}

#[test]
fn importing_without_keys_keeps_the_ones_here() {
    let imported = round_trip(false).preferences;
    // AnkiConnect's key stays
    let anki = merged("anki", &imported["anki"], &file(&[("deck", "Old".into()), ("key", "here".into())]));
    assert_eq!(Some(&PrefValue::from("here")), anki.get("key"));
    assert_eq!(Some(&PrefValue::from("Mining")), anki.get("deck"));
    // A service keeps its key if the same one (type and address) is here with one
    let here = file(&[(
        "services",
        r#"[{"type":"libretranslate","url":"https://lt.example.com","key":"here-lt"},{"type":"deepl","url":"","key":"here-deepl"}]"#.into(),
    )]);
    let translation = merged("translation", &imported["translation"], &here);
    assert_eq!(vec!["here-deepl", "here-lt", ""], keys_of(&translation["services"]));
    assert_eq!(Some(&PrefValue::from("de")), translation.get("target"));
    // A file with keys replaces them
    let with_keys = round_trip(true).preferences;
    assert_eq!(
        Some(&PrefValue::from("anki-secret")),
        merged("anki", &with_keys["anki"], &file(&[("key", "here".into())])).get("key")
    );
}

#[test]
fn every_profile() {
    let games = ProfileSettings {
        name: "Games".into(),
        apps: set(&["com.game.b", "com.game.a"]),
        preferences: [
            (
                "anki".to_string(),
                file(&[("deck", "Games".into()), ("key", "games-secret".into())]),
            ),
            ("hiroi".to_string(), file(&[("freeze_screen", true.into())])),
        ]
        .into_iter()
        .collect(),
        dictionaries: vec![DictionaryState::new("Jitendex", true), DictionaryState::new("JPDB", false)],
    };
    let default = ProfileSettings {
        name: "Reading".into(),
        apps: StringSet::new(),
        preferences: preferences(),
        dictionaries: dictionaries(),
    };
    let json = to_json(&[default, games.clone()], false, "1.0", "2026-11-18T10:00:00+01:00");
    // The default profile's settings stay where Hiroi before profiles reads them.
    assert_eq!("Mining", json["preferences"]["anki"]["deck"]);
    let backup = parse(&json.to_string()).unwrap();
    assert_eq!(
        vec!["Reading", "Games"],
        backup.profiles.iter().map(|p| p.name.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(backup.preferences, backup.profiles[0].preferences);
    assert_eq!(dictionaries(), backup.profiles[0].dictionaries);
    assert_eq!(set(&["com.game.a", "com.game.b"]), backup.profiles[1].apps);
    let expected: Preferences = [
        ("anki".to_string(), file(&[("deck", "Games".into())])),
        ("hiroi".to_string(), file(&[("freeze_screen", true.into())])),
    ]
    .into_iter()
    .collect();
    assert_eq!(expected, backup.profiles[1].preferences);
    assert_eq!(games.dictionaries, backup.profiles[1].dictionaries);
    // A file of one profile's settings, from Hiroi before profiles
    assert_eq!(
        Vec::<ProfileSettings>::new(),
        parse(r#"{"format":"hiroi-settings","version":1,"preferences":{"audio":{"volume":50}}}"#)
            .unwrap()
            .profiles
    );
}

#[test]
fn only_settings_files() {
    assert!(parse(r#"{"hiroi":"1.0","rules":[]}"#).is_err());
    assert!(parse("not json").is_err());
    let newer = parse(r#"{"format":"hiroi-settings","version":99}"#).unwrap_err();
    assert!(newer.0.contains("newer"));
    // Unknown settings files in it are left out
    let backup = parse(r#"{"format":"hiroi-settings","version":1,"preferences":{"evil":{"a":1},"audio":{"volume":50}}}"#).unwrap();
    let expected: Preferences = [("audio".to_string(), file(&[("volume", 50.into())]))].into_iter().collect();
    assert_eq!(expected, backup.preferences);
}
