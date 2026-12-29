use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lumen_core::{Error, Result};
use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, RANGE, RETRY_AFTER};

use crate::registry::Spec;

const CONNECT: Duration = Duration::from_secs(15);
const IDLE: Duration = Duration::from_secs(30);
const PAUSES: [Duration; 3] = if cfg!(test) {
    [Duration::from_millis(1); 3]
} else {
    [
        Duration::from_secs(1),
        Duration::from_secs(2),
        Duration::from_secs(4),
    ]
};
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
const HUB: &str = "https://huggingface.co";

pub fn models_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("LUMEN_MODELS_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join(".cache")
        .join("lumen")
        .join("models")
}

fn files(spec: &Spec) -> Vec<(&'static str, &'static str, &'static str)> {
    let data = spec.data.map(|(remote, sha256)| {
        let local = remote.rsplit('/').next().unwrap_or(remote);
        (remote, local, sha256)
    });
    [
        (spec.weights, "model.onnx", spec.sha256[0]),
        ("tokenizer.json", "tokenizer.json", spec.sha256[1]),
        ("config.json", "config.json", spec.sha256[2]),
    ]
    .into_iter()
    .chain(data)
    .collect()
}

pub fn checked(url: &str, bytes: &[u8], expected: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    let actual = hex::encode(Sha256::digest(bytes));
    if actual == expected {
        return Ok(());
    }
    Err(Error::Model(format!(
        "checksum mismatch for {url}: expected sha256 {expected}, got {actual}; nothing was written"
    )))
}

pub fn present(spec: &Spec, root: &Path) -> Option<PathBuf> {
    let dir = root.join(spec.id);
    files(spec)
        .iter()
        .all(|(_, local, _)| dir.join(local).exists())
        .then_some(dir)
}

pub async fn ensure(spec: &Spec, root: &Path) -> Result<PathBuf> {
    if let Some(dir) = present(spec, root) {
        return Ok(dir);
    }
    let dir = root.join(spec.id);
    tokio::fs::create_dir_all(&dir).await?;
    let client = client(IDLE)?;
    for (remote, local, sha256) in files(spec) {
        let target = dir.join(local);
        if target.exists() {
            continue;
        }
        let url = url(HUB, spec, remote);
        fetch(&client, spec, &url, &target, sha256).await?;
    }
    Ok(dir)
}

impl Spec {
    pub async fn repair(&self, root: &Path, replaced: impl FnMut(&Path)) -> Result<()> {
        repair_from(HUB, self, root, replaced).await
    }
}

async fn repair_from(
    hub: &str,
    spec: &Spec,
    root: &Path,
    mut replaced: impl FnMut(&Path),
) -> Result<()> {
    let dir = root.join(spec.id);
    let client = client(IDLE)?;
    for (remote, local, sha256) in files(spec) {
        let target = dir.join(local);
        if !target.exists() || matches(&target, sha256).await? {
            continue;
        }
        tracing::warn!(
            model = spec.id,
            file = %target.display(),
            "the file does not match its pinned sha256; downloading it again"
        );
        fetch(&client, spec, &url(hub, spec, remote), &target, sha256)
            .await
            .map_err(|e| {
                Error::Model(format!(
                    "{} is damaged and was not replaced: {e}",
                    target.display()
                ))
            })?;
        replaced(&target);
    }
    Ok(())
}

async fn matches(path: &Path, sha256: &'static str) -> Result<bool> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || Ok(crate::registry::sha256_file(&path)? == sha256))
        .await
        .map_err(|e| Error::Model(e.to_string()))?
}

fn url(hub: &str, spec: &Spec, remote: &str) -> String {
    format!("{hub}/{}/resolve/{}/{remote}", spec.repo, spec.revision)
}

async fn fetch(
    client: &reqwest::Client,
    spec: &Spec,
    url: &str,
    target: &Path,
    sha256: &str,
) -> Result<()> {
    tracing::info!(
        model = spec.id,
        file = %target.display(),
        "downloading once; later runs use the cached copy"
    );
    let mut bytes = Vec::new();
    let mut attempt = 0;
    loop {
        let failure = match receive(client, spec, url, target, &mut bytes).await {
            Ok(kept) => match checked(url, &bytes, sha256) {
                Err(_) if kept > 0 => {
                    bytes.clear();
                    Failure::passing("the resumed file did not match its checksum".into())
                }
                done => {
                    done?;
                    break;
                }
            },
            Err(failure) => failure,
        };
        let pause = PAUSES.get(attempt).filter(|_| failure.passing);
        attempt += 1;
        let Some(pause) = pause else {
            return Err(offline(url, &failure.cause, attempt, target));
        };
        tracing::warn!(
            model = spec.id,
            file = %target.display(),
            cause = failure.cause,
            received = bytes.len(),
            "the download was interrupted; trying again"
        );
        tokio::time::sleep(failure.wait.unwrap_or_default().max(*pause)).await;
    }
    place(target, &bytes).await?;
    tracing::info!(
        model = spec.id,
        file = %target.display(),
        mb = bytes.len() / 1_000_000,
        "downloaded"
    );
    Ok(())
}

struct Failure {
    cause: String,
    passing: bool,
    wait: Option<Duration>,
}

impl Failure {
    fn passing(cause: String) -> Self {
        Self {
            cause,
            passing: true,
            wait: None,
        }
    }

    fn network(error: reqwest::Error) -> Self {
        let plain = match (error.is_connect(), error.is_timeout()) {
            (true, true) => "no connection in time",
            (true, false) => "could not connect",
            (false, true) => "the server stopped answering",
            (false, false) => "the connection broke",
        };
        let error = error.without_url();
        let mut chain = vec![error.to_string()];
        let mut source = std::error::Error::source(&error);
        while let Some(cause) = source {
            chain.push(cause.to_string());
            source = cause.source();
        }
        chain.dedup();
        Self::passing(format!("{plain} ({})", chain.join(": ")))
    }

    fn status(response: &reqwest::Response) -> Self {
        let status = response.status();
        let wait = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok()?.parse().ok())
            .map(|seconds| Duration::from_secs(seconds).min(LONGEST_PAUSE));
        Self {
            cause: format!("HTTP {status}"),
            passing: status.is_server_error()
                || matches!(
                    status,
                    StatusCode::REQUEST_TIMEOUT
                        | StatusCode::TOO_MANY_REQUESTS
                        | StatusCode::RANGE_NOT_SATISFIABLE
                ),
            wait,
        }
    }
}

fn continues(response: &reqwest::Response, from: usize) -> bool {
    response.status() == StatusCode::PARTIAL_CONTENT
        && response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with(&format!("bytes {from}-")))
}

async fn receive(
    client: &reqwest::Client,
    spec: &Spec,
    url: &str,
    target: &Path,
    bytes: &mut Vec<u8>,
) -> std::result::Result<usize, Failure> {
    let mut request = client.get(url);
    if !bytes.is_empty() {
        request = request.header(RANGE, format!("bytes={}-", bytes.len()));
    }
    let mut response = request.send().await.map_err(Failure::network)?;
    if response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
        bytes.clear();
    }
    if !response.status().is_success() {
        return Err(Failure::status(&response));
    }
    if !continues(&response, bytes.len()) {
        bytes.clear();
        if response.status() == StatusCode::PARTIAL_CONTENT {
            return Err(Failure::passing("the server sent the wrong part".into()));
        }
    }
    let kept = bytes.len();
    let total = response
        .content_length()
        .map(|rest| rest + bytes.len() as u64)
        .filter(|total| *total > 20_000_000);
    let mut next = 10;
    while let Some(chunk) = response.chunk().await.map_err(Failure::network)? {
        bytes.extend_from_slice(&chunk);
        if let Some(total) = total {
            let percent = bytes.len() as u64 * 100 / total;
            if percent >= next {
                tracing::info!(model = spec.id, file = %target.display(), percent, "downloading");
                next = percent - percent % 10 + 10;
            }
        }
    }
    Ok(kept)
}

fn client(idle: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("lumen")
        .connect_timeout(CONNECT.min(idle))
        .read_timeout(idle)
        .build()
        .map_err(|e| Error::Model(e.to_string()))
}

async fn place(target: &Path, bytes: &[u8]) -> Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let partial = target.with_extension(format!(
        "{}-{}.part",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    let moved = match tokio::fs::write(&partial, bytes).await {
        Ok(()) => tokio::fs::rename(&partial, target).await,
        Err(e) => Err(e),
    };
    match moved {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = tokio::fs::remove_file(&partial).await;
            match tokio::fs::read(target).await {
                Ok(landed) if landed == bytes => Ok(()),
                _ => Err(e.into()),
            }
        }
    }
}

fn offline(url: &str, cause: &str, attempts: usize, target: &Path) -> Error {
    Error::Model(format!(
        "cannot download {url}: {cause}, attempt {attempts} of {}; check the network and HTTPS_PROXY, or copy the file to {} by hand, see {}#no-network",
        PAUSES.len() + 1,
        target.display(),
        lumen_core::TROUBLESHOOTING
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::SPECS;

    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn downloads_of_one_file_that_finish_together_all_land() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("model.onnx");
        let bytes = std::sync::Arc::new(vec![7u8; 2 << 20]);
        for _ in 0..5 {
            let _ = std::fs::remove_file(&target);
            let writers: Vec<_> = (0..8)
                .map(|_| {
                    let (target, bytes) = (target.clone(), bytes.clone());
                    tokio::spawn(async move { place(&target, &bytes).await })
                })
                .collect();
            for writer in writers {
                writer.await.unwrap().unwrap();
            }
            assert_eq!(std::fs::read(&target).unwrap(), *bytes);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[tokio::test]
    async fn a_download_that_stops_sending_fails_instead_of_hanging() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut peer, _) = listener.accept().await.unwrap();
            let _ = peer.read(&mut [0; 1024]).await;
            let head = b"HTTP/1.1 200 OK\r\ncontent-length: 10\r\n\r\nabc";
            peer.write_all(head).await.unwrap();
            std::future::pending::<()>().await;
        });
        let mut response = client(Duration::from_millis(500))
            .unwrap()
            .get(url)
            .send()
            .await
            .unwrap();
        let read = tokio::time::timeout(Duration::from_secs(20), async {
            while response.chunk().await?.is_some() {}
            Ok::<_, reqwest::Error>(())
        });
        assert!(read.await.expect("the download hung").is_err());
        server.abort();
    }

    #[tokio::test]
    async fn a_download_onto_a_full_disk_says_so_and_works_after_space_is_freed() {
        use std::io::Write;
        let Some(disk) = std::env::var_os("LUMEN_SMALL_DISK").map(PathBuf::from) else {
            eprintln!(
                "skipped: LUMEN_SMALL_DISK names no small disk to fill; CI sets one on Linux"
            );
            return;
        };
        let dir = tempfile::tempdir_in(&disk).unwrap();
        let earlier = installed(dir.path(), b"abc");
        let target = dir.path().join("next.onnx");
        let bytes = vec![7u8; 4 << 20];
        let filler = dir.path().join("filler");
        let mut file = std::fs::File::create(&filler).unwrap();
        for size in [1 << 20, 1 << 12, 1] {
            let block = vec![0u8; size];
            while file.write_all(&block).is_ok() {}
        }

        let error = place(&target, &bytes).await.unwrap_err().to_string();

        assert!(
            error.contains("the disk is full: free some space"),
            "{error}"
        );
        assert_eq!(std::fs::read(&earlier).unwrap(), b"abc");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        drop(file);
        std::fs::remove_file(&filler).unwrap();
        place(&target, &bytes).await.unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), bytes);
    }

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    const PINNED: Spec = Spec {
        id: "pinned",
        repo: "org/pinned",
        revision: "rev",
        kind: crate::registry::ModelKind::Nli,
        dim: 0,
        query_prefix: "",
        weights: "onnx/model.onnx",
        data: None,
        sha256: [ABC, ABC, ABC],
    };

    fn installed(root: &Path, weights: &[u8]) -> PathBuf {
        let dir = root.join(PINNED.id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.onnx"), weights).unwrap();
        std::fs::write(dir.join("tokenizer.json"), b"abc").unwrap();
        std::fs::write(dir.join("config.json"), b"abc").unwrap();
        dir.join("model.onnx")
    }

    async fn serving(body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let hub = format!("http://{}", listener.local_addr().unwrap());
        let request = tokio::spawn(async move {
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut read = [0; 1024];
            let n = peer.read(&mut read).await.unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            peer.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&read[..n]).into_owned()
        });
        (hub, request)
    }

    async fn scripted(
        answers: Vec<&'static str>,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let requests = tokio::spawn(async move {
            let mut requests = Vec::new();
            for answer in answers {
                let (mut peer, _) = listener.accept().await.unwrap();
                let mut read = [0; 1024];
                let n = peer.read(&mut read).await.unwrap();
                requests.push(String::from_utf8_lossy(&read[..n]).to_lowercase());
                peer.write_all(answer.as_bytes()).await.unwrap();
            }
            requests
        });
        (url, requests)
    }

    async fn fetched(answers: Vec<&'static str>) -> (Result<Vec<u8>>, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("model.onnx");
        let (url, requests) = scripted(answers).await;
        let done = fetch(&client(IDLE).unwrap(), &PINNED, &url, &target, ABC).await;
        assert_eq!(target.exists(), done.is_ok());
        let requests = tokio::time::timeout(Duration::from_secs(20), requests)
            .await
            .expect("fewer requests than expected")
            .unwrap();
        (done.map(|()| std::fs::read(&target).unwrap()), requests)
    }

    const WHOLE: &str = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 3\r\n\r\nabc";
    const CUT: &str = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 3\r\n\r\na";
    const BUSY: &str =
        "HTTP/1.1 503 Busy\r\nconnection: close\r\nretry-after: 0\r\ncontent-length: 0\r\n\r\n";
    const GONE: &str = "HTTP/1.1 404 Gone\r\nconnection: close\r\ncontent-length: 0\r\n\r\n";

    #[tokio::test]
    async fn a_download_survives_a_broken_connection_and_a_busy_server() {
        let (done, requests) = fetched(vec!["", BUSY, WHOLE]).await;
        assert_eq!(done.unwrap(), b"abc");
        assert_eq!(requests.len(), 3);
    }

    #[tokio::test]
    async fn a_cut_download_goes_on_where_it_stopped() {
        let rest = "HTTP/1.1 206 Partial Content\r\nconnection: close\r\ncontent-range: bytes 1-2/3\r\ncontent-length: 2\r\n\r\nbc";
        let (done, requests) = fetched(vec![CUT, rest]).await;
        assert_eq!(done.unwrap(), b"abc");
        assert!(!requests[0].contains("range:"), "{}", requests[0]);
        assert!(
            requests[1].contains("range: bytes=1-\r\n"),
            "{}",
            requests[1]
        );
    }

    #[tokio::test]
    async fn a_server_that_sends_the_whole_file_again_is_accepted() {
        let (done, _) = fetched(vec![CUT, WHOLE]).await;
        assert_eq!(done.unwrap(), b"abc");
    }

    #[tokio::test]
    async fn a_wrong_rest_is_thrown_away_and_the_file_is_fetched_whole() {
        let rest = "HTTP/1.1 206 Partial Content\r\nconnection: close\r\ncontent-range: bytes 1-2/3\r\ncontent-length: 2\r\n\r\nxx";
        let (done, requests) = fetched(vec![CUT, rest, WHOLE]).await;
        assert_eq!(done.unwrap(), b"abc");
        assert!(!requests[2].contains("range:"), "{}", requests[2]);
    }

    #[tokio::test]
    async fn a_whole_file_with_a_wrong_checksum_is_not_tried_again() {
        let wrong = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 3\r\n\r\nxyz";
        let (done, requests) = fetched(vec![wrong]).await;
        let error = done.unwrap_err().to_string();
        assert!(error.contains("checksum mismatch"), "{error}");
        assert_eq!(requests.len(), 1);
    }

    #[tokio::test]
    async fn a_wrong_whole_file_after_a_cut_is_not_tried_again() {
        let wrong = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 3\r\n\r\nxyz";
        let (done, requests) = fetched(vec![CUT, wrong]).await;
        let error = done.unwrap_err().to_string();
        assert!(error.contains("checksum mismatch"), "{error}");
        assert_eq!(requests.len(), 2);
    }

    #[tokio::test]
    async fn attempts_end_and_the_message_names_the_cause() {
        let (done, _) = fetched(vec![BUSY, BUSY, BUSY, BUSY]).await;
        let error = done.unwrap_err().to_string();
        assert!(error.contains("503"), "{error}");
        assert!(error.contains("attempt 4 of 4"), "{error}");
        let (done, _) = fetched(vec![GONE]).await;
        let error = done.unwrap_err().to_string();
        assert!(error.contains("404"), "{error}");
        assert!(error.contains("attempt 1 of 4"), "{error}");
    }

    #[tokio::test]
    async fn a_refused_connection_is_named_with_its_whole_cause() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        drop(listener);
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("model.onnx");
        let error = fetch(&client(IDLE).unwrap(), &PINNED, &url, &target, ABC)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("could not connect"), "{error}");
        assert!(error.contains("os error"), "{error}");
    }

    #[tokio::test]
    async fn a_silent_server_is_left_and_asked_again() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (_silent, _) = listener.accept().await.unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let _ = peer.read(&mut [0; 1024]).await;
            peer.write_all(WHOLE.as_bytes()).await.unwrap();
            std::future::pending::<()>().await;
        });
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("model.onnx");
        let client = client(Duration::from_millis(300)).unwrap();
        fetch(&client, &PINNED, &url, &target, ABC).await.unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"abc");
        server.abort();
    }

    #[tokio::test]
    async fn a_damaged_file_is_downloaded_again_and_named() {
        let dir = tempfile::tempdir().unwrap();
        let weights = installed(dir.path(), b"damaged");
        let (hub, request) = serving("abc").await;
        let mut replaced = Vec::new();
        repair_from(&hub, &PINNED, dir.path(), |file| {
            replaced.push(file.to_path_buf());
        })
        .await
        .unwrap();
        assert_eq!(std::fs::read(&weights).unwrap(), b"abc");
        assert_eq!(replaced, [weights]);
        let request = tokio::time::timeout(Duration::from_secs(20), request)
            .await
            .unwrap()
            .unwrap();
        assert!(
            request.starts_with("GET /org/pinned/resolve/rev/onnx/model.onnx "),
            "{request}"
        );
    }

    #[tokio::test]
    async fn a_damaged_file_stays_until_the_new_bytes_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let weights = installed(dir.path(), b"damaged");
        let (hub, _request) = serving("xyz").await;
        let mut replaced = 0;
        let error = repair_from(&hub, &PINNED, dir.path(), |_| replaced += 1)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("is damaged and was not replaced"), "{error}");
        assert!(error.contains("checksum mismatch"), "{error}");
        assert_eq!(std::fs::read(&weights).unwrap(), b"damaged");
        assert_eq!(replaced, 0);
    }

    #[tokio::test]
    async fn intact_files_are_not_downloaded_again() {
        let dir = tempfile::tempdir().unwrap();
        installed(dir.path(), b"abc");
        repair_from("http://127.0.0.1:9", &PINNED, dir.path(), |file| {
            panic!("replaced {}", file.display())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_write_that_cannot_land_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("model.onnx");
        std::fs::create_dir(&target).unwrap();
        assert!(place(&target, b"abc").await.is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn downloads_must_match_their_pinned_checksum() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert!(checked("u", b"", empty).is_ok());
        let error = checked("u", b"tampered", empty).unwrap_err().to_string();
        assert!(error.contains("checksum mismatch for u"), "{error}");
    }

    #[test]
    fn every_downloaded_file_has_a_pinned_sha256() {
        for spec in SPECS {
            for (_, _, sha256) in files(spec) {
                assert_eq!(sha256.len(), 64, "{}", spec.id);
                assert!(sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", spec.id);
            }
        }
    }

    #[test]
    fn external_weights_land_beside_the_graph_under_their_own_name() {
        let spec = crate::registry::spec("granite-embedding-small-english-r2").unwrap();
        let locals: Vec<&str> = files(spec).iter().map(|(_, local, _)| *local).collect();
        assert_eq!(
            locals,
            [
                "model.onnx",
                "tokenizer.json",
                "config.json",
                "model_quantized.onnx_data"
            ]
        );
    }

    #[test]
    fn cached_models_match_their_pinned_checksums() {
        let root = models_dir();
        for spec in SPECS {
            for (_, local, sha256) in files(spec) {
                let path = root.join(spec.id).join(local);
                if path.exists() {
                    let actual = crate::registry::sha256_file(&path).unwrap();
                    assert_eq!(actual, sha256, "{}", path.display());
                }
            }
        }
    }
}
