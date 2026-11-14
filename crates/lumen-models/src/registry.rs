use std::path::Path;
use std::sync::Arc;

use lumen_core::traits::{Embedder, Reranker, Verifier};
use lumen_core::{Error, Result};

use crate::hash::HashEmbedder;
use crate::lexical::{LexicalReranker, LexicalVerifier};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    Embedder,
    Reranker,
    Nli,
}

#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    pub repo: &'static str,
    pub revision: &'static str,
    pub kind: ModelKind,
    pub dim: usize,
    pub query_prefix: &'static str,
}

const BGE_PREFIX: &str = "Represent this sentence for searching relevant passages: ";

pub const SPECS: &[Spec] = &[
    Spec {
        id: "bge-small-en-v1.5",
        repo: "Xenova/bge-small-en-v1.5",
        revision: "ea104dacec62c0de699686887e3f920caeb4f3e3",
        kind: ModelKind::Embedder,
        dim: 384,
        query_prefix: BGE_PREFIX,
    },
    Spec {
        id: "bge-base-en-v1.5",
        repo: "Xenova/bge-base-en-v1.5",
        revision: "4d6cd88e18e51a5e020c2c305726d76ada9c03cf",
        kind: ModelKind::Embedder,
        dim: 768,
        query_prefix: BGE_PREFIX,
    },
    Spec {
        id: "ms-marco-minilm-l6",
        repo: "Xenova/ms-marco-MiniLM-L-6-v2",
        revision: "a09144355adeed5f58c8ed011d209bf8ee5a1fec",
        kind: ModelKind::Reranker,
        dim: 1,
        query_prefix: "",
    },
    Spec {
        id: "nli-deberta-v3-xsmall",
        repo: "Xenova/nli-deberta-v3-xsmall",
        revision: "2a4f614a701367a02d51389039afc998faeda637",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
    },
    Spec {
        id: "nli-deberta-v3-small",
        repo: "Xenova/nli-deberta-v3-small",
        revision: "6bc2a55c7c0f7e2bc68de60bb248e523e2612abb",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
    },
];

pub fn spec(id: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.id == id)
}

fn unknown(kind: &str, id: &str) -> Error {
    Error::Config(format!("unknown {kind} '{id}'"))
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
        let s = spec(id)
            .filter(|s| s.kind == ModelKind::Nli)
            .ok_or_else(|| unknown("verifier", id))?;
        let dir = crate::download::ensure(s, root).await?;
        Ok(Arc::new(crate::onnx::OnnxNli::load(s.id, &dir)?))
    }
    #[cfg(not(feature = "onnx"))]
    {
        let _ = root;
        Err(onnx_disabled(id))
    }
}
