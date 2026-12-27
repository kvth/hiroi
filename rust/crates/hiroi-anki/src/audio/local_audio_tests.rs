use std::sync::{Arc, Mutex};

use super::*;
use crate::audio::word_audio::tests::FnHttp;
use crate::audio::word_audio::{AudioInfo, AudioSource, WordAudio};

/// A database as the add-on makes it, with two words
struct Store {
    entries: Vec<(&'static str, LocalRecording)>,
    asked: Mutex<Vec<String>>,
}

impl Store {
    fn new() -> Self {
        Store {
            entries: vec![
                ("食べる", LocalRecording::new("jpod", None, None, "media/a1.opus", Some("たべる"))),
                (
                    "食べる",
                    LocalRecording::new("forvo", Some("akitomo"), Some("akitomo"), "akitomo/食べる.opus", None),
                ),
                (
                    "食べる",
                    LocalRecording::new("nhk16", None, Some("たべる [2]"), "audio/2017.opus", Some("たべる")),
                ),
                (
                    "食べる",
                    LocalRecording::new("forvo", Some("kaoring"), Some("kaoring"), "kaoring/食べる.opus", None),
                ),
                ("テレビ", LocalRecording::new("jpod", None, None, "media/b2.opus", Some("テレビ"))),
            ],
            asked: Mutex::new(Vec::new()),
        }
    }
}

impl LocalAudioStore for Store {
    fn recordings(&self, term: &str, readings: &[String]) -> Vec<LocalRecording> {
        *self.asked.lock().unwrap() = readings.to_vec();
        self.entries
            .iter()
            .filter(|(t, r)| *t == term && r.reading.as_ref().is_none_or(|reading| readings.contains(reading)))
            .map(|(_, r)| r.clone())
            .collect()
    }

    fn data(&self, _source: &str, file: &str) -> Option<Vec<u8>> {
        match file {
            "media/a1.opus" => Some(vec![1, 2]),
            "audio/2017.opus" => Some(vec![3]),
            _ => None,
        }
    }

    fn counts(&self) -> IndexMap<String, usize> {
        let mut counts = IndexMap::new();
        for (_, r) in &self.entries {
            *counts.entry(r.source.clone()).or_default() += 1;
        }
        counts
    }
}

fn no_network() -> FnHttp {
    FnHttp::new(|_, _| panic!("no network"))
}

fn local(store: &Arc<Store>) -> impl Fn() -> Option<Arc<dyn LocalAudioStore>> + Send + Sync + 'static {
    let store = store.clone();
    move || Some(store.clone() as Arc<dyn LocalAudioStore>)
}

fn order(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn names_recordings_as_the_add_on_does() {
    assert_eq!(
        "NHK16 たべる [2]",
        name(&LocalRecording::new("nhk16", None, Some("たべる [2]"), "f", None))
    );
    assert_eq!(
        "Forvo (akitomo)",
        name(&LocalRecording::new("forvo", Some("akitomo"), Some("akitomo"), "f", None))
    );
    assert_eq!("JPod101", name(&LocalRecording::new("jpod", None, None, "f", None)));
    // Without what to show with it, just the source
    assert_eq!("NHK16", name(&LocalRecording::new("nhk16", None, None, "f", None)));
    assert_eq!("Forvo", source_name("forvo"));
}

#[tokio::test]
async fn finds_the_words_recordings_in_the_sources_order() {
    let store = Arc::new(Store::new());
    let audio = WordAudio::new(no_network())
        .with_local(local(&store))
        .with_local_order(order(&["nhk16", "forvo", "jpod"]));
    let infos = audio.infos(&AudioSource::new("local"), "食べる", "たべる").await;
    let names: Vec<_> = infos.iter().map(|i| i.name.clone().unwrap()).collect();
    assert_eq!(vec!["NHK16 たべる [2]", "Forvo (akitomo)", "Forvo (kaoring)", "JPod101"], names);
    assert_eq!(Some("local-audio:nhk16/audio/2017.opus"), infos[0].url.as_deref());
    // Asked in either kana
    assert_eq!(vec!["たべる", "タベル"], *store.asked.lock().unwrap());
    let names = |infos: Vec<AudioInfo>| infos.into_iter().map(|i| i.name.unwrap()).collect::<Vec<_>>();
    assert_eq!(
        vec!["JPod101"],
        names(audio.infos(&AudioSource::new("local"), "テレビ", "テレビ").await)
    );
    assert_eq!(
        Vec::<String>::new(),
        names(audio.infos(&AudioSource::new("local"), "猫", "ねこ").await)
    );
}

#[tokio::test]
async fn reads_recordings_from_the_database_without_the_network() {
    let store = Arc::new(Store::new());
    let audio = WordAudio::new(no_network()).with_local(local(&store));
    let info = |url: &str| AudioInfo::url(AudioSource::new("local"), url);
    assert_eq!(Some(vec![3]), audio.download(&info("local-audio:nhk16/audio/2017.opus")).await);
    assert_eq!(None, audio.download(&info("local-audio:forvo/akitomo/食べる.opus")).await);
    // The first the sources have, as {audio} takes it: NHK first in the add-on's order
    let found = audio
        .first(&[AudioSource::new("local"), AudioSource::new("jpod101")], "食べる", "たべる", false)
        .await
        .unwrap();
    assert_eq!(Some("NHK16 たべる [2]"), found.info.name.as_deref());
    assert_eq!(Some(vec![3]), found.bytes);
}

#[tokio::test]
async fn no_database_no_recordings() {
    let audio = WordAudio::new(FnHttp::new(|_, _| None)).with_local(|| None);
    assert_eq!(
        Vec::<AudioInfo>::new(),
        audio.infos(&AudioSource::new("local"), "食べる", "たべる").await
    );
    assert_eq!(
        None,
        audio
            .download(&AudioInfo::url(AudioSource::new("local"), "local-audio:jpod/media/a1.opus"))
            .await
    );
}

#[test]
fn urls_say_the_source_and_file() {
    assert_eq!(
        Some(("forvo".to_string(), "akitomo/食べる.opus".to_string())),
        parse("local-audio:forvo/akitomo/食べる.opus")
    );
    assert_eq!(None, parse("https://example.com/a.mp3"));
    let recordings = vec![
        LocalRecording::new("forvo", None, None, "", None),
        LocalRecording::new("jpod", None, None, "", None),
        LocalRecording::new("nhk16", None, None, "", None),
    ];
    let sources: Vec<String> = sorted(recordings, &order(&["nhk16", "jpod"]))
        .into_iter()
        .map(|r| r.source)
        .collect();
    assert_eq!(vec!["nhk16", "jpod", "forvo"], sources);
}
