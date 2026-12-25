//! A file downloaded over HTTP, streamed to disk with its progress: a dictionary's update
//! (hundreds of MB, as core's DictionaryUpdates leaves it to the app) and Tatoeba's sentences
//! (the Kotlin app's OfflineExamples.fetch). On tokio.

use std::io;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use tokio::io::AsyncWriteExt;

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent("Hiroi (https://github.com/kvth/hiroi)")
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .expect("an HTTP client")
});

/// Downloads `url` to `file`, telling `progress` the bytes so far and the size, if it's known;
/// an error for an answer other than 2xx
pub async fn to_file(url: &str, file: &Path, progress: impl Fn(u64, Option<u64>)) -> io::Result<()> {
    to_file_with(url, file, progress, |_| {}).await
}

async fn to_file_with(url: &str, file: &Path, progress: impl Fn(u64, Option<u64>), mut each: impl FnMut(&[u8])) -> io::Result<()> {
    let mut response = CLIENT.get(url).send().await.map_err(io::Error::other)?;
    if !response.status().is_success() {
        let host = response.url().host_str().unwrap_or_default().to_owned();
        return Err(io::Error::other(format!("{host} answered {}", response.status().as_u16())));
    }
    let total = response.content_length().filter(|it| *it > 0);
    if let Some(parent) = file.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut out = tokio::io::BufWriter::new(tokio::fs::File::create(file).await?);
    let mut done = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(io::Error::other)? {
        each(&chunk);
        out.write_all(&chunk).await?;
        done += chunk.len() as u64;
        progress(done, total);
    }
    out.flush().await?;
    Ok(())
}

/// `url`'s answer as text; an error for an answer other than 2xx
pub async fn text(url: &str) -> io::Result<String> {
    let response = CLIENT.get(url).send().await.map_err(io::Error::other)?;
    if !response.status().is_success() {
        let host = response.url().host_str().unwrap_or_default().to_owned();
        return Err(io::Error::other(format!("{host} answered {}", response.status().as_u16())));
    }
    response.text().await.map_err(io::Error::other)
}

/// [to_file], checked against `sha256` (lower-case hex) as it comes: `file` is deleted and it's
/// an error if it isn't what it should be
pub async fn to_file_checked(url: &str, file: &Path, sha256: &str, progress: impl Fn(u64, Option<u64>)) -> io::Result<()> {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    let done = to_file_with(url, file, progress, |chunk| hasher.update(chunk)).await;
    let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let failed = match done {
        Err(error) => Some(error),
        Ok(()) if hash != sha256 => Some(io::Error::other("it came damaged (its SHA-256 isn't the one expected)")),
        Ok(()) => None,
    };
    match failed {
        Some(error) => {
            let _ = tokio::fs::remove_file(file).await;
            Err(error)
        }
        None => Ok(()),
    }
}

/// 1.2 MB, 340 KB: a size as the phone shows one
pub fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1_000_000 => format!("{:.1} MB", b as f64 / 1e6),
        b if b >= 1_000 => format!("{} KB", b / 1_000),
        b => format!("{b} B"),
    }
}
