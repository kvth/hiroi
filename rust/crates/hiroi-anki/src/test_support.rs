//! What tests of this crate and the crates over it share (feature `test-support`, which their
//! dev-dependencies turn on): not part of the API.

use std::io;

use crate::audio::word_audio::WordAudio;
use crate::translation::online_translation::{Http, HttpResponse};

/// Kotlin's `fetch` lambda as an [Http]: the bytes for a URL, or None for a failed request
pub struct FnHttp(Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>);

impl FnHttp {
    pub fn new(answer: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static) -> Self {
        FnHttp(Box::new(answer))
    }
}

impl Http for FnHttp {
    async fn request(&self, url: &str, _headers: &[(&str, &str)], _body: Option<&str>) -> io::Result<HttpResponse> {
        match (self.0)(url) {
            Some(bytes) => Ok(HttpResponse::new(200, bytes)),
            None => Err(io::Error::other("failed")),
        }
    }
}

/// Kotlin's default WordAudio, without a network
pub fn no_audio() -> WordAudio<FnHttp> {
    WordAudio::new(FnHttp::new(|_| None))
}
