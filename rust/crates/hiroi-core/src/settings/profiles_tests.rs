use super::active_profile;
use super::*;
use crate::settings::memory_store::MemoryStore;

fn set(apps: &[&str]) -> StringSet {
    apps.iter().map(|a| a.to_string()).collect()
}

#[test]
fn the_settings_from_before_profiles_are_the_first_ones() {
    let store = MemoryStore::new();
    let profiles = Profiles::new(&store);
    assert_eq!(vec![Profile::new(0, "Default")], profiles.list());
    assert_eq!(0, profiles.default());
    assert_eq!(0, profiles.edited());
    // Profile 0's files have their own names, so the settings before profiles are its.
    assert_eq!("anki", file("anki", 0));
    assert_eq!("anki.profile3", file("anki", 3));
}

#[test]
fn apps_choose_their_profile() {
    let store = MemoryStore::new();
    let profiles = Profiles::new(&store);
    let games = profiles.add("Games");
    let reading = profiles.add("Reading");
    profiles.set_apps(games.id, &set(&["com.game", "com.browser"]));
    profiles.set_apps(reading.id, &set(&["com.browser", "com.books"]));
    assert_eq!(games.id, profiles.for_app(Some("com.game")));
    // An app is in one profile at most: the one it was listed in last
    assert_eq!(reading.id, profiles.for_app(Some("com.browser")));
    assert_eq!(set(&["com.game"]), profiles.get(games.id).unwrap().apps);
    // Other apps use the default one
    assert_eq!(0, profiles.for_app(Some("com.other")));
    assert_eq!(0, profiles.for_app(None));
    profiles.set_default(reading.id);
    assert_eq!(reading.id, profiles.for_app(Some("com.other")));
}

#[test]
fn names_are_unique() {
    let store = MemoryStore::new();
    let profiles = Profiles::new(&store);
    assert_eq!("Default 2", profiles.add("Default").name);
    let games = profiles.add(" Games ");
    assert_eq!("Games", games.name);
    profiles.rename(games.id, "Default");
    assert_eq!("Default 3", profiles.get(games.id).unwrap().name);
    profiles.rename(games.id, "  ");
    assert_eq!("Default 3", profiles.get(games.id).unwrap().name);
}

#[test]
fn removing_one() {
    let store = MemoryStore::new();
    let profiles = Profiles::new(&store);
    let games = profiles.add("Games");
    profiles.set_default(games.id);
    profiles.set_edited(games.id);
    assert!(profiles.remove(games.id));
    assert_eq!(0, profiles.default());
    assert_eq!(0, profiles.edited());
    // The last one stays
    assert!(!profiles.remove(0));
    // Ids aren't given out again: a new profile's settings files start empty
    assert!(profiles.add("Games").id > games.id);
}

#[test]
fn the_first_can_go_too() {
    let store = MemoryStore::new();
    let profiles = Profiles::new(&store);
    let games = profiles.add("Games");
    assert!(profiles.remove(0));
    assert_eq!(vec![games.clone()], profiles.list());
    assert_eq!(games.id, profiles.default());
}

#[test]
fn the_profile_in_use() {
    assert_eq!(0, active_profile::current(|| 0));
    let settings = active_profile::use_profile(1);
    let overlay = active_profile::use_profile(2);
    assert_eq!(2, active_profile::current(|| 0));
    // The settings pages are in front again
    settings.resume();
    assert_eq!(1, active_profile::current(|| 0));
    overlay.release();
    assert_eq!(1, active_profile::current(|| 0));
    // Hidden, then shown again
    settings.release();
    assert_eq!(5, active_profile::current(|| 5));
    settings.resume();
    assert_eq!(1, active_profile::current(|| 0));
    settings.release();
}
