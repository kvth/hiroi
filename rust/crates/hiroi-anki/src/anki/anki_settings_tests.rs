//! No Kotlin tests of its own; these are mine.

use serde_json::json;

use super::*;
use crate::anki::anki_connect::AnkiConnect;
use crate::anki::card_format::field_map;
use crate::settings::memory_store::MemoryStore;

#[test]
fn defaults_and_values_kept() {
    let store = MemoryStore::new();
    let settings = AnkiSettings::new(&store);
    assert_eq!("ankiconnect", settings.backend());
    assert_eq!(DEFAULT_URL, settings.source());
    assert!(!settings.enabled());
    assert_eq!(CardFormat::default(), settings.card_format());
    assert_eq!("webp", settings.screenshot_format());
    assert_eq!(vec!["tatoeba", "immersion-kit"], settings.example_sources());
    assert_eq!(*conjugation_table::CARD_DEFAULT, settings.conjugation_card_rows());

    settings.set_backend("ankidroid");
    assert_eq!("ankidroid", settings.source());
    settings.set_backend("other");
    assert_eq!("ankiconnect", settings.backend());
    settings.set_url("  http://pc:8765 ");
    assert_eq!("http://pc:8765", settings.url());
    settings.set_deck("Mining");
    settings.set_field("Word");
    assert!(settings.enabled());
    let format = CardFormat::new("Mining", "Vocab", field_map(&[("Word", "{expression}")]));
    settings.set_card_format(&format);
    assert_eq!(format, settings.card_format());
    settings.set_screenshot_quality(120);
    assert_eq!(100, settings.screenshot_quality());
    settings.set_examples_per_source(9);
    assert_eq!(5, settings.examples_per_source());
    settings.set_example_sources(&["immersion-kit".to_string(), "nope".to_string()]);
    assert_eq!(vec!["immersion-kit"], settings.example_sources());
    settings.set_conjugation_card_rows(&["verb:Past".to_string()]);
    assert_eq!(HashSet::from(["verb:Past".to_string()]), settings.conjugation_card_rows());
}

#[tokio::test]
async fn either_client_is_asked_alike() {
    let droid = AnkiConnect::with_transport(None, |_: &str| json!({"result": ["AnkiDroid's"], "error": null}).to_string());
    let client: AnkiClient<AnkiConnect<fn(&str) -> String>, _> = AnkiClient::AnkiDroid(droid);
    assert_eq!(vec!["AnkiDroid's"], client.deck_names().await.unwrap());
}
