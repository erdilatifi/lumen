use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lumen_core::{Error, Result};

use crate::registry::Spec;

const IDLE: Duration = Duration::from_secs(60);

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
        let url = format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            spec.repo, spec.revision, remote
        );
        tracing::info!(
            model = spec.id,
            file = remote,
            dir = %dir.display(),
            "downloading once; later runs use the cached copy"
        );
        let mut response = client
            .get(&url)
            .send()
            .await
            .map_err(|e| offline(&url, &e.to_string(), &target))?;
        if !response.status().is_success() {
            return Err(offline(
                &url,
                &format!("HTTP {}", response.status()),
                &target,
            ));
        }
        let total = response
            .content_length()
            .filter(|total| *total > 20_000_000);
        let mut bytes = Vec::new();
        let mut next = 10;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| offline(&url, &e.to_string(), &target))?
        {
            bytes.extend_from_slice(&chunk);
            if let Some(total) = total {
                let percent = bytes.len() as u64 * 100 / total;
                if percent >= next {
                    tracing::info!(model = spec.id, file = remote, percent, "downloading");
                    next = percent - percent % 10 + 10;
                }
            }
        }
        checked(&url, &bytes, sha256)?;
        place(&target, &bytes).await?;
        tracing::info!(
            model = spec.id,
            file = remote,
            mb = bytes.len() / 1_000_000,
            "downloaded"
        );
    }
    Ok(dir)
}

fn client(idle: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("lumen")
        .connect_timeout(idle)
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
            match target.exists() {
                true => Ok(()),
                false => Err(e.into()),
            }
        }
    }
}

fn offline(url: &str, cause: &str, target: &Path) -> Error {
    Error::Model(format!(
        "cannot download {url}: {cause}; check the network and HTTPS_PROXY, or copy the file to {} by hand, see {}#no-network",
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
