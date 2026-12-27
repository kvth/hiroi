use std::future::Future;
use std::io;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use indexmap::IndexMap;

use super::*;
use crate::translation::online_translation::HttpResponse;

/// The tests' network: each URL's answer
struct Answers<F>(F);

impl<F: Fn(&str) -> io::Result<HttpResponse> + Send + Sync> Http for Answers<F> {
    async fn request(&self, url: &str, headers: &[(&str, &str)], _body: Option<&str>) -> io::Result<HttpResponse> {
        assert_eq!(&[("User-Agent", "Hiroi")], headers);
        (self.0)(url)
    }
}

fn ok(text: &str) -> io::Result<HttpResponse> {
    Ok(HttpResponse::new(200, text))
}

/// Runs `future`, which doesn't wait on anything (the tests' fetches answer at once)
fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

#[test]
fn compares_revisions_as_yomitan() {
    // Dot-separated numbers part by part (Jitendex's)
    assert!(newer("2026.10.03.0", "2026.11.05.0"));
    assert!(newer("2026.9.1", "2026.10.1"));
    assert!(!newer("2026.11.05.0", "2026.11.05.0"));
    assert!(!newer("2026.11.05.0", "2026.10.03.0"));
    // Anything else as text (JMdict's "JMdict.2026-11-22", Jiten's)
    assert!(newer("JMdict.2026-11-15", "JMdict.2026-11-22"));
    assert!(!newer("Jiten 26-11-21", "Jiten 26-11-21"));
}

const JITENDEX: &str = r#"{"title":"Jitendex.org [2026-10-03]","revision":"2026.10.03.0","isUpdatable":true,
        "indexUrl":"https://jitendex.org/static/yomitan.json","downloadUrl":"https://example.com/jitendex-yomitan.zip"}"#;

#[test]
fn reads_the_update_links_of_the_stored_index() {
    assert_eq!(
        Some(Source::new("https://jitendex.org/static/yomitan.json", "https://example.com/jitendex-yomitan.zip", "2026.10.03.0")),
        source(Some(JITENDEX))
    );
    assert_eq!(None, source(Some(r#"{"title":"JPDB","revision":"1"}"#)));
    assert_eq!(None, source(Some(r#"{"title":"X","revision":"1","isUpdatable":true,"indexUrl":"https://x/i.json"}"#)));
    assert_eq!(None, source(None));
}

#[test]
fn offers_only_newer_revisions() {
    let source = source(Some(JITENDEX)).unwrap();
    let answer = |text: &'static str| Answers(move |_: &str| ok(text));
    let newer = r#"{"title":"Jitendex.org [2026-11-05]","revision":"2026.11.05.0","downloadUrl":"https://example.com/new.zip"}"#;
    assert_eq!(Some(Update::new("2026.11.05.0", "https://example.com/new.zip")), block_on(check(&source, &answer(newer))).unwrap());
    // Without a download URL of its own, the installed one's
    assert_eq!(
        "https://example.com/jitendex-yomitan.zip",
        block_on(check(&source, &answer(r#"{"title":"J","revision":"2026.12.01.0"}"#))).unwrap().unwrap().download_url
    );
    assert_eq!(None, block_on(check(&source, &answer(r#"{"title":"J","revision":"2026.10.03.0"}"#))).unwrap());
    assert!(block_on(check(&source, &answer("<html>Not found</html>"))).is_err());
    // An answer other than 2xx is an error, whatever its body
    let gone = Answers(|_: &str| Ok(HttpResponse::new(404, r#"{"title":"J","revision":"2026.12.01.0"}"#)));
    assert!(block_on(check(&source, &gone)).is_err());
}

#[test]
fn checks_each_dictionary_even_when_one_fails() {
    let source = source(Some(JITENDEX)).unwrap();
    let sources = vec![
        ("Jitendex", source.clone()),
        (
            "JMdict",
            Source {
                index_url: "https://example.com/jmdict.json".to_string(),
                ..source.clone()
            },
        ),
        (
            "Gone",
            Source {
                index_url: "https://example.com/gone.json".to_string(),
                ..source.clone()
            },
        ),
    ];
    let index_url = source.index_url.clone();
    let http = Answers(move |url: &str| {
        if url == index_url {
            ok(r#"{"title":"J","revision":"2026.11.05.0"}"#)
        } else if url == "https://example.com/jmdict.json" {
            ok(r#"{"title":"JMdict","revision":"2026.10.03.0"}"#)
        } else {
            Err(io::Error::other(format!("HTTP 404: {url}")))
        }
    });
    let checked = block_on(check_all(sources, &http));
    let expected: IndexMap<&str, Update> = [("Jitendex", Update::new("2026.11.05.0", source.download_url.clone()))].into_iter().collect();
    assert_eq!(expected, checked.found);
    assert_eq!(vec!["JMdict"], checked.current);
    assert_eq!(vec!["Gone"], checked.failed.keys().copied().collect::<Vec<_>>());
}
