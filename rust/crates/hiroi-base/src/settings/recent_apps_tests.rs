use super::*;
use crate::settings::memory_store::MemoryStore;

#[test]
fn the_latest_comes_first_once() {
    let store = MemoryStore::new();
    let recent = RecentApps::new(&store);
    assert_eq!(Vec::<String>::new(), recent.list());
    recent.add("com.game");
    recent.add("com.browser");
    recent.add("com.game");
    assert_eq!(vec!["com.game", "com.browser"], recent.list());
}

#[test]
fn keeps_the_latest_ones() {
    let store = MemoryStore::new();
    let recent = RecentApps::new(&store);
    for i in 1..=MAX + 5 {
        recent.add(&format!("app{i}"));
    }
    assert_eq!(MAX, recent.list().len());
    assert_eq!(format!("app{}", MAX + 5), recent.list()[0]);
    assert_eq!("app6", recent.list().last().unwrap());
}
