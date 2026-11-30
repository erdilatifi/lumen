use std::path::{Path, PathBuf};
use std::sync::Arc;

use lumen_core::traits::{Embedder, Reader, Reranker, Verifier};
use lumen_core::{Error, Result};

use crate::hash::HashEmbedder;
use crate::lexical::{LexicalReranker, LexicalVerifier};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    Embedder,
    Reranker,
    Nli,
    Reader,
}

#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    pub repo: &'static str,
    pub revision: &'static str,
    pub kind: ModelKind,
    pub dim: usize,
    pub query_prefix: &'static str,
    pub weights: &'static str,
}

const BGE_PREFIX: &str = "Represent this sentence for searching relevant passages: ";
const INT8: &str = "onnx/model_quantized.onnx";
const FP32: &str = "onnx/model.onnx";

pub const SPECS: &[Spec] = &[
    Spec {
        id: "bge-small-en-v1.5",
        repo: "Xenova/bge-small-en-v1.5",
        revision: "ea104dacec62c0de699686887e3f920caeb4f3e3",
        kind: ModelKind::Embedder,
        dim: 384,
        query_prefix: BGE_PREFIX,
        weights: INT8,
    },
    Spec {
        id: "bge-base-en-v1.5",
        repo: "Xenova/bge-base-en-v1.5",
        revision: "4d6cd88e18e51a5e020c2c305726d76ada9c03cf",
        kind: ModelKind::Embedder,
        dim: 768,
        query_prefix: BGE_PREFIX,
        weights: INT8,
    },
    Spec {
        id: "ms-marco-minilm-l6",
        repo: "Xenova/ms-marco-MiniLM-L-6-v2",
        revision: "a09144355adeed5f58c8ed011d209bf8ee5a1fec",
        kind: ModelKind::Reranker,
        dim: 1,
        query_prefix: "",
        weights: INT8,
    },
    Spec {
        id: "nli-deberta-v3-xsmall",
        repo: "Xenova/nli-deberta-v3-xsmall",
        revision: "2a4f614a701367a02d51389039afc998faeda637",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: INT8,
    },
    Spec {
        id: "nli-deberta-v3-small",
        repo: "Xenova/nli-deberta-v3-small",
        revision: "6bc2a55c7c0f7e2bc68de60bb248e523e2612abb",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: INT8,
    },
    Spec {
        id: "nli-deberta-v3-xsmall-fp32",
        repo: "Xenova/nli-deberta-v3-xsmall",
        revision: "2a4f614a701367a02d51389039afc998faeda637",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: FP32,
    },
    Spec {
        id: "nli-deberta-v3-small-fp32",
        repo: "Xenova/nli-deberta-v3-small",
        revision: "6bc2a55c7c0f7e2bc68de60bb248e523e2612abb",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: FP32,
    },
    Spec {
        id: "mdeberta-v3-base-xnli",
        repo: "MoritzLaurer/mDeBERTa-v3-base-xnli-multilingual-nli-2mil7",
        revision: "b5113eb38ab63efdd7f280f8c144ea8b13f978ce",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: INT8,
    },
    Spec {
        id: "tinyroberta-squad2",
        repo: "onnx-community/tinyroberta-squad2-ONNX",
        revision: "7c9f69b7e6228375169a4553bcfa6639152e3a69",
        kind: ModelKind::Reader,
        dim: 2,
        query_prefix: "",
        weights: INT8,
    },
];

pub const DEFAULT_READER: &str = "tinyroberta-squad2";

pub fn spec(id: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.id == id)
}

fn unknown(kind: &str, id: &str) -> Error {
    let known: Vec<&str> = SPECS.iter().map(|s| s.id).collect();
    Error::Config(format!(
        "unknown {kind} '{id}'; known models are lexical, {}, or a backend under <models dir>/backends; see {}#unknown-model",
        known.join(", "),
        lumen_core::TROUBLESHOOTING
    ))
}

#[cfg(not(feature = "onnx"))]
fn onnx_disabled(id: &str) -> Error {
    Error::Config(format!("model '{id}' needs the `onnx` feature"))
}

pub async fn load_embedder(id: &str, root: &Path) -> Result<Arc<dyn Embedder>> {
    if let Some(dim) = id.strip_prefix("hash-") {
        let dim = dim.parse().map_err(|_| unknown("embedder", id))?;
        return Ok(Arc::new(HashEmbedder::new(dim)));
    }
    #[cfg(feature = "onnx")]
    {
        if let Some(dir) = id.strip_prefix("onnx:") {
            let dir = Path::new(dir);
            let prefix = std::fs::read_to_string(dir.join("query_prefix.txt")).unwrap_or_default();
            return Ok(Arc::new(crate::onnx::OnnxEmbedder::load(
                id,
                dir,
                0,
                prefix.trim_end_matches(['\r', '\n']),
            )?));
        }
        let s = spec(id)
            .filter(|s| s.kind == ModelKind::Embedder)
            .ok_or_else(|| unknown("embedder", id))?;
        let dir = crate::download::ensure(s, root).await?;
        Ok(Arc::new(crate::onnx::OnnxEmbedder::load(
            s.id,
            &dir,
            s.dim,
            s.query_prefix,
        )?))
    }
    #[cfg(not(feature = "onnx"))]
    {
        let _ = root;
        Err(onnx_disabled(id))
    }
}

pub async fn load_reranker(id: &str, root: &Path) -> Result<Arc<dyn Reranker>> {
    if id == "lexical" {
        return Ok(Arc::new(LexicalReranker));
    }
    #[cfg(feature = "onnx")]
    {
        let s = spec(id)
            .filter(|s| s.kind == ModelKind::Reranker)
            .ok_or_else(|| unknown("reranker", id))?;
        let dir = crate::download::ensure(s, root).await?;
        Ok(Arc::new(crate::onnx::OnnxReranker::load(s.id, &dir)?))
    }
    #[cfg(not(feature = "onnx"))]
    {
        let _ = root;
        Err(onnx_disabled(id))
    }
}

pub async fn load_verifier(id: &str, root: &Path) -> Result<Arc<dyn Verifier>> {
    if id == "lexical" {
        return Ok(Arc::new(LexicalVerifier));
    }
    #[cfg(feature = "onnx")]
    {
        match nli_spec(id) {
            Some(s) => {
                let dir = crate::download::ensure(s, root).await?;
                Ok(Arc::new(crate::onnx::OnnxNli::load(s.id, &dir)?))
            }
            None => Ok(Arc::new(crate::onnx::OnnxNli::from_record(&backend(
                id, root,
            )?)?)),
        }
    }
    #[cfg(not(feature = "onnx"))]
    {
        let _ = root;
        Err(onnx_disabled(id))
    }
}

pub fn verifier_weights(id: &str, root: &Path) -> Result<Option<PathBuf>> {
    if id == "lexical" {
        return Ok(None);
    }
    let Some(s) = nli_spec(id) else {
        return backend(id, root).map(|dir| Some(dir.join("model.onnx")));
    };
    crate::download::present(s, root)
        .map(|dir| Some(dir.join("model.onnx")))
        .ok_or_else(|| {
            Error::Model(format!(
                "verifier '{id}' is not downloaded to the models folder {} (LUMEN_MODELS_DIR); run `lumen pull {id}`",
                root.display()
            ))
        })
}

fn nli_spec(id: &str) -> Option<&'static Spec> {
    spec(id).filter(|s| s.kind == ModelKind::Nli)
}

fn backend(id: &str, root: &Path) -> Result<PathBuf> {
    let dir = crate::backend::backend_dir(id, root).ok_or_else(|| unknown("verifier", id))?;
    crate::backend::BackendRecord::load(&dir)?;
    Ok(dir)
}

pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(hex::encode(hasher.finalize()));
        }
        hasher.update(&buffer[..n]);
    }
}

pub async fn weights_sha256(id: &str, root: &Path) -> Result<Option<String>> {
    match verifier_weights(id, root)? {
        Some(path) => tokio::task::spawn_blocking(move || sha256_file(&path).map(Some))
            .await
            .map_err(|e| Error::Model(e.to_string()))?,
        None => Ok(None),
    }
}

pub async fn open_verifier(id: &str, root: &Path) -> Result<(Arc<dyn Verifier>, Option<String>)> {
    let sha256 = weights_sha256(id, root).await?;
    Ok((load_verifier(id, root).await?, sha256))
}

pub async fn pull(id: &str, root: &Path) -> Result<std::path::PathBuf> {
    let s = spec(id).ok_or_else(|| unknown("model", id))?;
    crate::download::ensure(s, root).await
}

pub fn load_reader(id: &str, root: &Path) -> Result<Option<Arc<dyn Reader>>> {
    let s = spec(id)
        .filter(|s| s.kind == ModelKind::Reader)
        .ok_or_else(|| unknown("reader", id))?;
    let Some(dir) = crate::download::present(s, root) else {
        return Ok(None);
    };
    #[cfg(feature = "onnx")]
    {
        Ok(Some(Arc::new(crate::onnx::OnnxReader::load(s.id, &dir)?)))
    }
    #[cfg(not(feature = "onnx"))]
    {
        let _ = dir;
        Err(onnx_disabled(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: &str = r#"{"name": "fixture", "input": "pair", "output": "sequence", "supported_index": 1,
        "max_tokens": 64, "thresholds": {"supported": 0.5, "partial": 0.2}, "margin": 0.45,
        "licence": "MIT", "source": "https://huggingface.co/example/fixture", "revision": "0", "onnx_sha256": "0"}"#;

    #[test]
    fn every_registry_model_has_a_licence_row() {
        let table = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/book/src/models.md");
        let table = std::fs::read_to_string(table).unwrap();
        for spec in SPECS {
            let row = table
                .lines()
                .find(|line| line.starts_with(&format!("| `{}` |", spec.id)))
                .unwrap_or_else(|| panic!("{} has no row in models.md", spec.id));
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            assert_eq!(cells[2], format!("`{}`", spec.repo), "{row}");
            assert_eq!(cells[3], format!("`{}`", spec.revision), "{row}");
            assert!(!cells[5].is_empty(), "{} has no licence", spec.id);
        }
    }

    #[test]
    fn backend_directories_need_a_record_and_registry_ids_win() {
        let root = std::env::temp_dir().join(format!("lumen-registry-{}", std::process::id()));
        let dir = root.join("backends").join("fixture");
        std::fs::create_dir_all(&dir).unwrap();
        let error = verifier_weights("fixture", &root).unwrap_err().to_string();
        assert!(error.contains("backend.json"), "{error}");
        std::fs::write(dir.join("backend.json"), RECORD).unwrap();
        assert_eq!(
            verifier_weights("fixture", &root).unwrap(),
            Some(dir.join("model.onnx"))
        );
        let direct = format!("onnx:{}", dir.display());
        assert_eq!(
            verifier_weights(&direct, &root).unwrap(),
            Some(dir.join("model.onnx"))
        );
        let shadow = root.join("backends").join("nli-deberta-v3-xsmall");
        std::fs::create_dir_all(&shadow).unwrap();
        std::fs::write(shadow.join("backend.json"), RECORD).unwrap();
        let error = verifier_weights("nli-deberta-v3-xsmall", &root)
            .unwrap_err()
            .to_string();
        assert!(error.contains("lumen pull"), "{error}");
        assert!(verifier_weights("missing", &root).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
