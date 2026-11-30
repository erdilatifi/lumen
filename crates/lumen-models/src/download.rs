use std::path::{Path, PathBuf};

use lumen_core::{Error, Result};

use crate::registry::Spec;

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

fn files(spec: &Spec) -> [(&'static str, &'static str); 3] {
    [
        (spec.weights, "model.onnx"),
        ("tokenizer.json", "tokenizer.json"),
        ("config.json", "config.json"),
    ]
}

pub fn present(spec: &Spec, root: &Path) -> Option<PathBuf> {
    let dir = root.join(spec.id);
    files(spec)
        .iter()
        .all(|(_, local)| dir.join(local).exists())
        .then_some(dir)
}

pub async fn ensure(spec: &Spec, root: &Path) -> Result<PathBuf> {
    if let Some(dir) = present(spec, root) {
        return Ok(dir);
    }
    let dir = root.join(spec.id);
    tokio::fs::create_dir_all(&dir).await?;
    let client = reqwest::Client::builder()
        .user_agent("lumen")
        .build()
        .map_err(|e| Error::Model(e.to_string()))?;
    for (remote, local) in files(spec) {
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
        let response = client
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
        let bytes = response
            .bytes()
            .await
            .map_err(|e| Error::Model(e.to_string()))?;
        let partial = target.with_extension("part");
        tokio::fs::write(&partial, &bytes).await?;
        tokio::fs::rename(&partial, &target).await?;
        tracing::info!(
            model = spec.id,
            file = remote,
            mb = bytes.len() / 1_000_000,
            "downloaded"
        );
    }
    Ok(dir)
}

fn offline(url: &str, cause: &str, target: &Path) -> Error {
    Error::Model(format!(
        "cannot download {url}: {cause}; check the network and HTTPS_PROXY, or copy the file to {} by hand, see {}#no-network",
        target.display(),
        lumen_core::TROUBLESHOOTING
    ))
}
