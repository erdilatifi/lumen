use std::path::{Path, PathBuf};
use std::sync::Arc;

use lumen_core::traits::{Embedder, Reader, Reranker, Verifier};
use lumen_core::{Error, Result};

use crate::hash::HashEmbedder;
use crate::lexical::{LexicalReranker, LexicalVerifier};
use crate::tagger::Tagger;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    Embedder,
    Reranker,
    Nli,
    Reader,
    Tagger,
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
    pub data: Option<(&'static str, &'static str)>,
    pub sha256: [&'static str; 3],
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
        data: None,
        sha256: [
            "6c9c6101a956d62dfb5e7190c538226c0c5bb9cb27b651234b6df063ee7dbfe4",
            "d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66",
            "fa73f90bf92c8cace1fbcb709626306f2bdbc9ea3e5b5f94b440df9b6aa56350",
        ],
    },
    Spec {
        id: "bge-base-en-v1.5",
        repo: "Xenova/bge-base-en-v1.5",
        revision: "4d6cd88e18e51a5e020c2c305726d76ada9c03cf",
        kind: ModelKind::Embedder,
        dim: 768,
        query_prefix: BGE_PREFIX,
        weights: INT8,
        data: None,
        sha256: [
            "c9729cc84cbd0e9fecc759505d2be65916c9fe05222d7ea26c65fcb3382af38d",
            "d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66",
            "d83c21fa7366994560727112ef0a31d8a2ec1c280c2a3e66326fdb877f64c91e",
        ],
    },
    Spec {
        id: "granite-embedding-small-english-r2",
        repo: "onnx-community/granite-embedding-small-english-r2-ONNX",
        revision: "1dc7835ba0cb9c76a3618d0bf0c427c97671b3c8",
        kind: ModelKind::Embedder,
        dim: 384,
        query_prefix: "",
        weights: INT8,
        data: Some((
            "onnx/model_quantized.onnx_data",
            "1f4cf47e4adec7f7ae09db03d071ba8667e07f9a4203142c7efa8d37fe453597",
        )),
        sha256: [
            "a3fad524afc3f060216a8ddbb1ac89c9b6498fba8995b5718bde879076a2e9ba",
            "feeb83348dcb033bc6b9d2e1f7906ca9eb2d122845000c9416d894d7c2927149",
            "1a1710c20911da8c96179716bf44058e54cca6fa7952cce77be83ef05edae3ee",
        ],
    },
    Spec {
        id: "ms-marco-minilm-l6",
        repo: "Xenova/ms-marco-MiniLM-L-6-v2",
        revision: "a09144355adeed5f58c8ed011d209bf8ee5a1fec",
        kind: ModelKind::Reranker,
        dim: 1,
        query_prefix: "",
        weights: INT8,
        data: None,
        sha256: [
            "e9d8ebf845c413e981c175bfe49a3bfa9b3dcce2a3ba54875ee5df5a58639fbe",
            "d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66",
            "d827779a72d27ae68cf878a6fc2e954542663fe21ca515d9f4783fc96be2d37e",
        ],
    },
    Spec {
        id: "granite-reranker-english-r2",
        repo: "keisuke-miyako/granite-embedding-reranker-english-r2-onnx-int8",
        revision: "f2baad9a3f22837ad81d4c6e1c39ad683c3f3aea",
        kind: ModelKind::Reranker,
        dim: 1,
        query_prefix: "",
        weights: "model_quantized.onnx",
        data: None,
        sha256: [
            "28057dec1718c60ca1e2cd7302776eeb94a0cc59526130c99fdfe6c4ae726f8f",
            "39bc3f741c62ba10b6f412f2bfaf2ee0e3241bd3801c3a056bb4e0dbdabcf416",
            "db4d5b1e482ab17080f6771fb0051aeaf75d0aa6acca789ad9b133da148fa9a8",
        ],
    },
    Spec {
        id: "mxbai-rerank-xsmall-v1",
        repo: "mixedbread-ai/mxbai-rerank-xsmall-v1",
        revision: "b5c6e9da73abc3711f593f705371cdbe9e0fe422",
        kind: ModelKind::Reranker,
        dim: 1,
        query_prefix: "",
        weights: INT8,
        data: None,
        sha256: [
            "15ef19a6de90be7d52b627f2c784107bd806e64826450f41fb75fa4f0179ab30",
            "305674b4d785287feecfb5f73f24aa75e9b57c87c579cfe24fbd207987d4b4c4",
            "470a53befc79da411cc04e466770d9f219f3c14adb276bfa0a58df28774ceade",
        ],
    },
    Spec {
        id: "jina-reranker-v1-tiny-en",
        repo: "jinaai/jina-reranker-v1-tiny-en",
        revision: "aca45de6945b5dc6399abcd2a9c55ded5dc9111f",
        kind: ModelKind::Reranker,
        dim: 1,
        query_prefix: "",
        weights: INT8,
        data: None,
        sha256: [
            "5fa8508528828b4ad9bc97c97b6e020984e3b745fbcb53f0a907e68704f8a18a",
            "0046da43cc8c424b317f56b092b0512aaaa65c4f925d2f16af9d9eeb4d0ef902",
            "dc70646aa6c9e75e3c513cc9c037f35ad54308001c3961d45c0f69749bcfb022",
        ],
    },
    Spec {
        id: "nli-deberta-v3-xsmall",
        repo: "Xenova/nli-deberta-v3-xsmall",
        revision: "2a4f614a701367a02d51389039afc998faeda637",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: INT8,
        data: None,
        sha256: [
            "3fac2500c45c75af42c7711de0d1b93d59577456100208be0dc1f9e8811946b6",
            "a86f883318afa11c8c10466f1bf4efaeb6ded28a52cbe57217a8fa0d0a2a87df",
            "ec0bd14cc28640326474399cd61d38ccd52b64900228799d0f81debda8c4bc53",
        ],
    },
    Spec {
        id: "nli-deberta-v3-small",
        repo: "Xenova/nli-deberta-v3-small",
        revision: "6bc2a55c7c0f7e2bc68de60bb248e523e2612abb",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: INT8,
        data: None,
        sha256: [
            "4edae6adf6ef735d3983a052113e8a235da2e9ac6a6cadf33f3fc088117e6051",
            "a86f883318afa11c8c10466f1bf4efaeb6ded28a52cbe57217a8fa0d0a2a87df",
            "95300a238aaea78dfa0b100a3b53bf8bc233da8e7f3da54dc077135340d76b4f",
        ],
    },
    Spec {
        id: "nli-deberta-v3-xsmall-fp32",
        repo: "Xenova/nli-deberta-v3-xsmall",
        revision: "2a4f614a701367a02d51389039afc998faeda637",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: FP32,
        data: None,
        sha256: [
            "2fd05dda1dd5a078b85857dfa23b751a680d8cc621e2450ea6d50d028eaaf104",
            "a86f883318afa11c8c10466f1bf4efaeb6ded28a52cbe57217a8fa0d0a2a87df",
            "ec0bd14cc28640326474399cd61d38ccd52b64900228799d0f81debda8c4bc53",
        ],
    },
    Spec {
        id: "nli-deberta-v3-small-fp32",
        repo: "Xenova/nli-deberta-v3-small",
        revision: "6bc2a55c7c0f7e2bc68de60bb248e523e2612abb",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: FP32,
        data: None,
        sha256: [
            "59e082152f6e45f60be35ada23a4bfe57648ea8b7572c068916bec03ff1def11",
            "a86f883318afa11c8c10466f1bf4efaeb6ded28a52cbe57217a8fa0d0a2a87df",
            "95300a238aaea78dfa0b100a3b53bf8bc233da8e7f3da54dc077135340d76b4f",
        ],
    },
    Spec {
        id: "mdeberta-v3-base-xnli",
        repo: "MoritzLaurer/mDeBERTa-v3-base-xnli-multilingual-nli-2mil7",
        revision: "b5113eb38ab63efdd7f280f8c144ea8b13f978ce",
        kind: ModelKind::Nli,
        dim: 3,
        query_prefix: "",
        weights: INT8,
        data: None,
        sha256: [
            "18307c3bcb5d896a624c077af061b259d341829f3d13c8b3d49a044e28d4fe6a",
            "e23095eb61ba944c7be3a5d3e8ec19e37ce7ced0daa03550bde03e83c21b3f8a",
            "bc7b85f164a17c1b007d87fb99d3676f4a4d2e6511d2288dd3f5334dc0f34e6b",
        ],
    },
    Spec {
        id: "tinyroberta-squad2",
        repo: "onnx-community/tinyroberta-squad2-ONNX",
        revision: "7c9f69b7e6228375169a4553bcfa6639152e3a69",
        kind: ModelKind::Reader,
        dim: 2,
        query_prefix: "",
        weights: INT8,
        data: None,
        sha256: [
            "4db70e7a019e32bf652fb9d30a5c24d18b6949fae2f1dd00d9fe6d43052b77cd",
            "7b62d797c95d1563d3467f48daad0eca3e150f2d587e7e687b557c9ef1b25473",
            "c2321a2d8d4945ef0f26abfbb4aa9dded2a7ce14aa35bb8daa2eb94765629538",
        ],
    },
];

pub const DEFAULT_READER: &str = "tinyroberta-squad2";
const MAX_HASH_DIM: usize = 1 << 14;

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
        let dim = dim
            .parse()
            .ok()
            .filter(|dim| (1..=MAX_HASH_DIM).contains(dim))
            .ok_or_else(|| unknown("embedder", id))?;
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
    load_hashed(id, root, None).await
}

async fn load_hashed(
    id: &str,
    root: &Path,
    known_onnx_sha256: Option<&str>,
) -> Result<Arc<dyn Verifier>> {
    if id == "lexical" {
        return Ok(Arc::new(LexicalVerifier));
    }
    if let Some(dir) = judge_dir(id, root) {
        return Ok(Arc::new(crate::judge::LlmJudge::load(&dir)?));
    }
    #[cfg(feature = "onnx")]
    {
        match nli_spec(id) {
            Some(s) => {
                let dir = crate::download::ensure(s, root).await?;
                Ok(Arc::new(crate::onnx::OnnxNli::load(s.id, &dir)?))
            }
            None => Ok(Arc::new(crate::onnx::OnnxNli::from_record(
                &backend(id, root)?,
                known_onnx_sha256,
            )?)),
        }
    }
    #[cfg(not(feature = "onnx"))]
    {
        let _ = (root, known_onnx_sha256);
        Err(onnx_disabled(id))
    }
}

pub fn verifier_weights(id: &str, root: &Path) -> Result<Option<PathBuf>> {
    if id == "lexical" || judge_dir(id, root).is_some() {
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

fn judge_dir(id: &str, root: &Path) -> Option<PathBuf> {
    if nli_spec(id).is_some() {
        return None;
    }
    crate::backend::backend_dir(id, root).filter(|dir| crate::judge::is_judge(dir))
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
    Ok((load_hashed(id, root, sha256.as_deref()).await?, sha256))
}

pub async fn pull(id: &str, root: &Path) -> Result<std::path::PathBuf> {
    let s = spec(id).ok_or_else(|| unknown("model", id))?;
    crate::download::ensure(s, root).await
}

pub fn load_tagger(id: &str, root: &Path) -> Result<Arc<dyn Tagger>> {
    let dir = match id.strip_prefix("onnx:") {
        Some(dir) => PathBuf::from(dir),
        None => {
            if spec(id).is_some_and(|s| s.kind != ModelKind::Tagger)
                || id.contains(['/', '\\', ':'])
                || id.starts_with('.')
            {
                return Err(unknown("tagger", id));
            }
            root.join("taggers").join(id)
        }
    };
    if !dir.is_dir() {
        return Err(Error::Model(format!(
            "tagger '{id}' is not installed: {} is not a folder",
            dir.display()
        )));
    }
    #[cfg(feature = "onnx")]
    {
        Ok(Arc::new(crate::onnx::OnnxTagger::load(id, &dir)?))
    }
    #[cfg(not(feature = "onnx"))]
    {
        Err(onnx_disabled(id))
    }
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

    #[tokio::test]
    async fn hash_embedders_need_a_usable_size() {
        for id in ["hash-0", "hash-999999999999"] {
            let loaded = load_embedder(id, Path::new("unused")).await;
            assert!(loaded.is_err(), "{id}");
        }
    }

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
    fn a_judge_record_makes_a_backend_an_llm_verifier() {
        let root = std::env::temp_dir().join(format!("lumen-judge-{}", std::process::id()));
        let dir = root.join("backends").join("my-judge");
        std::fs::create_dir_all(&dir).unwrap();
        let record = serde_json::json!({
            "name": "my-judge",
            "provider": {"name": "judge", "base_url": "http://127.0.0.1:9/v1", "model": "m", "local": true},
        });
        std::fs::write(dir.join(crate::judge::RECORD), record.to_string()).unwrap();
        assert_eq!(verifier_weights("my-judge", &root).unwrap(), None);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let verifier = runtime.block_on(load_verifier("my-judge", &root)).unwrap();
        assert_eq!(verifier.id(), "my-judge");
        assert_eq!(verifier.tuning().unwrap().margin, 0.05);
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn custom_backend(weights: &[u8], data: Option<&[u8]>) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("backends").join("fixture");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.onnx"), weights).unwrap();
        let mut record: serde_json::Value = serde_json::from_str(RECORD).unwrap();
        record["onnx_sha256"] = sha256_of(b"weights").into();
        record["external_data_sha256"] = serde_json::json!({"model.onnx.data": sha256_of(b"data")});
        std::fs::write(dir.join("backend.json"), record.to_string()).unwrap();
        if let Some(data) = data {
            std::fs::write(dir.join("model.onnx.data"), data).unwrap();
        }
        root
    }

    fn sha256_of(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(bytes))
    }

    #[cfg(feature = "onnx")]
    async fn refusal(root: &Path) -> [String; 2] {
        let loaded = load_verifier("fixture", root).await;
        let opened = open_verifier("fixture", root).await;
        [
            loaded.err().unwrap().to_string(),
            opened.err().unwrap().to_string(),
        ]
    }

    #[cfg(feature = "onnx")]
    #[tokio::test]
    async fn a_custom_checker_with_a_changed_model_file_is_not_loaded() {
        let root = custom_backend(b"changed", Some(b"data"));
        for error in refusal(root.path()).await {
            assert!(error.contains("model.onnx has sha256"), "{error}");
            assert!(error.contains(&sha256_of(b"changed")), "{error}");
            assert!(error.contains(&sha256_of(b"weights")), "{error}");
        }
    }

    #[cfg(feature = "onnx")]
    #[tokio::test]
    async fn a_custom_checker_with_a_changed_data_file_is_not_loaded() {
        let root = custom_backend(b"weights", Some(b"changed"));
        for error in refusal(root.path()).await {
            assert!(error.contains("model.onnx.data has sha256"), "{error}");
            assert!(error.contains(&sha256_of(b"changed")), "{error}");
            assert!(error.contains(&sha256_of(b"data")), "{error}");
        }
    }

    #[cfg(feature = "onnx")]
    #[tokio::test]
    async fn a_custom_checker_with_a_missing_data_file_is_not_loaded() {
        let root = custom_backend(b"weights", None);
        for error in refusal(root.path()).await {
            assert!(error.contains("cannot read model.onnx.data"), "{error}");
            assert!(error.contains(&sha256_of(b"data")), "{error}");
        }
    }

    #[test]
    fn matching_hashes_pass_and_an_already_computed_one_is_not_computed_again() {
        let root = custom_backend(b"weights", Some(b"data"));
        let dir = root.path().join("backends").join("fixture");
        let record = crate::backend::BackendRecord::load(&dir).unwrap();
        record.check_weights(&dir, None).unwrap();
        std::fs::remove_file(dir.join("model.onnx")).unwrap();
        record
            .check_weights(&dir, Some(&sha256_of(b"weights")))
            .unwrap();
        assert!(record.check_weights(&dir, None).is_err());
    }

    #[test]
    fn a_record_without_stored_hashes_passes_as_before() {
        let root = custom_backend(b"anything", Some(b"anything"));
        let dir = root.path().join("backends").join("fixture");
        let mut record = crate::backend::BackendRecord::load(&dir).unwrap();
        record.onnx_sha256.clear();
        record.external_data_sha256.clear();
        record.check_weights(&dir, None).unwrap();
    }

    #[cfg(feature = "onnx")]
    #[tokio::test]
    async fn a_folder_without_a_manifest_is_refused_as_before() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("model.onnx"), b"weights").unwrap();
        let id = format!("onnx:{}", root.path().display());
        let error = load_verifier(&id, root.path())
            .await
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("backend.json"), "{error}");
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
