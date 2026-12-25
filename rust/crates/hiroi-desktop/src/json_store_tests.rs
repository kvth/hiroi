use super::*;
use hiroi_core::settings::key_value_store::KeyValueStore;

/// A file in a folder of the test's own
pub(crate) fn temp_file(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "hiroi-store-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn set(items: &[&str]) -> StringSet {
    items.iter().map(|it| it.to_string()).collect()
}

#[test]
fn values_are_kept_in_the_file_and_read_again() {
    let file = temp_file("anki.json");
    JsonStore::new(&file)
        .edit()
        .put_string("url", Some("http://127.0.0.1:8765"))
        .put_boolean("on", true)
        .put_int("quality", 92)
        .put_string_set("tags", Some(set(&["b", "a"])))
        .apply();
    let again = JsonStore::new(&file);
    assert_eq!(again.get_string("url", None).as_deref(), Some("http://127.0.0.1:8765"));
    assert!(again.get_boolean("on", false));
    assert_eq!(again.get_int("quality", 0), 92);
    let tags = again.get_string_set("tags", None).unwrap();
    assert_eq!(tags.len(), 2);
    assert!(tags.contains("a") && tags.contains("b"));
    assert_eq!(again.get_string("missing", Some("x")).as_deref(), Some("x"));
    // org.json's toString(1): a space per level
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("{\n \""), "{text}");
    assert!(text.contains("\"tags\": [\n  \"a\",\n  \"b\"\n ]"), "{text}");
}

#[test]
fn removing_and_clearing() {
    let file = temp_file("anki.json");
    let store = JsonStore::new(&file);
    store.edit().put_string("a", Some("1")).put_string("b", Some("2")).apply();
    store.edit().remove("a").apply();
    assert_eq!(JsonStore::new(&file).get_string("a", None), None);
    let mut values = IndexMap::new();
    values.insert("c".to_string(), PrefValue::String("3".into()));
    store.put_all(&values, true);
    let all = JsonStore::new(&file).all();
    assert_eq!(all.len(), 1);
    assert_eq!(all.get("c"), Some(&Value::String("3".into())));
}

#[test]
fn a_backups_values_go_in_with_their_types() {
    // As SettingsBackup reads them: numbers may be longs, sets of strings
    let file = temp_file("audio.json");
    let mut values = IndexMap::new();
    values.insert("volume".to_string(), PrefValue::Long(80));
    values.insert("sources".to_string(), PrefValue::StringSet(set(&["jpod101"])));
    values.insert("on".to_string(), PrefValue::Boolean(false));
    JsonStore::new(&file).put_all(&values, false);
    let again = JsonStore::new(&file);
    assert_eq!(again.get_int("volume", 0), 80);
    assert_eq!(again.get_string_set("sources", None), Some(set(&["jpod101"])));
    assert!(!again.get_boolean("on", true));
}

#[test]
fn the_kotlin_apps_files_are_read() {
    // As org.json wrote them: numbers, a double, an array, an object nobody reads
    let file = temp_file("hiroi.json");
    std::fs::write(
        &file,
        "{\n \"size\": 3000000000,\n \"scale\": 1.5,\n \"list\": [\"x\"],\n \"o\": {}\n}",
    )
    .unwrap();
    let store = JsonStore::new(&file);
    assert_eq!(store.get_int("size", 0), 3_000_000_000_i64 as i32);
    assert_eq!(store.get_int("scale", 0), 1);
    assert_eq!(store.get_string_set("list", None), Some(set(&["x"])));
    assert!(!store.all().contains_key("o"));
    assert!(JsonStore::new(temp_file("none.json")).all().is_empty());
}
